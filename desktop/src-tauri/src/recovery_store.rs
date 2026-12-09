//! Persistent exact-byte local recovery material. Not permission to execute.
//! The caller supplies an application-owned local directory, not USB or IPC
//! paths. A committed intent is published only after all bytes are durable.
use crate::transaction_journal::{self,IntentRecord,InventoryPayload};
use sha2::{Digest,Sha256};
use std::{fs,io::{Read,Write},path::{Path,PathBuf}};
fn digest(b:&[u8])->String{format!("{:x}",Sha256::digest(b))}
fn plain(m:&fs::Metadata)->bool{
 if !m.is_file()||m.file_type().is_symlink(){return false}
 #[cfg(windows)]{use std::os::windows::fs::MetadataExt;if m.file_attributes()&0x400!=0{return false}}
 true
}
fn sync(dir:&Path)->Result<(),String>{
 #[cfg(unix)]{fs::File::open(dir).and_then(|f|f.sync_all()).map_err(|e|e.to_string())?;}
 #[cfg(not(unix))]let _=dir;
 Ok(())
}
fn package_path(dir:&Path,hash:&str)->Result<PathBuf,String>{
 if hash.len()!=64||!hash.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)){return Err("Invalid local package digest".into())}
 Ok(dir.join(format!("{hash}.package")))
}
fn read_exact(dir:&Path,hash:&str,size:u64)->Result<Vec<u8>,String>{
 if size==0||size>64*1024*1024{return Err("Invalid local package size".into())}
 transaction_journal::check_directory(dir)?;
 let path=package_path(dir,hash)?;
 let m=fs::symlink_metadata(&path).map_err(|e|e.to_string())?;
 if !plain(&m)||m.len()!=size{return Err("Invalid stored package file".into())}
 let file=fs::File::open(&path).map_err(|e|e.to_string())?;
 let mut b=Vec::new();file.take(size+1).read_to_end(&mut b).map_err(|e|e.to_string())?;
 if b.len() as u64!=size||digest(&b)!=hash{return Err("Stored package digest mismatch; preserve for review".into())}
 Ok(b)
}
fn store_exact(dir:&Path,hash:&str,size:u64,bytes:&[u8])->Result<(),String>{
 if bytes.len() as u64!=size||size==0||size>64*1024*1024||digest(bytes)!=hash{return Err("Package bytes differ from reviewed intent".into())}
 let path=package_path(dir,hash)?;
 let mut tmp=tempfile::NamedTempFile::new_in(dir).map_err(|e|e.to_string())?;
 tmp.write_all(bytes).and_then(|_|tmp.as_file().sync_all()).map_err(|e|e.to_string())?;
 match tmp.persist_noclobber(&path){
  Ok(file)=>file.sync_all().map_err(|e|e.to_string())?,
  Err(e) if e.error.kind()==std::io::ErrorKind::AlreadyExists=>{},
  Err(e)=>return Err(e.to_string()),
 }
 if read_exact(dir,hash,size)?!=bytes{return Err("Stored package collision".into())}
 sync(dir)
}
pub(crate) struct StoredTransaction{dir:PathBuf,pub id:String,pub intent:IntentRecord,pub payload:InventoryPayload}
impl StoredTransaction{
 pub(crate) fn read_package(&self,index:usize)->Result<Vec<u8>,String>{
  let e=self.intent.entries.get(index).ok_or("Unknown stored package")?;
  read_exact(&self.dir,&e.sha256,e.bytes)
 }
}
pub(crate) fn load(dir:&Path,id:&str)->Result<StoredTransaction,String>{
 let (intent,payload)=transaction_journal::load_with_inventory(dir,id)?;
 let stored=StoredTransaction{dir:dir.to_owned(),id:id.into(),intent,payload};
 for i in 0..stored.intent.entries.len(){stored.read_package(i)?;}
 Ok(stored)
}
pub(crate) fn persist(dir:&Path,intent:&IntentRecord,payload:&InventoryPayload,reader:&mut impl FnMut(usize)->Result<Vec<u8>,String>)->Result<StoredTransaction,String>{
 transaction_journal::check_directory(dir)?;payload.validate(intent)?;
 // Validate all source bytes before committing any intent. Individual
 // content-addressed payloads may remain after interruption, never an
 // executable record that references missing bytes.
 for (i,e) in intent.entries.iter().enumerate(){
  let bytes=reader(i)?;
  store_exact(dir,&e.sha256,e.bytes,&bytes)?;
 }
 let id=transaction_journal::persist_with_inventory(dir,intent,payload)?;
 load(dir,&id)
}
#[cfg(test)]
mod tests{
 use super::*;use crate::transaction_journal::FileIntent;
 fn fixture()->(IntentRecord,InventoryPayload,Vec<Vec<u8>>){
  let bytes=vec![b"one".to_vec(),b"two".to_vec()];
  let p=InventoryPayload{previous:Some(b"old".to_vec()),next:b"new".to_vec()};
  let r=IntentRecord{schema_version:1,volume_id:"test".into(),root:"/test".into(),capacity:1024*1024,destination_snapshot:digest(b"snapshot"),entries:bytes.iter().enumerate().map(|(i,b)|FileIntent{filename:format!("p{i}.zip"),sha256:digest(b),bytes:b.len() as u64,package_id:format!("p{i}"),version:"1".into(),locked:i==1}).collect(),previous_inventory_sha256:p.previous.as_deref().map(digest),next_inventory_sha256:digest(&p.next)};
  (r,p,bytes)
 }
 #[test]fn restart_reloads_exact_bytes_without_original_download(){
  let t=tempfile::tempdir().unwrap();let(r,p,b)=fixture();
  let first=persist(t.path(),&r,&p,&mut |i|Ok(b[i].clone())).unwrap();let id=first.id.clone();drop(first);
  let again=load(t.path(),&id).unwrap();assert_eq!(again.intent,r);assert_eq!(again.payload.next,p.next);
  for (i,bytes) in b.iter().enumerate(){assert_eq!(&again.read_package(i).unwrap(),bytes);}
  assert_eq!(persist(t.path(),&r,&p,&mut |i|Ok(b[i].clone())).unwrap().id,id);
 }
 #[test]fn incomplete_or_corrupt_payload_never_commits_intent(){
  let t=tempfile::tempdir().unwrap();let(r,p,b)=fixture();
  assert!(persist(t.path(),&r,&p,&mut |i|if i==0{Ok(b[0].clone())}else{Err("download interrupted".into())}).is_err());
  assert!(!fs::read_dir(t.path()).unwrap().any(|e|e.unwrap().path().extension().is_some_and(|x|x=="json")));
  fs::write(package_path(t.path(),&r.entries[0].sha256).unwrap(),b"bad").unwrap();
  assert!(persist(t.path(),&r,&p,&mut |i|Ok(b[i].clone())).is_err());
  assert_eq!(fs::read(package_path(t.path(),&r.entries[0].sha256).unwrap()).unwrap(),b"bad");
 }
 #[test]fn tampered_or_missing_stored_bytes_block_recovery(){
  let t=tempfile::tempdir().unwrap();let(r,p,b)=fixture();let s=persist(t.path(),&r,&p,&mut |i|Ok(b[i].clone())).unwrap();
  let path=package_path(t.path(),&r.entries[1].sha256).unwrap();fs::write(&path,b"bad").unwrap();
  assert!(s.read_package(1).is_err());assert!(load(t.path(),&s.id).is_err());fs::remove_file(path).unwrap();assert!(load(t.path(),&s.id).is_err());
 }
}
