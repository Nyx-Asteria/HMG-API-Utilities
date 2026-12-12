//! Transaction-owned staging directory, outside HMGAPI/updates.
//! A marker links a directory to locally persisted intent. It is evidence,
//! not authentication or permission to adopt an arbitrary final package.
use crate::{destination::{Destination,HeldDirectory},publication,recovery_store::StoredTransaction};
use sha2::{Digest,Sha256};
use std::{fs,path::Path};
const MARKER:&str="SPARK-Transaction";
fn name(id:&str)->Result<String,String>{
 if id.len()!=64||!id.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)){return Err("Invalid transaction identifier".into())}
 Ok(format!("SPARK-TXN-{id}"))
}
fn marker(id:&str)->Vec<u8>{format!("SPARK transaction v1\n{id}\n").into_bytes()}
fn digest(b:&[u8])->String{format!("{:x}",Sha256::digest(b))}
pub(crate) struct OwnedStage{held:HeldDirectory,id:String}
impl OwnedStage{
 #[cfg(any(target_os="linux",windows))]
 pub(crate) fn create(destination:&Destination,stored:&StoredTransaction)->Result<Self,String>{
  destination.check()?;
  let held=crate::inventory_route::create_stage(destination.root(),&name(&stored.id)?)?;
  let bytes=marker(&stored.id);
  publication::relative_create(&held,MARKER,&bytes,&digest(&bytes),&mut ||destination.check())?;
  let stage=Self{held,id:stored.id.clone()};stage.check(destination)?;Ok(stage)
 }
 #[cfg(any(target_os="linux",windows))]
 pub(crate) fn reopen(destination:&Destination,stored:&StoredTransaction)->Result<Self,String>{
  destination.check()?;
  let path=crate::inventory_route::stage_path(destination.root(),&name(&stored.id)?)?.ok_or("Missing transaction stage")?;
  let held=HeldDirectory::open(&path)?;
  let stage=Self{held,id:stored.id.clone()};stage.check(destination)?;Ok(stage)
 }
 #[cfg(any(target_os="linux",windows))]
 pub(crate) fn check(&self,destination:&Destination)->Result<(),String>{
  destination.check()?;self.held.check()?;
  crate::inventory_route::check_stage(destination.root(),&self.held,&name(&self.id)?)?;
  let bytes=marker(&self.id);
  publication::relative_verify(&self.held,MARKER,&digest(&bytes),bytes.len() as u64)
 }
 // Retain a small marker receipt. Only the exact old inventory backup
 // can be reclaimed here; never recursively delete a directory.
 pub(crate) fn compact_completed(&self,destination:&Destination,stored:&StoredTransaction)->Result<(),String>{
  if !stored.completed()?{return Err("Transaction not durably completed".into())}
  self.check(destination)?;self.review_entries(stored)?;
  if !stored.intent.retirements.is_empty(){return Err("Use retirement-specific compaction".into())}

  let updates=destination.updates().ok_or("Missing completed updates directory")?;
  for e in &stored.intent.entries{publication::relative_verify(updates,&e.filename,&e.sha256,e.bytes)?;}
  crate::inventory_route::InventoryRoute::open(destination.root())?.verify(&stored.intent.next_inventory_sha256,stored.payload.next.len() as u64)?;
  // No pending object is eligible for cleanup, even if its bytes match.
  for entry in fs::read_dir(self.path()).map_err(|e|e.to_string())?{
   let n=entry.map_err(|e|e.to_string())?.file_name();
   if n!=MARKER&&n!="inventory.previous"{return Err("Unexpected completed stage contents; preserved".into())}
  }
  if let Some(old)=&stored.payload.previous{
   let hash=stored.intent.previous_inventory_sha256.as_deref().ok_or("Missing previous inventory digest")?;
   match fs::symlink_metadata(self.path().join("inventory.previous")){
    Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{},
    Err(e)=>return Err(e.to_string()),
    Ok(_)=>publication::relative_remove_verified(&self.held,"inventory.previous",hash,old.len() as u64,&mut ||{self.check(destination)?;self.review_entries(stored)})?
   }
  }
  self.check(destination)
 }
 pub(crate) fn compact_retirement(&self,destination:&Destination,stored:&StoredTransaction,final_bytes:&[u8])->Result<(),String>{
  if !stored.completed()?||stored.intent.retirements.is_empty(){return Err("No completed retirement".into())}
  let updates=destination.updates().ok_or("Missing completed updates")?;
  let final_hash=digest(final_bytes);
  let mut guard=||{self.check(destination)?;self.review_entries(stored)?;
   crate::inventory_route::InventoryRoute::open(destination.root())?.verify(&final_hash,final_bytes.len() as u64)?;
   for e in &stored.intent.entries{publication::relative_verify(updates,&e.filename,&e.sha256,e.bytes)?;}Ok(())};
  guard()?;
  // Only exact named owned files are reclaimed. Missing means already reclaimed.
  let mut files=Vec::new();
  for (i,e) in stored.intent.retirements.iter().enumerate(){files.push((format!("retired-{i:03}.package"),e.sha256.clone(),e.bytes));}
  files.push(("retirement.inventory.previous".into(),stored.intent.next_inventory_sha256.clone(),stored.payload.next.len() as u64));
  files.push(("retirement.inventory.part".into(),final_hash.clone(),final_bytes.len() as u64));
  if let Some(old)=&stored.payload.previous{files.push(("inventory.previous".into(),digest(old),old.len() as u64));}
  for (name,hash,size) in &files{
   match publication::observe(&self.path().join(name),hash,*size){crate::transaction::Observed::Exact|crate::transaction::Observed::Missing=>{},_=>return Err("Unexpected retirement cleanup file; preserved".into())}
  }
  for (name,hash,size) in files{if publication::observe(&self.path().join(&name),&hash,size)==crate::transaction::Observed::Exact{publication::relative_remove_verified(&self.held,&name,&hash,size,&mut guard)?;}}
  guard()
 }
 // Called only after full compaction and durable local completion. Keep
 // the marker until every other stage entry is proven absent.
 pub(crate) fn remove_compacted(self,destination:&Destination,stored:&StoredTransaction)->Result<(),String>{
  if !stored.completed()?{return Err("Transaction not durably completed".into())}
  self.check(destination)?;self.review_entries(stored)?;
  for e in fs::read_dir(self.path()).map_err(|e|e.to_string())?{
   if e.map_err(|e|e.to_string())?.file_name()!=MARKER{return Err("Completed stage still contains recovery evidence".into())}
  }
  stored.authorize_stage_cleanup()?;
  let bytes=marker(&self.id);
  publication::relative_remove_verified(&self.held,MARKER,&digest(&bytes),bytes.len() as u64,&mut ||destination.check())?;
  crate::inventory_route::remove_empty_stage(destination.root(),self.held)
 }
 // An interruption after marker deletion leaves an empty directory.
 // Only the prior durable local cleanup permit authorizes its removal.
 pub(crate) fn resume_empty_cleanup(destination:&Destination,stored:&StoredTransaction)->Result<bool,String>{
  if !stored.stage_cleanup_authorized()?{return Ok(false)}
  let Some(path)=crate::inventory_route::stage_path(destination.root(),&name(&stored.id)?)? else{return Ok(true)};
  let stage=HeldDirectory::open(&path)?;
  if fs::read_dir(stage.path()).map_err(|e|e.to_string())?.next().is_some(){return Ok(false)}
  crate::inventory_route::remove_empty_stage(destination.root(),stage)?;Ok(true)
 }
 // Historical marker-only stages can be removed using durable local
 // completion, even if subsequent authorized edits changed the inventory.
 // Payload-bearing stages still require the full exact compaction checks.
 pub(crate) fn cleanup_historical(destination:&Destination,stored:&StoredTransaction)->Result<bool,String>{
  if !stored.completed()?{return Ok(false)}
  if Self::resume_empty_cleanup(destination,stored)?{return Ok(true)}
  let stage=Self::reopen(destination,stored)?;
  stage.review_entries(stored)?;
  for e in fs::read_dir(stage.path()).map_err(|e|e.to_string())?{
   if e.map_err(|e|e.to_string())?.file_name()!=MARKER{return Ok(false)}
  }
  stage.remove_compacted(destination,stored)?;Ok(true)
 }
 pub(crate) fn path(&self)->&Path{self.held.path()}
 pub(crate) fn held(&self)->&HeldDirectory{&self.held}
 // Reject unknown stage entries before execution. Never clean them up.
 pub(crate) fn review_entries(&self,stored:&StoredTransaction)->Result<(),String>{
  if stored.id!=self.id{return Err("Wrong transaction stage".into())}
  for entry in fs::read_dir(self.path()).map_err(|e|e.to_string())?{
   let entry=entry.map_err(|e|e.to_string())?;
   let n=entry.file_name();let n=n.to_str().ok_or("Non-Unicode stage entry")?;
   let allowed=n==MARKER||n=="inventory.part"||(stored.payload.previous.is_some()&&n=="inventory.previous")||(0..stored.intent.entries.len()).any(|i|n==format!("package-{i:03}.part"))||(!stored.intent.retirements.is_empty()&&(n=="retirement.inventory.part"||n=="retirement.inventory.previous"||(0..stored.intent.retirements.len()).any(|i|n==format!("retired-{i:03}.package"))));
   if !allowed{return Err(format!("Unexpected stage entry {n}; preserved"))}
   let m=fs::symlink_metadata(entry.path()).map_err(|e|e.to_string())?;
   if !m.is_file()||m.file_type().is_symlink(){return Err("Unexpected stage object; preserved".into())}
   #[cfg(windows)]{use std::os::windows::fs::MetadataExt;if m.file_attributes()&0x400!=0{return Err("Unexpected stage reparse point".into())}}
  }
  Ok(())
 }
}
#[cfg(all(test,any(target_os="linux",windows)))]
mod tests{
 use super::*;use crate::{transaction_journal::{IntentRecord,InventoryPayload,FileIntent},recovery_store};
 fn fixture(dir:&Path)->StoredTransaction{
  let p=InventoryPayload{previous:None,next:b"new".to_vec()};
  let r=IntentRecord{retirements:vec![],schema_version:1,volume_id:"fixture".into(),root:"/fixture".into(),capacity:1024*1024,destination_snapshot:digest(b"snapshot"),entries:vec![FileIntent{filename:"a.zip".into(),sha256:digest(b"package"),bytes:7,package_id:"a".into(),version:"1".into(),locked:false}],previous_inventory_sha256:None,next_inventory_sha256:digest(&p.next)};
  recovery_store::persist(dir,&r,&p,&mut |_|Ok(b"package".to_vec())).unwrap()
 }
 #[test]fn exclusive_creation_reopen_and_foreign_files(){
  let t=tempfile::tempdir().unwrap();let local=tempfile::tempdir().unwrap();
  let stored=fixture(local.path());let d=Destination::open(t.path()).unwrap();
  let stage=OwnedStage::create(&d,&stored).unwrap();stage.review_entries(&stored).unwrap();
  assert!(OwnedStage::create(&d,&stored).is_err());
  drop(stage);let stage=OwnedStage::reopen(&d,&stored).unwrap();
  fs::write(stage.path().join("foreign"),b"keep").unwrap();
  assert!(stage.review_entries(&stored).is_err());assert_eq!(fs::read(stage.path().join("foreign")).unwrap(),b"keep");
  drop(stage);
  fs::write(t.path().join(name(&stored.id).unwrap()).join(MARKER),b"wrong").unwrap();
  assert!(OwnedStage::reopen(&d,&stored).is_err());
 }
 #[test]fn compact_only_verified_completed_backup(){
  let t=tempfile::tempdir().unwrap();let local=tempfile::tempdir().unwrap();
  let mut stored=fixture(local.path());stored.payload.previous=Some(b"old".to_vec());
  stored.intent.previous_inventory_sha256=Some(digest(b"old"));
  let stored=recovery_store::persist(local.path(),&stored.intent,&stored.payload,&mut |_|Ok(b"package".to_vec())).unwrap();
  let mut d=Destination::open(t.path()).unwrap();d.ensure_updates().unwrap();
  let stage=OwnedStage::create(&d,&stored).unwrap();
  fs::write(d.updates().unwrap().path().join("a.zip"),b"package").unwrap();
  fs::write(d.root().path().join("SPARK-Inventory.json"),b"new").unwrap();
  fs::write(stage.path().join("inventory.previous"),b"old").unwrap();
  assert!(stage.compact_completed(&d,&stored).is_err());
  recovery_store::mark_complete(local.path(),&stored.id).unwrap();
  fs::write(stage.path().join("foreign"),b"keep").unwrap();
  assert!(stage.compact_completed(&d,&stored).is_err());
  assert!(stage.path().join("inventory.previous").exists());
  fs::remove_file(stage.path().join("foreign")).unwrap();
  stage.compact_completed(&d,&stored).unwrap();
  assert!(!stage.path().join("inventory.previous").exists());
  assert!(stage.path().join(MARKER).exists());
  stage.compact_completed(&d,&stored).unwrap();
  assert_eq!(fs::read(d.updates().unwrap().path().join("a.zip")).unwrap(),b"package");
 }
 #[test]fn completed_compaction_removes_stage_without_touching_package(){
  let t=tempfile::tempdir().unwrap();let local=tempfile::tempdir().unwrap();
  let stored=fixture(local.path());let mut d=Destination::open(t.path()).unwrap();d.ensure_updates().unwrap();
  let stage=OwnedStage::create(&d,&stored).unwrap();let path=stage.path().to_owned();
  fs::write(d.updates().unwrap().path().join("a.zip"),b"package").unwrap();
  fs::write(d.root().path().join("SPARK-Inventory.json"),b"new").unwrap();
  recovery_store::mark_complete(local.path(),&stored.id).unwrap();
  stage.compact_completed(&d,&stored).unwrap();
  stage.remove_compacted(&d,&stored).unwrap();
  assert!(!path.exists());
  assert!(stored.completed().unwrap());assert!(stored.stage_cleanup_authorized().unwrap());
  assert_eq!(fs::read(d.updates().unwrap().path().join("a.zip")).unwrap(),b"package");
  assert_eq!(fs::read(d.root().path().join("SPARK-Inventory.json")).unwrap(),b"new");
 }
 #[test]fn historical_marker_only_cleanup_preserves_unknown_and_pending(){
  let t=tempfile::tempdir().unwrap();let local=tempfile::tempdir().unwrap();
  let stored=fixture(local.path());let d=Destination::open(t.path()).unwrap();
  let stage=OwnedStage::create(&d,&stored).unwrap();let path=stage.path().to_owned();drop(stage);
  assert!(!OwnedStage::cleanup_historical(&d,&stored).unwrap());
  recovery_store::mark_complete(local.path(),&stored.id).unwrap();
  fs::write(path.join("foreign"),b"keep").unwrap();
  assert!(OwnedStage::cleanup_historical(&d,&stored).is_err());
  assert_eq!(fs::read(path.join("foreign")).unwrap(),b"keep");
  fs::remove_file(path.join("foreign")).unwrap();
  assert!(OwnedStage::cleanup_historical(&d,&stored).unwrap());
  assert!(!path.exists());
 }
 #[test]fn interrupted_cleanup_requires_durable_permit(){
  let t=tempfile::tempdir().unwrap();let local=tempfile::tempdir().unwrap();
  let stored=fixture(local.path());let d=Destination::open(t.path()).unwrap();
  let stage=OwnedStage::create(&d,&stored).unwrap();
  let path=stage.path().to_owned();drop(stage);
  recovery_store::mark_complete(local.path(),&stored.id).unwrap();
  fs::remove_file(path.join(MARKER)).unwrap();
  assert!(!OwnedStage::resume_empty_cleanup(&d,&stored).unwrap());
  assert!(path.exists());
  stored.authorize_stage_cleanup().unwrap();
  fs::write(path.join("foreign"),b"keep").unwrap();
  assert!(!OwnedStage::resume_empty_cleanup(&d,&stored).unwrap());
  assert_eq!(fs::read(path.join("foreign")).unwrap(),b"keep");
  fs::remove_file(path.join("foreign")).unwrap();
  assert!(OwnedStage::resume_empty_cleanup(&d,&stored).unwrap());
  assert!(!path.exists());
  assert!(OwnedStage::resume_empty_cleanup(&d,&stored).unwrap());
 }
 #[test]fn existing_unmarked_directory_is_never_adopted(){
  let t=tempfile::tempdir().unwrap();let local=tempfile::tempdir().unwrap();let stored=fixture(local.path());
  fs::create_dir(t.path().join(name(&stored.id).unwrap())).unwrap();let d=Destination::open(t.path()).unwrap();
  assert!(OwnedStage::create(&d,&stored).is_err());assert!(OwnedStage::reopen(&d,&stored).is_err());
 }
}
