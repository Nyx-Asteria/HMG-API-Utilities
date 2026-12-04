//! Immutable, content-addressed local transaction intent records.
//! Not a write permit. Never load intent from removable media, and never use
//! this module alone as proof of a publisher signature or volume identity.
use crate::transaction::{Entry,Journal,Observed};
use serde::{Deserialize,Serialize};
use sha2::{Digest,Sha256};
use std::{fs,io::{Read,Write},path::Path};
const LIMIT:u64=128*1024;
fn digest(bytes:&[u8])->String{format!("{:x}",Sha256::digest(bytes))}
fn hash(s:&str)->bool{s.len()==64&&s.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))}
#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(deny_unknown_fields,rename_all="camelCase")]
pub(crate) struct FileIntent{
 pub filename:String,pub sha256:String,pub bytes:u64,
 pub package_id:String,pub version:String,pub locked:bool,
}
#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(deny_unknown_fields,rename_all="camelCase")]
pub(crate) struct IntentRecord{
 pub schema_version:u32,pub volume_id:String,pub root:String,pub capacity:u64,
 pub destination_snapshot:String,pub entries:Vec<FileIntent>,
 // Exact old and proposed inventory bytes, not parsed/reformatted equivalence.
 pub previous_inventory_sha256:Option<String>,pub next_inventory_sha256:String,
}
impl IntentRecord{
 pub(crate) fn model(&self)->Journal{
  Journal{volume_id:self.volume_id.clone(),root:self.root.clone(),capacity:self.capacity,
   entries:self.entries.iter().map(|e|Entry{filename:e.filename.clone(),sha256:e.sha256.clone(),bytes:e.bytes}).collect()}
 }
 fn validate(&self)->Result<(),String>{
  if self.schema_version!=1||!self.model().validate()||self.volume_id.len()>2048||self.root.len()>4096||
   self.volume_id.chars().any(char::is_control)||self.root.chars().any(char::is_control)||
   !hash(&self.destination_snapshot)||!hash(&self.next_inventory_sha256)||
   self.previous_inventory_sha256.as_ref().is_some_and(|h|!hash(h)||h==&self.next_inventory_sha256){
   return Err("Invalid transaction intent".into())
  }
  let mut ids=std::collections::HashSet::new();
  for e in &self.entries{
   if e.package_id.is_empty()||e.package_id.len()>128||!e.package_id.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-".contains(&b))||
    !ids.insert(e.package_id.to_ascii_lowercase())||e.version.trim().is_empty()||e.version.len()>256||e.version.chars().any(char::is_control){
    return Err("Invalid or duplicate package identity".into())
   }
  }
  Ok(())
 }
}
fn encode(record:&IntentRecord)->Result<Vec<u8>,String>{
 record.validate()?;
 let b=serde_json::to_vec(record).map_err(|e|e.to_string())?;
 if b.len() as u64>LIMIT{return Err("Transaction intent exceeds size bound".into())}
 Ok(b)
}
// Caller supplies a trusted local application directory, never a USB root.
// No directory creation here; local adapter must establish ownership first.
fn check_directory(dir:&Path)->Result<(),String>{
 let m=fs::symlink_metadata(dir).map_err(|e|e.to_string())?;
 if !m.is_dir()||m.file_type().is_symlink(){return Err("Journal directory is not a normal directory".into())}
 Ok(())
}
pub(crate) fn load(dir:&Path,id:&str)->Result<IntentRecord,String>{
 if !hash(id){return Err("Invalid transaction identifier".into())}
 check_directory(dir)?;
 let path=dir.join(format!("{id}.json"));
 let m=fs::symlink_metadata(&path).map_err(|e|e.to_string())?;
 if !m.is_file()||m.file_type().is_symlink()||m.len()>LIMIT{return Err("Invalid local journal file".into())}
 let mut b=Vec::new();fs::File::open(&path).map_err(|e|e.to_string())?.take(LIMIT+1).read_to_end(&mut b).map_err(|e|e.to_string())?;
 if b.len() as u64>LIMIT||digest(&b)!=id{return Err("Transaction intent digest mismatch".into())}
 let r:IntentRecord=serde_json::from_slice(&b).map_err(|e|e.to_string())?;r.validate()?;Ok(r)
}
pub(crate) fn persist(dir:&Path,record:&IntentRecord)->Result<String,String>{
 check_directory(dir)?;
 let bytes=encode(record)?;let id=digest(&bytes);let target=dir.join(format!("{id}.json"));
 let mut tmp=tempfile::NamedTempFile::new_in(dir).map_err(|e|e.to_string())?;
 tmp.write_all(&bytes).and_then(|_|tmp.as_file().sync_all()).map_err(|e|e.to_string())?;
 match tmp.persist_noclobber(&target){
  Ok(file)=>file.sync_all().map_err(|e|e.to_string())?,
  Err(e) if e.error.kind()==std::io::ErrorKind::AlreadyExists=>{if load(dir,&id)?!=*record{return Err("Journal collision".into())}},
  Err(e)=>return Err(e.to_string()),
 }
 // On Unix sync the parent directory as well. Windows directory durability
 // and OS-level trusted-directory/handle binding remain adapter gates.
 #[cfg(unix)]fs::File::open(dir).and_then(|f|f.sync_all()).map_err(|e|e.to_string())?;
 if load(dir,&id)?!=*record{return Err("Journal readback mismatch".into())}
 Ok(id)
}
// The old inventory may legitimately still exist after package publication.
// Map its exact original bytes to Pending rather than a foreign collision.
pub(crate) fn observe_inventory(record:&IntentRecord,actual:Option<&[u8]>)->Observed{
 match actual{
  Some(b) if b.len()>1024*1024=>Observed::Unreadable,
  Some(b)=>{let hash=digest(b);if hash==record.next_inventory_sha256{Observed::Exact}
   else if record.previous_inventory_sha256.as_deref()==Some(hash.as_str()){Observed::Missing}
   else{Observed::Different}},
  None if record.previous_inventory_sha256.is_none()=>Observed::Missing,
  None=>Observed::Different,
 }
}
#[cfg(test)]mod tests{
 use super::*;
 fn fixture()->IntentRecord{IntentRecord{schema_version:1,volume_id:"fixture-id".into(),root:"fixture-root".into(),capacity:1_000_000,destination_snapshot:digest(b"scan"),entries:vec![FileIntent{filename:"example.zip".into(),sha256:digest(b"zip"),bytes:3,package_id:"example".into(),version:"1.0".into(),locked:true}],previous_inventory_sha256:Some(digest(b"old")),next_inventory_sha256:digest(b"new")}}
 #[test]fn immutable_roundtrip(){
  let d=tempfile::tempdir().unwrap();let r=fixture();let id=persist(d.path(),&r).unwrap();assert_eq!(load(d.path(),&id).unwrap(),r);assert_eq!(persist(d.path(),&r).unwrap(),id);
  let p=d.path().join(format!("{id}.json"));fs::write(&p,b"changed").unwrap();assert!(load(d.path(),&id).is_err());assert!(persist(d.path(),&r).is_err());assert_eq!(fs::read(p).unwrap(),b"changed");
 }
 #[test]fn invalid_record(){
  let d=tempfile::tempdir().unwrap();let mut r=fixture();r.entries[0].filename="../example.zip".into();assert!(persist(d.path(),&r).is_err());assert!(load(d.path(),"../bad").is_err());assert_eq!(fs::read_dir(d.path()).unwrap().count(),0);
 }
 #[test]fn inventory_recovery(){
  let r=fixture();assert_eq!(observe_inventory(&r,Some(b"old")),Observed::Missing);
  assert_eq!(observe_inventory(&r,Some(b"new")),Observed::Exact);assert_eq!(observe_inventory(&r,None),Observed::Different);
  assert_eq!(observe_inventory(&r,Some(b"changed")),Observed::Different);
  let mut r=r;r.previous_inventory_sha256=None;assert_eq!(observe_inventory(&r,None),Observed::Missing);
 }
}
