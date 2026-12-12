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
 if size==0||size>crate::limits::PACKAGE{return Err("Invalid local package size".into())}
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
 if bytes.len() as u64!=size||size==0||size>crate::limits::PACKAGE||digest(bytes)!=hash{return Err("Package bytes differ from reviewed intent".into())}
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
// A bounded application-owned store. Ordinary previews never open it.
// In-process serialization covers quota admission and all persistent writes.
// Native process lock excludes other SPARK instances sharing this store.
pub(crate) struct AppRecovery{base:PathBuf,lock:std::sync::Mutex<()>}
const QUOTA:u64=crate::limits::RECOVERY;
const MAX_OBJECTS:usize=4096;
// OS-released lock, separate from payload objects. Never remove the lock
// file: unlinking it would let another process acquire a different inode.
struct ProcessLock{_file:fs::File}
impl ProcessLock{
 fn acquire(dir:&crate::destination::HeldDirectory)->Result<Self,String>{
  dir.check()?;
  let path=dir.path().join("SPARK-Recovery.lock");
  let mut opts=fs::OpenOptions::new();opts.read(true).write(true).create(true);
  #[cfg(target_os="linux")]{use std::os::unix::fs::OpenOptionsExt;opts.custom_flags(libc::O_NOFOLLOW|libc::O_CLOEXEC|libc::O_NONBLOCK).mode(0o600);}
  #[cfg(windows)]{use std::os::windows::fs::OpenOptionsExt;opts.share_mode(0).custom_flags(0x00200000);}
  let file=opts.open(&path).map_err(|e|format!("Recovery store busy or unavailable: {e}"))?;
  if !plain(&file.metadata().map_err(|e|e.to_string())?){return Err("Invalid recovery lock object".into())}
  #[cfg(target_os="linux")]{
   use std::os::fd::AsRawFd;
   if unsafe{libc::flock(file.as_raw_fd(),libc::LOCK_EX|libc::LOCK_NB)}!=0{return Err("Another SPARK process is using the recovery store".into())}
  }
  #[cfg(not(any(target_os="linux",windows)))]return Err("Unsupported recovery lock platform".into());
  dir.check()?;Ok(Self{_file:file})
 }
}
// Admit metadata receipts under the same byte/object quota as installs.
const MAX_EDIT_BYTES:u64=12*1024*1024;
fn check_edit_quota(dir:&Path,size:u64,limit:u64)->Result<(),String>{
 let mut total=0u64;let mut count=0usize;
 for entry in fs::read_dir(dir).map_err(|e|e.to_string())?{
  let entry=entry.map_err(|e|e.to_string())?;
  let m=fs::symlink_metadata(entry.path()).map_err(|e|e.to_string())?;
  if !plain(&m){return Err("Unexpected recovery store object; preserved".into())}
  total=total.checked_add(m.len()).ok_or("Recovery storage size overflow")?;
  count+=1;if count>=MAX_OBJECTS{return Err("Recovery storage object limit reached".into())}
 }
 if size==0||size>MAX_EDIT_BYTES||total.checked_add(size).is_none_or(|n|n>limit){return Err("Local recovery receipt exceeds storage limit; existing data preserved".into())}
 Ok(())
}
fn valid_edit_name(name:&str)->bool{name.strip_prefix("SPARK-EDIT-").is_some_and(|s|s.len()==64&&s.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)))}
impl AppRecovery{
 pub(crate) fn new(base:PathBuf)->Self{Self{base,lock:std::sync::Mutex::new(())}}
 fn open(&self,destination:&crate::destination::HeldDirectory)->Result<crate::destination::HeldDirectory,String>{
  // The app derives base from its native application data directory.
  // Never create a recovery directory on the selected removable volume.
  let mut ancestor=self.base.as_path();
  while !ancestor.exists(){ancestor=ancestor.parent().ok_or("Missing local application directory ancestor")?;}
  let existing=crate::destination::HeldDirectory::open(ancestor)?;
  if existing.same_volume(destination){return Err("Local recovery storage is on the selected destination filesystem".into())}
  fs::create_dir_all(&self.base).map_err(|e|e.to_string())?;
  let base=crate::destination::HeldDirectory::open(&self.base)?;
  if base.same_volume(destination){return Err("Local recovery storage is on the selected destination filesystem".into())}
  let path=self.base.join("InstallRecovery");
  let held=match fs::symlink_metadata(&path){
   Ok(_)=>crate::destination::HeldDirectory::open(&path)?,
   Err(e) if e.kind()==std::io::ErrorKind::NotFound=>base.create_child("InstallRecovery")?,
   Err(e)=>return Err(e.to_string())
  };
  base.check()?;held.check()?;
  if !base.same_volume(&held)||held.same_volume(destination){return Err("Recovery directory crosses filesystem boundary".into())}
  Ok(held)
 }
 // Caller must already hold with_exclusive; avoids recursive mutex acquisition.
 pub(crate) fn completed_under_lock(&self,id:&str)->Result<bool,String>{is_complete(&self.base.join("InstallRecovery"),id)}
 // Caller already holds the recovery store lock. No recursive lock acquisition.
 pub(crate) fn completed_record_under_lock(&self,id:&str)->Result<Option<StoredTransaction>,String>{
  let dir=self.base.join("InstallRecovery");
  if !is_complete(&dir,id)?{return Ok(None)}
  Ok(Some(load_for_review(&dir,id)?))
 }
 // Caller holds with_exclusive. The local record is the authority for
 // an explicitly approved metadata edit; removable-media JSON is not.
 pub(crate) fn save_edit_under_lock(&self,name:&str,bytes:&[u8])->Result<(),String>{
  if !valid_edit_name(name){return Err("Invalid edit receipt".into())}
  let dir=self.base.join("InstallRecovery");check_edit_quota(&dir,bytes.len() as u64,QUOTA)?;let path=dir.join(format!("{name}.edit"));
  let mut file=tempfile::NamedTempFile::new_in(&dir).map_err(|e|e.to_string())?;
  file.write_all(bytes).and_then(|_|file.as_file().sync_all()).map_err(|e|e.to_string())?;
  file.persist_noclobber(&path).map_err(|e|e.to_string())?;sync(&dir)?;
  if self.load_edit_under_lock(name)?!=bytes{return Err("Edit receipt readback mismatch".into())}Ok(())
 }
 // An edit cleanup permit binds the exact local receipt, including volume
 // identity. It remains until the USB directory is gone.
 pub(crate) fn authorize_edit_cleanup(&self,name:&str,receipt:&[u8])->Result<(),String>{
  if self.load_edit_under_lock(name)?!=receipt{return Err("Edit receipt changed".into())}
  let dir=self.base.join("InstallRecovery");let held=crate::destination::HeldDirectory::open(&dir)?;
  let bytes=format!("SPARK edit cleanup v1\n{name}\n{}\n",digest(receipt)).into_bytes();
  let file=format!("{name}.cleanup");
  match crate::publication::observe(&dir.join(&file),&digest(&bytes),bytes.len() as u64){
   crate::transaction::Observed::Exact=>Ok(()),
   crate::transaction::Observed::Missing=>crate::publication::relative_create(&held,&file,&bytes,&digest(&bytes),&mut ||held.check()),
   _=>Err("Invalid edit cleanup permit; preserved".into())
  }
 }
 pub(crate) fn edit_cleanup_authorized(&self,name:&str,receipt:&[u8])->Result<bool,String>{
  if !valid_edit_name(name)||self.load_edit_under_lock(name)?!=receipt{return Err("Edit receipt changed".into())}
  let bytes=format!("SPARK edit cleanup v1\n{name}\n{}\n",digest(receipt)).into_bytes();
  match crate::publication::observe(&self.base.join("InstallRecovery").join(format!("{name}.cleanup")),&digest(&bytes),bytes.len() as u64){
   crate::transaction::Observed::Exact=>Ok(true),
   crate::transaction::Observed::Missing=>Ok(false),
   _=>Err("Invalid edit cleanup permit; preserved".into())
  }
 }
 pub(crate) fn finish_edit_cleanup(&self,name:&str,receipt:&[u8])->Result<(),String>{
  if !self.edit_cleanup_authorized(name,receipt)?{return Err("Missing edit cleanup permit".into())}
  let dir=self.base.join("InstallRecovery");let held=crate::destination::HeldDirectory::open(&dir)?;
  let bytes=format!("SPARK edit cleanup v1\n{name}\n{}\n",digest(receipt)).into_bytes();
  // Remove permit first only after USB stage is absent. Interruption leaves
  // a harmless receipt, never an unauthorized USB cleanup.
  crate::publication::relative_remove_verified(&held,&format!("{name}.cleanup"),&digest(&bytes),bytes.len() as u64,&mut ||held.check())?;
  self.remove_edit_under_lock(name,receipt)
 }
 pub(crate) fn has_edit_receipt(&self,name:&str)->Result<bool,String>{
  if !valid_edit_name(name){return Err("Invalid edit receipt name".into())}
  let path=self.base.join("InstallRecovery").join(format!("{name}.edit"));
  match fs::symlink_metadata(path){Ok(m) if plain(&m)=>Ok(true),Ok(_)=>Err("Invalid local receipt object".into()),Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(false),Err(e)=>Err(e.to_string())}
 }
 pub(crate) fn load_edit_under_lock(&self,name:&str)->Result<Vec<u8>,String>{
  if !valid_edit_name(name){return Err("Invalid edit receipt name".into())}
  let p=self.base.join("InstallRecovery").join(format!("{name}.edit"));
  let m=fs::symlink_metadata(&p).map_err(|e|e.to_string())?;
  if !plain(&m)||m.len()>MAX_EDIT_BYTES{return Err("Invalid local edit receipt".into())}
  let mut bytes=Vec::new();fs::File::open(p).map_err(|e|e.to_string())?.take(MAX_EDIT_BYTES+1).read_to_end(&mut bytes).map_err(|e|e.to_string())?;
  if bytes.len() as u64!=m.len(){return Err("Local receipt changed".into())}Ok(bytes)
 }
 // Remove only the exact receipt after a durable completed USB stage.
 // The caller must hold the exclusive lock and verify the stage marker.
 pub(crate) fn remove_edit_under_lock(&self,name:&str,expected:&[u8])->Result<(),String>{
  if self.load_edit_under_lock(name)?!=expected{return Err("Edit receipt changed; preserved".into())}
  let dir=self.base.join("InstallRecovery");let held=crate::destination::HeldDirectory::open(&dir)?;
  crate::publication::relative_remove_verified(&held,&format!("{name}.edit"),&digest(expected),expected.len() as u64,&mut ||held.check())?;
  sync(&dir)
 }
 // Metadata operations share the same exclusion as installation.
 pub(crate) fn with_exclusive<T>(&self,destination:&crate::destination::HeldDirectory,run:impl FnOnce()->Result<T,String>)->Result<T,String>{
  let _lock=self.lock.lock().map_err(|_|"Recovery store lock unavailable")?;
  let dir=self.open(destination)?;let _process=ProcessLock::acquire(&dir)?;
  destination.check()?;dir.check()?;let result=run()?;dir.check()?;destination.check()?;Ok(result)
 }
 // Hold the same local store lock through the entire execution callback.
 // The OS lock also excludes other SPARK processes sharing this store.
 pub(crate) fn with_stored<T>(&self,destination:&crate::destination::HeldDirectory,id:&str,run:impl FnOnce(&Path,&StoredTransaction)->Result<T,String>)->Result<T,String>{
  let _lock=self.lock.lock().map_err(|_|"Recovery store lock unavailable")?;
  destination.check()?;
  // Loading must not create a store on a missing path.
  let dir=crate::destination::HeldDirectory::open(&self.base.join("InstallRecovery"))?;
  if dir.same_volume(destination){return Err("Local recovery storage is on selected destination filesystem".into())}
  let _process=ProcessLock::acquire(&dir)?;
  let stored=load_for_review(dir.path(),id)?;
  dir.check()?;destination.check()?;
  let result=run(dir.path(),&stored)?;
  dir.check()?;Ok(result)
 }
 pub(crate) fn save(&self,destination:&crate::destination::HeldDirectory,intent:&IntentRecord,payload:&InventoryPayload,reader:&mut impl FnMut(usize)->Result<Vec<u8>,String>)->Result<StoredTransaction,String>{
  let _lock=self.lock.lock().map_err(|_|"Recovery store lock unavailable")?;
  destination.check()?;payload.validate(intent)?;
  let dir=self.open(destination)?;
  let _process=ProcessLock::acquire(&dir)?;
  reclaim_completed(dir.path())?;
  check_quota(dir.path(),intent,payload,QUOTA)?;
  let result=persist(dir.path(),intent,payload,reader)?;
  dir.check()?;destination.check()?;Ok(result)
 }
}
fn check_quota(dir:&Path,intent:&IntentRecord,payload:&InventoryPayload,limit:u64)->Result<(),String>{
 let mut total=0u64;let mut count=0usize;
 for entry in fs::read_dir(dir).map_err(|e|e.to_string())?{
  let entry=entry.map_err(|e|e.to_string())?;
  let m=fs::symlink_metadata(entry.path()).map_err(|e|e.to_string())?;
  if !plain(&m){return Err("Unexpected recovery store object; preserved".into())}
  total=total.checked_add(m.len()).ok_or("Recovery storage size overflow")?;
  count+=1;if count>MAX_OBJECTS{return Err("Recovery storage object limit reached; review required".into())}
 }
 // Conservative admission: include all incoming bytes even if some already
 // exist, plus inventory and intent overhead and one temporary package.
 let bytes=intent.entries.iter().try_fold(0u64,|a,e|a.checked_add(e.bytes)).ok_or("Recovery size overflow")?;
 let extra=bytes.checked_add(payload.next.len() as u64).and_then(|n|n.checked_add(payload.previous.as_ref().map_or(0,|b|b.len() as u64))).and_then(|n|n.checked_add(crate::limits::INTENT+crate::limits::PACKAGE)).ok_or("Recovery size overflow")?;
 if total.checked_add(extra).is_none_or(|n|n>limit)||count+intent.entries.len()+4>MAX_OBJECTS{return Err("Local recovery storage limit reached; existing transactions preserved".into())}
 Ok(())
}
fn completion_bytes(id:&str)->Vec<u8>{format!("SPARK completed transaction v1\n{id}\n").into_bytes()}
fn completion_path(dir:&Path,id:&str)->Result<PathBuf,String>{
 if id.len()!=64||!id.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)){return Err("Invalid transaction identifier".into())}
 Ok(dir.join(format!("{id}.complete")))
}
fn is_complete(dir:&Path,id:&str)->Result<bool,String>{
 let path=completion_path(dir,id)?;let expected=completion_bytes(id);
 match fs::symlink_metadata(&path){
  Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(false),
  Err(e)=>Err(e.to_string()),
  Ok(m)=>{
   if !plain(&m)||m.len()!=expected.len() as u64{return Err("Invalid completion record; preserved".into())}
   let mut bytes=Vec::new();fs::File::open(path).map_err(|e|e.to_string())?.take(expected.len() as u64+1).read_to_end(&mut bytes).map_err(|e|e.to_string())?;
   if bytes!=expected{return Err("Completion record mismatch; preserved".into())}
   Ok(true)
  }
 }
}
// Called only after the engine reports Complete and verifies the final USB
// state, under the store lock. Marker committed before any reclamation.
pub(crate) fn mark_complete(dir:&Path,id:&str)->Result<(),String>{
 transaction_journal::load_with_inventory(dir,id)?;
 let path=completion_path(dir,id)?;
 let mut tmp=tempfile::NamedTempFile::new_in(dir).map_err(|e|e.to_string())?;
 tmp.write_all(&completion_bytes(id)).and_then(|_|tmp.as_file().sync_all()).map_err(|e|e.to_string())?;
 match tmp.persist_noclobber(&path){
  Ok(f)=>f.sync_all().map_err(|e|e.to_string())?,
  Err(e) if e.error.kind()==std::io::ErrorKind::AlreadyExists=>{},
  Err(e)=>return Err(e.to_string())
 }
 if !is_complete(dir,id)?{return Err("Completion record readback failed".into())}
 sync(dir)
}
// Only reclaim exact package objects referenced by completed records and
// not referenced by ANY incomplete record. Orphans and foreign objects
// remain untouched. A corrupt journal aborts planning before deletion.
pub(crate) fn reclaim_completed(dir:&Path)->Result<u64,String>{
 use std::collections::{BTreeMap,HashSet};
 let held=crate::destination::HeldDirectory::open(dir)?;
 let mut finished=BTreeMap::<String,u64>::new();let mut pending=HashSet::new();
 let mut count=0usize;
 for entry in fs::read_dir(dir).map_err(|e|e.to_string())?{
  let entry=entry.map_err(|e|e.to_string())?;count+=1;
  if count>MAX_OBJECTS{return Err("Recovery object count exceeds limit".into())}
  let name=entry.file_name();let Some(id)=name.to_str().and_then(|n|n.strip_suffix(".json"))else{continue};
  let r=transaction_journal::load(dir,id)?;
  let done=is_complete(dir,id)?;
  for e in r.entries{
   if done{
    if finished.insert(e.sha256.clone(),e.bytes).is_some_and(|old|old!=e.bytes){return Err("Conflicting recovery object lengths".into())}
   }else{pending.insert(e.sha256);}
  }
 }
 let mut candidates=Vec::new();
 for (hash,size) in finished{
  if pending.contains(&hash){continue}
  let path=package_path(dir,&hash)?;
  match fs::symlink_metadata(&path){
   Err(e) if e.kind()==std::io::ErrorKind::NotFound=>continue,
   Err(e)=>return Err(e.to_string()),
   Ok(_)=>{}
  }
  read_exact(dir,&hash,size)?;
  candidates.push((hash,size,path));
 }
 let mut reclaimed=0u64;
 for (hash,size,path) in candidates{
  held.check()?;read_exact(dir,&hash,size)?;
  fs::remove_file(path).map_err(|e|e.to_string())?;
  reclaimed+=size;
 }
 sync(dir)?;Ok(reclaimed)
}
pub(crate) struct StoredTransaction{dir:PathBuf,pub id:String,pub intent:IntentRecord,pub payload:InventoryPayload}
impl StoredTransaction{
 pub(crate) fn completed(&self)->Result<bool,String>{is_complete(&self.dir,&self.id)}
 // A cleanup permit is separate from completion. It is persisted only
 // after compaction proved the stage contains no remaining payload.
 pub(crate) fn authorize_stage_cleanup(&self)->Result<(),String>{
  if !self.completed()?{return Err("Transaction not durably completed".into())}
  let bytes=format!("SPARK stage cleanup v1\n{}\n",self.id).into_bytes();
  let held=crate::destination::HeldDirectory::open(&self.dir)?;
  let name=format!("{}.cleanup",self.id);
  match crate::publication::observe(&held.path().join(&name),&digest(&bytes),bytes.len() as u64){
   crate::transaction::Observed::Exact=>Ok(()),
   crate::transaction::Observed::Missing=>crate::publication::relative_create(&held,&name,&bytes,&digest(&bytes),&mut ||held.check()),
   _=>Err("Invalid cleanup permit; preserved".into())
  }
 }
 pub(crate) fn stage_cleanup_authorized(&self)->Result<bool,String>{
  if !self.completed()?{return Ok(false)}
  let bytes=format!("SPARK stage cleanup v1\n{}\n",self.id).into_bytes();
  match crate::publication::observe(&self.dir.join(format!("{}.cleanup",self.id)),&digest(&bytes),bytes.len() as u64){
   crate::transaction::Observed::Exact=>Ok(true),
   crate::transaction::Observed::Missing=>Ok(false),
   _=>Err("Invalid cleanup permit; preserved".into())
  }
 }
 pub(crate) fn read_package(&self,index:usize)->Result<Vec<u8>,String>{
  let e=self.intent.entries.get(index).ok_or("Unknown stored package")?;
  read_exact(&self.dir,&e.sha256,e.bytes)
 }
}
fn load_for_review(dir:&Path,id:&str)->Result<StoredTransaction,String>{
 if !is_complete(dir,id)?{return load(dir,id)}
 let (intent,payload)=transaction_journal::load_with_inventory(dir,id)?;
 Ok(StoredTransaction{dir:dir.to_owned(),id:id.into(),intent,payload})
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
  let r=IntentRecord{retirements:vec![],schema_version:1,volume_id:"test".into(),root:"/test".into(),capacity:1024*1024,destination_snapshot:digest(b"snapshot"),entries:bytes.iter().enumerate().map(|(i,b)|FileIntent{filename:format!("p{i}.zip"),sha256:digest(b),bytes:b.len() as u64,package_id:format!("p{i}"),version:"1".into(),locked:i==1}).collect(),previous_inventory_sha256:p.previous.as_deref().map(digest),next_inventory_sha256:digest(&p.next)};
  (r,p,bytes)
 }
 #[test]fn completed_payload_reclamation_preserves_shared_pending_and_unknown(){
  let t=tempfile::tempdir().unwrap();let(r,p,b)=fixture();
  let done=persist(t.path(),&r,&p,&mut |i|Ok(b[i].clone())).unwrap();
  let mut pending=r.clone();pending.volume_id="other".into();pending.entries.truncate(1);
  let other=persist(t.path(),&pending,&p,&mut |i|Ok(b[i].clone())).unwrap();
  fs::write(t.path().join("foreign"),b"keep").unwrap();
  mark_complete(t.path(),&done.id).unwrap();
  assert_eq!(reclaim_completed(t.path()).unwrap(),3);
  assert!(other.read_package(0).is_ok());
  assert!(done.read_package(1).is_err());
  assert!(load_for_review(t.path(),&done.id).unwrap().completed().unwrap());
  assert_eq!(fs::read(t.path().join("foreign")).unwrap(),b"keep");
  assert_eq!(reclaim_completed(t.path()).unwrap(),0);
 }
 #[test]fn corrupt_journal_prevents_reclamation(){
  let t=tempfile::tempdir().unwrap();let(r,p,b)=fixture();
  let s=persist(t.path(),&r,&p,&mut |i|Ok(b[i].clone())).unwrap();
  mark_complete(t.path(),&s.id).unwrap();
  fs::write(t.path().join(format!("{}.json","b".repeat(64))),b"bad").unwrap();
  assert!(reclaim_completed(t.path()).is_err());assert!(s.read_package(0).is_ok());
 }
 #[test]fn process_lock_excludes_second_handle_and_releases(){
  let t=tempfile::tempdir().unwrap();let dir=crate::destination::HeldDirectory::open(t.path()).unwrap();
  let first=ProcessLock::acquire(&dir).unwrap();
  assert!(ProcessLock::acquire(&dir).is_err());
  drop(first);assert!(ProcessLock::acquire(&dir).is_ok());
  assert!(t.path().join("SPARK-Recovery.lock").is_file());
 }
 #[test]fn metadata_receipts_share_quota(){
  let t=tempfile::tempdir().unwrap();fs::write(t.path().join("foreign"),b"keep").unwrap();
  assert!(check_edit_quota(t.path(),5,8).is_err());
  assert!(check_edit_quota(t.path(),4,8).is_ok());
  assert!(check_edit_quota(t.path(),MAX_EDIT_BYTES+1,u64::MAX).is_err());
  assert_eq!(fs::read(t.path().join("foreign")).unwrap(),b"keep");
 }
 #[test]fn quota_admission_preserves_existing_objects(){
  let t=tempfile::tempdir().unwrap();let(r,p,_)=fixture();
  fs::write(t.path().join("foreign"),b"keep").unwrap();
  assert!(check_quota(t.path(),&r,&p,1).is_err());
  assert!(check_quota(t.path(),&r,&p,QUOTA).is_ok());
  assert_eq!(fs::read(t.path().join("foreign")).unwrap(),b"keep");
 }
 #[test]fn same_filesystem_store_rejected(){
  let t=tempfile::tempdir().unwrap();let dest=t.path().join("usb");fs::create_dir(&dest).unwrap();
  let base=t.path().join("app");fs::create_dir(&base).unwrap();
  let held=crate::destination::HeldDirectory::open(&dest).unwrap();
  let store=AppRecovery::new(base.clone());let(r,p,b)=fixture();
  assert!(store.save(&held,&r,&p,&mut |i|Ok(b[i].clone())).is_err());
  assert!(!base.join("InstallRecovery").exists());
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
