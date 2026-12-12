//! Phase 3 layout discovery and ownership boundaries. Read-only until an
//! explicit migration is integrated; never treat a directory name as ownership.
use crate::{destination::HeldDirectory,publication,usb_inventory};
use std::{fs,path::{Path,PathBuf}};
pub(crate) const DIRECTORY:&str=".SPARK";
pub(crate) const INVENTORY:&str="Inventory.json";
pub(crate) const TRANSACTIONS:&str="Transactions";
pub(crate) const OWNER:&str="Layout";
pub(crate) const OWNER_BYTES:&[u8]=b"SPARK USB layout v1\n";
#[derive(Debug,PartialEq,Eq)]
pub(crate) enum Layout{Legacy,Managed,Conflict}
fn child(parent:&Path,name:&str)->Result<Option<PathBuf>,String>{
 let mut found=None;
 for entry in fs::read_dir(parent).map_err(|e|e.to_string())?{
  let e=entry.map_err(|e|e.to_string())?;
  if e.file_name().to_string_lossy().eq_ignore_ascii_case(name){
   if found.is_some(){return Err("Ambiguous SPARK layout name".into())}
   found=Some(e.path());
  }
 }
 Ok(found)
}
fn hash(bytes:&[u8])->String{use sha2::{Digest,Sha256};format!("{:x}",Sha256::digest(bytes))}
pub(crate) fn inspect(root:&HeldDirectory)->Result<Layout,String>{
 root.check()?;
 let Some(path)=child(root.path(),DIRECTORY)? else{return Ok(Layout::Legacy)};
 let managed=HeldDirectory::open(&path)?;
 if !root.same_volume(&managed){return Err("SPARK layout crosses volume boundary".into())}
 let Some(marker)=child(managed.path(),OWNER)? else{return Ok(Layout::Conflict)};
 if publication::observe(&marker,&hash(OWNER_BYTES),OWNER_BYTES.len() as u64)!=crate::transaction::Observed::Exact{return Ok(Layout::Conflict)}
 let Some(path)=child(managed.path(),TRANSACTIONS)? else{return Ok(Layout::Conflict)};
 let stages=HeldDirectory::open(&path)?;
 if !root.same_volume(&stages){return Err("SPARK transactions cross volume boundary".into())}
 for entry in fs::read_dir(managed.path()).map_err(|e|e.to_string())?{
  let e=entry.map_err(|e|e.to_string())?;let n=e.file_name();let n=n.to_string_lossy();
  if ![OWNER,TRANSACTIONS,INVENTORY].iter().any(|x|n.eq_ignore_ascii_case(x)){return Ok(Layout::Conflict)}
 }
 if child(root.path(),usb_inventory::FILENAME)?.is_some()&&child(managed.path(),INVENTORY)?.is_some(){return Ok(Layout::Conflict)}
 root.check()?;managed.check()?;stages.check()?;
 Ok(Layout::Managed)
}
// Hold every managed component for the lifetime of a storage operation.
// No automatic adoption of a partial layout or conflicting inventory.
pub(crate) struct ManagedLayout{directory:HeldDirectory,transactions:HeldDirectory}
impl ManagedLayout{
 pub(crate) fn open(root:&HeldDirectory)->Result<Self,String>{
  if inspect(root)?!=Layout::Managed{return Err("SPARK storage layout requires review".into())}
  let directory=HeldDirectory::open(&child(root.path(),DIRECTORY)?.ok_or("Missing SPARK directory")?)?;
  let transactions=HeldDirectory::open(&child(directory.path(),TRANSACTIONS)?.ok_or("Missing transactions directory")?)?;
  let layout=Self{directory,transactions};layout.check(root)?;Ok(layout)
 }
 pub(crate) fn check(&self,root:&HeldDirectory)->Result<(),String>{
  root.check()?;self.directory.check()?;self.transactions.check()?;
  if !root.same_volume(&self.directory)||!root.same_volume(&self.transactions)||self.directory.path().parent()!=Some(root.path())||self.transactions.path().parent()!=Some(self.directory.path()){return Err("SPARK storage identity changed".into())}
  publication::relative_verify(&self.directory,OWNER,&hash(OWNER_BYTES),OWNER_BYTES.len() as u64)?;
  if inspect(root)?!=Layout::Managed{return Err("SPARK storage layout changed".into())}
  Ok(())
 }
 pub(crate) fn inventory_dir(&self)->&HeldDirectory{&self.directory}
 pub(crate) fn transactions_dir(&self)->&HeldDirectory{&self.transactions}
}
// Only callable under explicit mutation authority and root exclusion.
// A failed creation leaves evidence; never adopt or recursively remove it.
pub(crate) fn initialize(root:&HeldDirectory)->Result<ManagedLayout,String>{
 match inspect(root)?{
  Layout::Managed=>{let layout=ManagedLayout::open(root)?;layout.directory.hide()?;return Ok(layout)},
  Layout::Conflict=>return Err("Existing SPARK directory requires review".into()),
  Layout::Legacy=>{}
 }
 let directory=root.create_child(DIRECTORY)?;
 directory.hide()?;
 let transactions=directory.create_child(TRANSACTIONS)?;
 publication::relative_create(&directory,OWNER,OWNER_BYTES,&hash(OWNER_BYTES),&mut ||{root.check()?;directory.check()?;transactions.check()})?;
 let layout=ManagedLayout{directory,transactions};layout.check(root)?;Ok(layout)
}
// Inventory location is resolved from a single checked layout. A legacy
// inventory can remain temporarily during migration; never merge two files.
// Resolve the existing file through held parent handles, not through a
// path that could traverse a substituted managed directory.
pub(crate) fn read_inventory(root:&HeldDirectory)->Result<Option<Vec<u8>>,String>{
 let location=inventory_location(root)?;
 let Some(path)=location else{return Ok(None)};
 let name=path.file_name().and_then(|n|n.to_str()).ok_or("Invalid inventory filename")?;
 let bytes=if path.parent()==Some(root.path()){
  publication::relative_read_bounded(root,name,1024*1024)?.0
 }else{
  let layout=ManagedLayout::open(root)?;
  if path.parent()!=Some(layout.inventory_dir().path()){return Err("Inventory parent changed".into())}
  let (bytes,_file)=publication::relative_read_bounded(layout.inventory_dir(),name,1024*1024)?;
  layout.check(root)?;bytes
 };
 if inventory_location(root)?.as_ref()!=Some(&path){return Err("Inventory location changed during read".into())}
 usb_inventory::parse(&bytes)?;Ok(Some(bytes))
}
// Until every publication and recovery path is migrated, refuse legacy writers
// on any managed or partial layout. Never create a second root inventory.
pub(crate) fn require_legacy_writer(root:&HeldDirectory)->Result<(),String>{
 if inspect(root)?!=Layout::Legacy{return Err("Managed SPARK storage requires compatible transaction routing; files preserved".into())}
 Ok(())
}
pub(crate) fn inventory_location(root:&HeldDirectory)->Result<Option<PathBuf>,String>{
 match inspect(root)?{
  Layout::Conflict=>Err("Conflicting SPARK storage layout; preserve for review".into()),
  Layout::Legacy=>child(root.path(),usb_inventory::FILENAME),
  Layout::Managed=>{
   let layout=ManagedLayout::open(root)?;
   let old=child(root.path(),usb_inventory::FILENAME)?;
   let new=child(layout.inventory_dir().path(),INVENTORY)?;
   if old.is_some()&&new.is_some(){return Err("Conflicting inventories; preserve for review".into())}
   layout.check(root)?;Ok(new.or(old))
  }
 }
}
// Move exact, schema-validated bytes using the existing no-replace publication
// primitive. This is a rename, not copy/delete; a retry sees old OR new.
// Caller must hold exclusive mutation authority and establish that no pending
// transaction depends on the legacy layout. Not yet wired to live operations.
pub(crate) fn migrate_inventory(root:&HeldDirectory,layout:&ManagedLayout)->Result<(),String>{
 layout.check(root)?;
 let old=child(root.path(),usb_inventory::FILENAME)?;
 let new=child(layout.inventory_dir().path(),INVENTORY)?;
 match (old,new){
  (None,None)=>Ok(()),
  (None,Some(path))=>{
   let name=path.file_name().and_then(|n|n.to_str()).ok_or("Invalid inventory filename")?;
   let (bytes,_file)=publication::relative_read_bounded(layout.inventory_dir(),name,1024*1024)?;
   usb_inventory::parse(&bytes)?;layout.check(root)
  },
  (Some(path),None)=>{
   let name=path.file_name().and_then(|n|n.to_str()).ok_or("Invalid inventory filename")?;
   let (bytes,file)=publication::relative_read_bounded(root,name,1024*1024)?;
   usb_inventory::parse(&bytes)?;
   let digest=hash(&bytes);drop(file);
   let mut guard=||layout.check(root);
   publication::relative_publish(root,name,layout.inventory_dir(),INVENTORY,&digest,bytes.len() as u64,&mut guard)?;
   layout.check(root)?;
   if child(root.path(),usb_inventory::FILENAME)?.is_some(){return Err("Legacy inventory remains after migration".into())}
   publication::relative_verify(layout.inventory_dir(),INVENTORY,&digest,bytes.len() as u64)
  },
  _=>Err("Conflicting inventories; preserve for review".into()),
 }
}
// Strict names only; unknown entries cannot be moved or deleted by migration.
pub(crate) fn legacy_stage_name(name:&str)->bool{
 let Some(id)=name.strip_prefix("SPARK-TXN-").or_else(||name.strip_prefix("SPARK-EDIT-"))else{return false};
 id.len()==64&&id.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))
}
#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn layout_discovery_is_read_only_and_conflicts_preserved(){
  let t=tempfile::tempdir().unwrap();let root=HeldDirectory::open(t.path()).unwrap();
  assert_eq!(inspect(&root).unwrap(),Layout::Legacy);assert!(!t.path().join(DIRECTORY).exists());
  let managed=root.create_child(DIRECTORY).unwrap();
  assert_eq!(inspect(&root).unwrap(),Layout::Conflict);
  fs::write(managed.path().join(OWNER),OWNER_BYTES).unwrap();
  let _stages=managed.create_child(TRANSACTIONS).unwrap();
  assert_eq!(inspect(&root).unwrap(),Layout::Managed);
  fs::write(managed.path().join(INVENTORY),b"new").unwrap();
  fs::write(root.path().join(usb_inventory::FILENAME),b"old").unwrap();
  assert_eq!(inspect(&root).unwrap(),Layout::Conflict);
  assert_eq!(fs::read(root.path().join(usb_inventory::FILENAME)).unwrap(),b"old");
  assert_eq!(fs::read(managed.path().join(INVENTORY)).unwrap(),b"new");
 }
 #[test]fn managed_initialization_is_idempotent_and_preserves_legacy(){
  let t=tempfile::tempdir().unwrap();let root=HeldDirectory::open(t.path()).unwrap();
  fs::write(root.path().join(usb_inventory::FILENAME),b"legacy").unwrap();
  let layout=initialize(&root).unwrap();layout.check(&root).unwrap();
  assert_eq!(layout.inventory_dir().path(),root.path().join(DIRECTORY));
  assert_eq!(layout.transactions_dir().path(),root.path().join(DIRECTORY).join(TRANSACTIONS));
  #[cfg(windows)]{use std::os::windows::fs::MetadataExt;assert_ne!(fs::metadata(layout.inventory_dir().path()).unwrap().file_attributes()&2,0);}
  drop(layout);initialize(&root).unwrap();
  assert_eq!(fs::read(root.path().join(usb_inventory::FILENAME)).unwrap(),b"legacy");
 }
 #[test]fn initialization_refuses_unowned_directory(){
  let t=tempfile::tempdir().unwrap();let root=HeldDirectory::open(t.path()).unwrap();
  let foreign=root.create_child(DIRECTORY).unwrap();fs::write(foreign.path().join("keep"),b"foreign").unwrap();
  assert!(initialize(&root).is_err());assert_eq!(fs::read(foreign.path().join("keep")).unwrap(),b"foreign");
 }
 #[test]fn migrate_exact_inventory_and_retry(){
  let t=tempfile::tempdir().unwrap();let root=HeldDirectory::open(t.path()).unwrap();
  let old=root.path().join(usb_inventory::FILENAME);
  let bytes=br#"{"schemaVersion":1,"builds":[{"filename":"example.zip","id":"example","version":"1","sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","locked":true}]}"#;
  fs::write(&old,bytes).unwrap();
  assert_eq!(inventory_location(&root).unwrap(),Some(old.clone()));
  let layout=initialize(&root).unwrap();
  migrate_inventory(&root,&layout).unwrap();
  let new=layout.inventory_dir().path().join(INVENTORY);
  assert!(!old.exists());assert_eq!(fs::read(&new).unwrap(),bytes);
  assert_eq!(inventory_location(&root).unwrap(),Some(new.clone()));
  migrate_inventory(&root,&layout).unwrap();
  fs::write(&old,bytes).unwrap();
  assert!(migrate_inventory(&root,&layout).is_err());assert!(inventory_location(&root).is_err());
  assert_eq!(fs::read(&new).unwrap(),bytes);assert_eq!(fs::read(&old).unwrap(),bytes);
 }
 #[test]fn managed_reads_and_legacy_writer_gate(){
  let t=tempfile::tempdir().unwrap();let root=HeldDirectory::open(t.path()).unwrap();
  let bytes=br#"{"schemaVersion":1,"builds":[]}"#;
  assert!(require_legacy_writer(&root).is_ok());
  fs::write(root.path().join(usb_inventory::FILENAME),bytes).unwrap();
  assert_eq!(usb_inventory::read_exact(root.path()).unwrap().as_deref(),Some(bytes.as_slice()));
  let layout=initialize(&root).unwrap();
  assert!(require_legacy_writer(&root).is_err());
  migrate_inventory(&root,&layout).unwrap();
  assert_eq!(usb_inventory::read_exact(root.path()).unwrap().as_deref(),Some(bytes.as_slice()));
  fs::write(root.path().join(usb_inventory::FILENAME),bytes).unwrap();
  assert!(usb_inventory::read_exact(root.path()).is_err());
  assert_eq!(usb_inventory::read(root.path()).status,"invalid");
 }
 #[test]fn malformed_inventory_is_not_migrated(){
  let t=tempfile::tempdir().unwrap();let root=HeldDirectory::open(t.path()).unwrap();
  let old=root.path().join(usb_inventory::FILENAME);fs::write(&old,b"invalid").unwrap();
  let layout=initialize(&root).unwrap();assert!(migrate_inventory(&root,&layout).is_err());
  assert_eq!(fs::read(&old).unwrap(),b"invalid");assert!(!layout.inventory_dir().path().join(INVENTORY).exists());
 }
 #[test]fn strict_legacy_names(){
  assert!(legacy_stage_name(&format!("SPARK-TXN-{}","a".repeat(64))));
  assert!(legacy_stage_name(&format!("SPARK-EDIT-{}","0".repeat(64))));
  for name in ["SPARK-TXN-123","SPARK-EDIT-../bad",".SPARK","spark-txn-123"]{assert!(!legacy_stage_name(name))}
 }
 #[test]fn unrecognized_managed_content_is_preserved(){
  let t=tempfile::tempdir().unwrap();let root=HeldDirectory::open(t.path()).unwrap();let managed=root.create_child(DIRECTORY).unwrap();
  fs::write(managed.path().join(OWNER),OWNER_BYTES).unwrap();let _stages=managed.create_child(TRANSACTIONS).unwrap();
  fs::write(managed.path().join("foreign"),b"keep").unwrap();
  assert_eq!(inspect(&root).unwrap(),Layout::Conflict);assert_eq!(fs::read(managed.path().join("foreign")).unwrap(),b"keep");
 }
}
