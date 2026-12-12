//! Integrated add-only transaction execution. Internal only, not a Tauri command.
//! Requires caller-established exclusive destination ownership and a trusted
//! local journal directory. Path-based checks cannot eliminate mount-swap races.
use crate::{publication as fsops,transaction::{Observed,Next,Recovery,recover},transaction_journal::{self,IntentRecord,InventoryPayload}};
use sha2::{Sha256,Digest};
use std::{fs,path::Path,sync::atomic::{AtomicBool,Ordering}};

#[derive(Clone,Debug,PartialEq,Eq)]
pub(crate) enum Progress{Checking,Staging{index:usize,total:usize},Publishing{index:usize,total:usize},CommittingInventory,Complete}
#[derive(Debug,PartialEq,Eq)]
pub(crate) enum Outcome{Complete,Paused}
fn check_guard(guard:&mut impl FnMut()->Result<(),String>)->Result<(),String>{guard()}
fn paths(root:&Path,stage:&Path,updates:&Path)->Result<(),String>{
 for p in [root,stage,updates]{fsops::directory(p)?;}
 let root=root.canonicalize().map_err(|e|e.to_string())?;
 let stage=stage.canonicalize().map_err(|e|e.to_string())?;
 let updates=updates.canonicalize().map_err(|e|e.to_string())?;
 let rel=updates.strip_prefix(&root).map_err(|_|"Updates outside destination root")?;
 let parts:Vec<_>=rel.components().map(|c|c.as_os_str().to_string_lossy().into_owned()).collect();
 let stage_rel=stage.strip_prefix(&root).map_err(|_|"Stage outside destination root")?;
 if parts.len()!=2||!parts[0].eq_ignore_ascii_case("HMGAPI")||!parts[1].eq_ignore_ascii_case("updates")||!((stage_rel.components().count()==1&&!stage_rel.to_string_lossy().eq_ignore_ascii_case("HMGAPI"))||(stage_rel.components().count()==3&&stage_rel.parent()==Some(Path::new(".SPARK").join("Transactions").as_path())&&stage_rel.file_name().and_then(|n|n.to_str()).is_some_and(crate::inventory_route::valid_stage_name))){
  return Err("Unexpected transaction directory layout".into())
 }
 Ok(())
}
fn final_state(updates:&Path,name:&str,hash:&str,size:u64)->Result<Observed,String>{
 let mut matching=Vec::new();
 for e in fs::read_dir(updates).map_err(|e|e.to_string())?{
  let e=e.map_err(|e|e.to_string())?;
  if e.file_name().to_string_lossy().eq_ignore_ascii_case(name){matching.push(e.path());}
 }
 if matching.is_empty(){return Ok(Observed::Missing)}
 // Exact casing is required on recovery; do not adopt a foreign case variant.
 if matching.len()!=1||matching[0].file_name()!=Some(std::ffi::OsStr::new(name)){return Ok(Observed::Different)}
 Ok(fsops::observe(&matching[0],hash,size))
}
fn inventory_state(r:&IntentRecord,p:&InventoryPayload,root:&Path,stage:&Path,all_final:bool)->Result<Observed,String>{
 let current=fsops::inventory_path(root)?;
 let backup=stage.join("inventory.previous");
 let pending=fsops::observe(&stage.join("inventory.part"),&r.next_inventory_sha256,p.next.len() as u64);
 if matches!(pending,Observed::Different|Observed::Unreadable){return Ok(Observed::Different)}
 let old_backup=match &p.previous{
  Some(b)=>fsops::observe(&backup,r.previous_inventory_sha256.as_deref().unwrap(),b.len() as u64),
  None=>match fs::symlink_metadata(&backup){Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Observed::Missing,_=>Observed::Different}
 };
 if matches!(old_backup,Observed::Different|Observed::Unreadable){return Ok(Observed::Different)}
 if !all_final&&(old_backup!=Observed::Missing||pending!=Observed::Missing){return Ok(Observed::Different)}
 match (&p.previous,current){
  (_,Some(path)) if fsops::observe(&path,&r.next_inventory_sha256,p.next.len() as u64)==Observed::Exact=>{
   if !all_final||pending!=Observed::Missing||(p.previous.is_some()&&old_backup!=Observed::Exact){Ok(Observed::Different)}else{Ok(Observed::Exact)}
  },
  (Some(old),Some(path)) if old_backup==Observed::Missing&&fsops::observe(&path,r.previous_inventory_sha256.as_deref().unwrap(),old.len() as u64)==Observed::Exact=>Ok(Observed::Missing),
  (Some(_),None) if all_final&&old_backup==Observed::Exact=>Ok(Observed::Missing),
  (None,None) if old_backup==Observed::Missing=>Ok(Observed::Missing),
  _=>Ok(Observed::Different)
 }
}
// Read all planned destinations before any mutation, including inventory.
// Unknown unrelated files are never removed by this engine.
pub(crate) fn inspect(r:&IntentRecord,p:&InventoryPayload,root:&Path,stage:&Path,updates:&Path)->Result<Recovery,String>{
 paths(root,stage,updates)?;
 let j=r.model();let mut observed=Vec::new();
 for (i,e) in j.entries.iter().enumerate(){
  let staged=fsops::observe(&stage.join(format!("package-{i:03}.part")),&e.sha256,e.bytes);
  let published=final_state(updates,&e.filename,&e.sha256,e.bytes)?;
  // Duplicate stage/final bytes can be legitimate after an interrupted
  // operation but require review: don't silently adopt a colliding final.
  if staged==Observed::Exact&&published==Observed::Exact{return Ok(Recovery::ReviewRequired)}
  observed.push((staged,published));
 }
 let all_final=observed.iter().all(|(_,f)|*f==Observed::Exact);
 let metadata=inventory_state(r,p,root,stage,all_final)?;
 Ok(recover(&j,&r.volume_id,&r.root,r.capacity,&observed,metadata))
}
// A cancellation request pauses at safe boundaries. Once inventory commit
// begins, finish that short phase or return a recoverable error; don't split
// it deliberately. A paused transaction can already have published packages.
pub(crate) fn execute(
 local:&Path,id:&str,root:&Path,stage:&Path,updates:&Path,
 guard:&mut impl FnMut()->Result<(),String>,
 validate_inventory:&impl Fn(&IntentRecord,&InventoryPayload)->Result<(),String>,
 read_package:&mut impl FnMut(usize)->Result<Vec<u8>,String>,
 canceled:&AtomicBool,progress:&mut impl FnMut(Progress)
)->Result<Outcome,String>{
 let held_root=crate::destination::HeldDirectory::open(root)?;
 let held_stage=crate::destination::HeldDirectory::open(stage)?;
 let held_updates=crate::destination::HeldDirectory::open(updates)?;
 execute_held(local,id,&held_root,&held_stage,&held_updates,guard,validate_inventory,read_package,canceled,progress)
}
pub(crate) fn execute_held(
 local:&Path,id:&str,held_root:&crate::destination::HeldDirectory,held_stage:&crate::destination::HeldDirectory,held_updates:&crate::destination::HeldDirectory,
 guard:&mut impl FnMut()->Result<(),String>,
 validate_inventory:&impl Fn(&IntentRecord,&InventoryPayload)->Result<(),String>,
 read_package:&mut impl FnMut(usize)->Result<Vec<u8>,String>,
 canceled:&AtomicBool,progress:&mut impl FnMut(Progress)
)->Result<Outcome,String>{
 let root=held_root.path();let stage=held_stage.path();let updates=held_updates.path();
 let mut check=||{guard()?;held_root.check()?;held_stage.check()?;held_updates.check()?;if !held_root.same_volume(held_stage)||!held_root.same_volume(held_updates){return Err("Transaction crosses filesystem boundary".into())}Ok(())};
 let guard=&mut check;
 let (r,p)=transaction_journal::load_with_inventory(local,id)?;
 validate_inventory(&r,&p)?;
 let j=r.model();
 // Never trust a journal-supplied path for destination selection.
 // Caller binds guard to the independently validated original device.
 check_guard(guard)?;progress(Progress::Checking);
 let initial=inspect(&r,&p,root,stage,updates)?;
 let actions=match initial{
  Recovery::Complete=>{progress(Progress::Complete);return Ok(Outcome::Complete)},
  Recovery::PackagesVerifiedMetadataPending=>vec![Next::VerifyPublished;j.entries.len()],
  Recovery::Pending(a)=>a,
  _=>return Err("Transaction state needs review; files preserved".into())
 };
 let total=actions.len();
 // All incoming packages are staged before the first new final file appears.
 for (i,a) in actions.iter().enumerate(){
  if canceled.load(Ordering::Acquire){return Ok(Outcome::Paused)}
  if *a==Next::Stage{
   check_guard(guard)?;progress(Progress::Staging{index:i,total});
   let bytes=read_package(i)?;
   if canceled.load(Ordering::Acquire){return Ok(Outcome::Paused)}
   let entry=&j.entries[i];if bytes.len() as u64!=entry.bytes{return Err("Staging size mismatch".into())}
   fsops::relative_create(held_stage,&format!("package-{i:03}.part"),&bytes,&entry.sha256,guard)?;
  }
 }
 check_guard(guard)?;
 let ready=inspect(&r,&p,root,stage,updates)?;
 let publish=match ready{
  Recovery::Pending(a) if a.iter().all(|n|matches!(n,Next::Publish|Next::VerifyPublished))=>a,
  Recovery::PackagesVerifiedMetadataPending=>vec![Next::VerifyPublished;total],
  Recovery::Complete=>{progress(Progress::Complete);return Ok(Outcome::Complete)},
  _=>return Err("Transaction changed after staging; files preserved".into())
 };
 for (i,a) in publish.iter().enumerate(){
  if canceled.load(Ordering::Acquire){return Ok(Outcome::Paused)}
  if *a==Next::Publish{
   check_guard(guard)?;progress(Progress::Publishing{index:i,total});
   if canceled.load(Ordering::Acquire){return Ok(Outcome::Paused)}
   let entry=&j.entries[i];
   fsops::relative_publish(held_stage,&format!("package-{i:03}.part"),held_updates,&entry.filename,&entry.sha256,entry.bytes,guard)?;
  }
 }
 if canceled.load(Ordering::Acquire){return Ok(Outcome::Paused)}
 check_guard(guard)?;progress(Progress::CommittingInventory);
 fsops::commit_inventory_held(&r,&p,held_stage,held_updates,held_root,guard)?;
 check_guard(guard)?;
 if inspect(&r,&p,root,stage,updates)?!=Recovery::Complete{return Err("Final transaction readback incomplete; recovery required".into())}
 progress(Progress::Complete);Ok(Outcome::Complete)
}

#[cfg(test)]mod tests{
 use super::*;
 use crate::transaction_journal::{FileIntent,persist_with_inventory};
 use std::path::PathBuf;
 fn digest(b:&[u8])->String{format!("{:x}",Sha256::digest(b))}
 struct Fixture{_temp:tempfile::TempDir,local:PathBuf,root:PathBuf,stage:PathBuf,updates:PathBuf,id:String}
 impl Fixture{
  fn new()->Self{
   let d=tempfile::tempdir().unwrap();let local=d.path().join("local");let root=d.path().join("drive");
   let stage=root.join("transaction");let updates=root.join("HMGAPI/updates");
   for p in [&local,&stage,&updates]{fs::create_dir_all(p).unwrap();}
   let r=IntentRecord{retirements:vec![],schema_version:1,volume_id:"fixture".into(),root:"fixture".into(),capacity:1_000_000,
    destination_snapshot:digest(b"scan"),entries:[b"first".as_slice(),b"second".as_slice()].iter().enumerate().map(|(i,b)|FileIntent{filename:format!("p{i}.zip"),sha256:digest(b),bytes:b.len() as u64,package_id:format!("p{i}"),version:"1".into(),locked:i==0}).collect(),
    previous_inventory_sha256:Some(digest(b"old")),next_inventory_sha256:digest(b"new")};
   let p=InventoryPayload{previous:Some(b"old".to_vec()),next:b"new".to_vec()};
   fs::write(root.join("SPARK-Inventory.json"),b"old").unwrap();
   fs::write(updates.join("unknown.txt"),b"untouched").unwrap();
   let id=persist_with_inventory(&local,&r,&p).unwrap();
   Self{_temp:d,local,root,stage,updates,id}
  }
  fn run(&self,c:&AtomicBool,progress:&mut impl FnMut(Progress),reader:&mut impl FnMut(usize)->Result<Vec<u8>,String>)->Result<Outcome,String>{
   execute(&self.local,&self.id,&self.root,&self.stage,&self.updates,&mut ||Ok(()),&|_,_|Ok(()),reader,c,progress)
  }
 }
 fn read(i:usize)->Result<Vec<u8>,String>{Ok(if i==0{b"first".to_vec()}else{b"second".to_vec()})}
 #[test]fn cancel_resume_no_redownload(){
  let f=Fixture::new();let c=AtomicBool::new(false);
  let result=f.run(&c,&mut |p|if p== (Progress::Publishing{index:1,total:2}){c.store(true,Ordering::Release)},&mut read).unwrap();
  assert_eq!(result,Outcome::Paused);assert_eq!(fs::read(f.updates.join("p0.zip")).unwrap(),b"first");
  assert!(!f.updates.join("p1.zip").exists());assert_eq!(fs::read(f.root.join("SPARK-Inventory.json")).unwrap(),b"old");
  c.store(false,Ordering::Release);
  assert_eq!(f.run(&c,&mut |_|{},&mut |_|Err("must not re-download staged package".into())).unwrap(),Outcome::Complete);
  assert_eq!(fs::read(f.root.join("SPARK-Inventory.json")).unwrap(),b"new");assert_eq!(fs::read(f.stage.join("inventory.previous")).unwrap(),b"old");
  assert_eq!(fs::read(f.updates.join("unknown.txt")).unwrap(),b"untouched");
  assert_eq!(f.run(&c,&mut |_|{},&mut |_|Err("already complete".into())).unwrap(),Outcome::Complete);
 }
 #[test]fn preflight_collision_blocks_whole_batch(){
  let f=Fixture::new();fs::write(f.updates.join("P1.ZIP"),b"foreign").unwrap();
  assert!(f.run(&AtomicBool::new(false),&mut |_|{},&mut read).is_err());
  assert!(!f.stage.join("package-000.part").exists());assert!(!f.updates.join("p0.zip").exists());
  assert_eq!(fs::read(f.updates.join("P1.ZIP")).unwrap(),b"foreign");
 }
 #[test]fn invalid_second_download_never_publishes_first(){
  let f=Fixture::new();assert!(f.run(&AtomicBool::new(false),&mut |_|{},&mut |i|if i==0{read(i)}else{Ok(b"tamper".to_vec())}).is_err());
  assert!(!f.updates.join("p0.zip").exists());assert_eq!(fs::read(f.root.join("SPARK-Inventory.json")).unwrap(),b"old");
 }
 #[test]fn schema_rejection_precedes_mutation(){
  let f=Fixture::new();assert!(execute(&f.local,&f.id,&f.root,&f.stage,&f.updates,&mut ||Ok(()),&|_,_|Err("invalid inventory schema".into()),&mut read,&AtomicBool::new(false),&mut |_|{}).is_err());
  assert_eq!(fs::read_dir(f.stage).unwrap().count(),0);
 }
 #[test]fn guard_failure_precedes_mutation(){
  let f=Fixture::new();assert!(execute(&f.local,&f.id,&f.root,&f.stage,&f.updates,&mut ||Err("wrong destination".into()),&|_,_|Ok(()),&mut read,&AtomicBool::new(false),&mut |_|{}).is_err());
  assert_eq!(fs::read_dir(f.stage).unwrap().count(),0);
 }
}

#[cfg(all(test,target_os="linux"))]
mod held_tests{
 use super::*;use crate::{destination::HeldDirectory,transaction_journal::{FileIntent,IntentRecord,InventoryPayload},recovery_store};
 #[test]fn changed_destination_after_progress_does_not_receive_package(){
  let t=tempfile::tempdir().unwrap();let local=t.path().join("local");let root=t.path().join("root");
  let stage=root.join("stage");let updates=root.join("HMGAPI/updates");
  for d in [&local,&stage,&updates]{fs::create_dir_all(d).unwrap();}
  let bytes=b"package";let hash=|b:&[u8]|format!("{:x}",Sha256::digest(b));
  let payload=InventoryPayload{previous:None,next:b"new".to_vec()};
  let intent=IntentRecord{retirements:vec![],schema_version:1,volume_id:"fixture".into(),root:root.to_string_lossy().into_owned(),capacity:1024*1024,destination_snapshot:hash(b"snapshot"),entries:vec![FileIntent{filename:"a.zip".into(),sha256:hash(bytes),bytes:bytes.len() as u64,package_id:"a".into(),version:"1".into(),locked:false}],previous_inventory_sha256:None,next_inventory_sha256:hash(&payload.next)};
  let stored=recovery_store::persist(&local,&intent,&payload,&mut |_|Ok(bytes.to_vec())).unwrap();
  let r=HeldDirectory::open(&root).unwrap();let s=HeldDirectory::open(&stage).unwrap();let u=HeldDirectory::open(&updates).unwrap();
  let mut replaced=false;
  let result=execute_held(&local,&stored.id,&r,&s,&u,&mut ||Ok(()),&|_,_|Ok(()),&mut |i|stored.read_package(i),&AtomicBool::new(false),&mut |event|{
   if matches!(event,Progress::Publishing{..})&&!replaced{
    fs::rename(&updates,root.join("HMGAPI/original")).unwrap();fs::create_dir(&updates).unwrap();replaced=true;
   }
  });
  assert!(replaced);assert!(result.is_err());assert!(!updates.join("a.zip").exists());assert!(!root.join("HMGAPI/original/a.zip").exists());assert_eq!(fs::read(stage.join("package-000.part")).unwrap(),bytes);
 }
}
