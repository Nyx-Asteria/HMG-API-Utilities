//! Portable metadata is advisory until the file identity and exact digest match.
//! This module does not write anything to removable media.
use serde::{Deserialize,Serialize};
use std::{collections::HashSet,fs,io::Read,path::Path};
pub const FILENAME:&str="SPARK-Inventory.json";
const MAX_BYTES:u64=1024*1024;
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
pub struct Provenance{
 pub repository:String,pub release_tag:String,pub asset:String,pub asset_sha256:String,
 #[serde(default)]pub member:Option<String>,
 #[serde(default)]pub bundle:bool,
}
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
pub struct Build{
 pub filename:String,pub id:String,pub version:String,pub sha256:String,pub locked:bool,
 #[serde(default)]pub provenance:Option<Provenance>,
}
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
pub struct Manifest{pub schema_version:u32,pub builds:Vec<Build>}
#[derive(Debug,Serialize)]
pub struct MetadataStatus{pub status:String,pub message:String,pub manifest:Option<Manifest>}
fn hash(s:&str)->bool{s.len()==64&&s.bytes().all(|b|b.is_ascii_hexdigit()&&!b.is_ascii_uppercase())}
fn component(s:&str)->bool{!s.is_empty()&&s.len()<=255&&s!="."&&s!=".."&&!s.ends_with('.')&&!s.ends_with(' ')&&!s.chars().any(|c|c.is_control()||"/\\:<>|\"?*".contains(c))}
fn field(s:&str)->bool{!s.trim().is_empty()&&s.len()<=256&&!s.chars().any(char::is_control)}
fn identity(s:&str)->bool{!s.is_empty()&&s.len()<=128&&s.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-".contains(&b))}
fn validate(m:&Manifest)->Result<(),String>{
 if m.schema_version!=1||m.builds.len()>512{return Err("Unsupported inventory schema or build count".into())}
 let mut names=HashSet::new();
 for b in &m.builds{
  if !component(&b.filename)||!b.filename.to_ascii_lowercase().ends_with(".zip")||!identity(&b.id)||!field(&b.version)||!hash(&b.sha256)||!names.insert(b.filename.to_ascii_lowercase()){return Err("Invalid or duplicate inventory build".into())}
  if let Some(p)=&b.provenance{
   crate::sources::key(&p.repository)?;
   if !field(&p.release_tag)||!component(&p.asset)||!hash(&p.asset_sha256){return Err("Invalid asset provenance".into())}
   if let Some(member)=&p.member{if member.len()>512||!member.split('/').all(component){return Err("Invalid archive member provenance".into())}}
   if p.bundle&&p.member.is_none(){return Err("Bundle provenance requires a member path".into())}
  }
 }Ok(())
}
pub(crate) fn parse(bytes:&[u8])->Result<Manifest,String>{
 if bytes.len() as u64>MAX_BYTES{return Err("Inventory exceeds 1 MiB".into())}
 let m:Manifest=serde_json::from_slice(bytes).map_err(|e|format!("Invalid inventory: {e}"))?;validate(&m)?;Ok(m)
}
// Explicit lock changes may adopt an inspected, previously untracked build,
 // but never overwrite a conflicting existing record or invent provenance.
pub(crate) fn change_lock(prior:Option<&[u8]>,filename:&str,c:&crate::archive::Candidate,locked:bool)->Result<Vec<u8>,String>{
 let mut m=match prior{Some(b)=>parse(b)?,None=>Manifest{schema_version:1,builds:vec![]}};
 if let Some(b)=m.builds.iter_mut().find(|b|b.filename.eq_ignore_ascii_case(filename)){
  if b.id!=c.id||b.version!=c.version||b.sha256!=c.sha256{return Err("Inventory identity changed; preserve for review".into())}
  b.locked=locked;
 }else{m.builds.push(Build{filename:filename.into(),id:c.id.clone(),version:c.version.clone(),sha256:c.sha256.clone(),locked,provenance:None});}
 validate(&m)?;let bytes=serde_json::to_vec_pretty(&m).map_err(|e|e.to_string())?;
 if bytes.len() as u64>MAX_BYTES{return Err("Inventory exceeds limit".into())}Ok(bytes)
}
pub(crate) fn remove_unlocked(prior:&[u8],filename:&str,c:&crate::archive::Candidate)->Result<Vec<u8>,String>{
 let mut m=parse(prior)?;
 let index=m.builds.iter().position(|b|b.filename.eq_ignore_ascii_case(filename)).ok_or("Package lock state is unknown; explicitly unlock before deletion")?;
 let b=&m.builds[index];
 if b.id!=c.id||b.version!=c.version||b.sha256!=c.sha256{return Err("Package identity or digest differs from inventory; preserved".into())}
 if b.locked{return Err("Package is locked; unlock before deletion".into())}
 m.builds.remove(index);validate(&m)?;serde_json::to_vec_pretty(&m).map_err(|e|e.to_string())
}
pub(crate) fn retirement_inventory(r:&crate::transaction_journal::IntentRecord,p:&crate::transaction_journal::InventoryPayload)->Result<Vec<u8>,String>{
 validate_transaction_inventory(r,p)?;
 let mut m=parse(&p.next)?;
 for target in &r.retirements{
  let index=m.builds.iter().position(|b|b.filename==target.filename&&b.id==target.package_id&&b.version==target.version&&b.sha256==target.sha256&&!b.locked).ok_or("Retirement metadata changed")?;
  m.builds.remove(index);
 }
 validate(&m)?;let bytes=serde_json::to_vec_pretty(&m).map_err(|e|e.to_string())?;
 if bytes.len() as u64>MAX_BYTES{return Err("Final inventory exceeds limit".into())}
 Ok(bytes)
}
// Build the next inventory in memory. Existing records, including unknown
// or unmatched claims, remain unchanged; never promote their lock state.
pub(crate) fn append_verified(prior:Option<&[u8]>,additions:&[Build])->Result<Vec<u8>,String>{
 let mut next=match prior{Some(bytes)=>parse(bytes)?,None=>Manifest{schema_version:1,builds:vec![]}};
 for build in additions{
  if next.builds.iter().any(|b|b.filename.eq_ignore_ascii_case(&build.filename)){return Err("Inventory record already exists; preserve it for review".into())}
  next.builds.push(build.clone());
 }
 validate(&next)?;
 let bytes=serde_json::to_vec_pretty(&next).map_err(|e|e.to_string())?;
 if bytes.len() as u64>MAX_BYTES{return Err("Next inventory exceeds 1 MiB".into())}
 Ok(bytes)
}
// Validate that proposed bytes are strictly an append of the transaction's
// exact new package records, never a change to any existing lock/provenance.
pub(crate) fn validate_transaction_inventory(r:&crate::transaction_journal::IntentRecord,p:&crate::transaction_journal::InventoryPayload)->Result<(),String>{
 p.validate(r)?;
 let old=match &p.previous{Some(b)=>parse(b)?,None=>Manifest{schema_version:1,builds:vec![]}};
 let new=parse(&p.next)?;
 // Publication remains append-only. Retirement is separately authorized
 // against the exact previous inventory, never an implicit metadata removal.
 for target in &r.retirements{
  let matching:Vec<_>=old.builds.iter().filter(|b|b.filename==target.filename&&b.id==target.package_id&&b.version==target.version&&b.sha256==target.sha256&&!b.locked).collect();
  let replacement=r.entries.iter().find(|e|e.package_id==target.package_id).ok_or("Retirement replacement missing")?;
  if matching.len()!=1||crate::version_match::compare_versions(&replacement.version,&target.version)!=Some(std::cmp::Ordering::Greater){return Err("Retirement target is not an exact unlocked older build".into())}
 }
 if new.builds.len()!=old.builds.len()+r.entries.len(){return Err("Inventory count differs from transaction".into())}
 for (a,b) in old.builds.iter().zip(&new.builds){
  if serde_json::to_value(a).map_err(|e|e.to_string())?!=serde_json::to_value(b).map_err(|e|e.to_string())?{return Err("Existing inventory records changed".into())}
 }
 for e in &r.entries{
  if !new.builds[old.builds.len()..].iter().any(|b|b.filename==e.filename&&b.id==e.package_id&&b.version==e.version&&b.sha256==e.sha256&&b.locked==e.locked){
   return Err("New inventory record differs from exact transaction identity".into())
  }
 }
 Ok(())
}
fn status(status:&str,message:impl Into<String>,manifest:Option<Manifest>)->MetadataStatus{MetadataStatus{status:status.into(),message:message.into(),manifest}}
pub(crate) fn read_exact(root:&Path)->Result<Option<Vec<u8>>,String>{
  let mut matches=vec![];
  for e in fs::read_dir(root).map_err(|e|e.to_string())?{let e=e.map_err(|e|e.to_string())?;if e.file_name().to_string_lossy().eq_ignore_ascii_case(FILENAME){matches.push(e)}}
  if matches.is_empty(){return Ok(None)}if matches.len()!=1{return Err("Ambiguous inventory filename".into())}
  let e=matches.pop().unwrap();let meta=fs::symlink_metadata(e.path()).map_err(|e|e.to_string())?;
  if !meta.is_file()||meta.file_type().is_symlink(){return Err("Inventory is not a regular file".into())}
  #[cfg(windows)]{use std::os::windows::fs::MetadataExt;if meta.file_attributes()&0x400!=0{return Err("Inventory is a reparse point".into())}}
  if meta.len()>MAX_BYTES{return Err("Inventory exceeds 1 MiB".into())}
  let mut b=vec![];fs::File::open(e.path()).map_err(|e|e.to_string())?.take(MAX_BYTES+1).read_to_end(&mut b).map_err(|e|e.to_string())?;
  if b.len() as u64!=meta.len(){return Err("Inventory changed during read".into())}
  parse(&b)?;Ok(Some(b))
}
pub(crate) fn status_from_bytes(bytes:Option<&[u8]>)->MetadataStatus{
 let result=bytes.map(parse).transpose();
 match result{Ok(Some(m))=>status("present","Portable metadata parsed; origin claims are not authenticated.",Some(m)),Ok(None)=>status("missing","No portable metadata; existing builds have unknown lock state.",None),Err(e)=>status("invalid",format!("Inventory unavailable: {e}. Do not authorize destructive changes."),None)}
}
pub fn read(root:&Path)->MetadataStatus{
 let result=read_exact(root).and_then(|bytes|bytes.as_deref().map(parse).transpose());
 match result{Ok(Some(m))=>status("present","Portable metadata parsed; origin claims are not authenticated.",Some(m)),Ok(None)=>status("missing","No portable metadata; existing builds have unknown lock state.",None),Err(e)=>status("invalid",format!("Inventory unavailable: {e}. Do not authorize destructive changes."),None)}
}
#[derive(Debug,Serialize)]
pub struct Association{pub lock_state:String,pub provenance:Option<Provenance>,pub warning:Option<String>}
pub fn associate(m:&MetadataStatus,filename:&str,c:Option<&crate::archive::Candidate>)->Association{
 let unknown=|warning:Option<String>|Association{lock_state:"unknown".into(),provenance:None,warning};
 let Some(c)=c else{return unknown(None)};
 let Some(manifest)=&m.manifest else{return unknown(None)};
 let Some(b)=manifest.builds.iter().find(|b|b.filename.eq_ignore_ascii_case(filename))else{return unknown(Some("No matching inventory record".into()))};
 if b.id!=c.id||b.version!=c.version||b.sha256!=c.sha256{return unknown(Some("Inventory identity or hash mismatch; preserve file".into()))}
 Association{lock_state:if b.locked{"locked"}else{"unlocked"}.into(),provenance:b.provenance.clone(),warning:None}
}
#[cfg(test)]
mod tests{
 use super::*;
 fn fixture()->Manifest{Manifest{schema_version:1,builds:vec![Build{filename:"example.zip".into(),id:"example".into(),version:"1.0".into(),sha256:"a".repeat(64),locked:true,provenance:None}]}}
 fn candidate()->crate::archive::Candidate{crate::archive::Candidate{path:"(archive root)".into(),id:"example".into(),name:"Example".into(),version:"1.0".into(),hmgapi:"*".into(),sha256:"a".repeat(64),bytes:100,authors:vec![],requires:vec![],conflicts:vec![]}}
 #[test]fn deletion_requires_exact_unlocked_identity(){
 let c=candidate();let prior=serde_json::to_vec(&fixture()).unwrap();
 assert!(remove_unlocked(&prior,"example.zip",&c).is_err());
 let unlocked=change_lock(Some(&prior),"example.zip",&c,false).unwrap();
 let mut other=fixture().builds.remove(0);other.filename="other.zip".into();other.id="other".into();
 let both=append_verified(Some(&unlocked),&[other]).unwrap();
 let next=remove_unlocked(&both,"example.zip",&c).unwrap();assert_eq!(parse(&next).unwrap().builds.len(),1);assert_eq!(parse(&next).unwrap().builds[0].id,"other");
 assert!(remove_unlocked(&next,"example.zip",&c).is_err());
 let mut wrong=c;wrong.sha256="b".repeat(64);assert!(remove_unlocked(&both,"example.zip",&wrong).is_err());
 }
 #[test]fn explicit_lock_change_preserves_identity(){
 let prior=serde_json::to_vec(&fixture()).unwrap();let c=candidate();
 let next=change_lock(Some(&prior),"example.zip",&c,false).unwrap();assert!(!parse(&next).unwrap().builds[0].locked);
 let adopted=change_lock(None,"example.zip",&c,true).unwrap();assert!(parse(&adopted).unwrap().builds[0].locked);assert!(parse(&adopted).unwrap().builds[0].provenance.is_none());
 let mut wrong=c;wrong.sha256="b".repeat(64);assert!(change_lock(Some(&prior),"example.zip",&wrong,false).is_err());assert!(change_lock(Some(b"bad"),"example.zip",&wrong,true).is_err());
 }
 #[test]fn exact_lock(){let m=status("present","",Some(fixture()));let mut c=candidate();assert_eq!(associate(&m,"EXAMPLE.zip",Some(&c)).lock_state,"locked");c.sha256="b".repeat(64);assert_eq!(associate(&m,"example.zip",Some(&c)).lock_state,"unknown");}
 #[test]fn missing_metadata_preserved(){let d=tempfile::tempdir().unwrap();assert_eq!(read(d.path()).status,"missing");assert!(!d.path().join(FILENAME).exists());}
 #[test]fn corrupt_metadata_preserved(){let d=tempfile::tempdir().unwrap();let p=d.path().join(FILENAME);fs::write(&p,b"invalid").unwrap();assert_eq!(read(d.path()).status,"invalid");assert_eq!(fs::read(p).unwrap(),b"invalid");}
 #[test]fn duplicate_case_rejected(){let mut m=fixture();let mut b=m.builds[0].clone();b.filename="EXAMPLE.ZIP".into();m.builds.push(b);assert!(validate(&m).is_err());}
 #[test]fn traversal_rejected(){let mut m=fixture();m.builds[0].filename="../example.zip".into();assert!(validate(&m).is_err());}
 #[test]fn append_preserves_prior(){
  let prior=serde_json::to_vec(&fixture()).unwrap();let mut new=fixture().builds.remove(0);
  new.filename="other.zip".into();new.id="other".into();new.locked=false;
  let bytes=append_verified(Some(&prior),&[new]).unwrap();let m=parse(&bytes).unwrap();
  assert_eq!(m.builds.len(),2);assert!(m.builds[0].locked);assert!(!m.builds[1].locked);
  assert_eq!(serde_json::to_value(&m.builds[0]).unwrap(),serde_json::to_value(&fixture().builds[0]).unwrap());
 }
 #[test]fn append_refuses_collision_or_corruption(){
  let m=fixture();let prior=serde_json::to_vec(&m).unwrap();
  assert!(append_verified(Some(&prior),&m.builds).is_err());
  assert!(append_verified(Some(b"invalid"),&m.builds).is_err());
  assert!(append_verified(None,&m.builds).is_ok());
 }
 #[test]fn roundtrip(){let m=fixture();assert!(parse(&serde_json::to_vec(&m).unwrap()).is_ok());}
}
