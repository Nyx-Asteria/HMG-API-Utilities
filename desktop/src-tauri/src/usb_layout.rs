//! Phase 3 layout discovery and ownership boundaries. Read-only until an
//! explicit migration is integrated; never treat a directory name as ownership.
use crate::{destination::HeldDirectory,publication,usb_inventory};
use std::{fs,path::PathBuf};
pub(crate) use crate::inventory_route::*;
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
// Normal mutation preparation accepts either consistent layout. Recovery
// binds its existing route and never initiates migration.
pub(crate) fn require_readable_layout(root:&HeldDirectory)->Result<(),String>{
 if inspect(root)?==Layout::Conflict{return Err("Conflicting SPARK storage layout; preserve for review".into())}
 Ok(())
}
// Called only after caller has validated the exact previous inventory bytes.
// Return whether layout activation was needed (historical relocation may follow).
pub(crate) fn ensure_managed(root:&HeldDirectory)->Result<bool,String>{
 if inspect(root)?==Layout::Managed&&child(root.path(),LEGACY_INVENTORY)?.is_none(){
  InventoryRoute::open(root)?.check()?;return Ok(false)
 }
 activate_managed(root)?;Ok(true)
}
pub(crate) fn activate_managed(root:&HeldDirectory)->Result<(),String>{
 // Validate metadata before creating anything. Caller has already excluded
 // interrupted edits and installs under the recovery store lock.
 let before=read_inventory(root)?;
 let layout=match inspect(root)?{Layout::Managed=>ManagedLayout::open(root)?,Layout::Legacy=>initialize(root)?,Layout::Conflict=>return Err("Conflicting SPARK storage layout".into())};
 migrate_inventory(root,&layout)?;
 if read_inventory(root)?!=before{return Err("Inventory changed during storage migration".into())}
 InventoryRoute::open(root)?.check()
}
// Retained for regression coverage of the transitional legacy writer gate.
pub(crate) fn require_legacy_writer(root:&HeldDirectory)->Result<(),String>{
 if inspect(root)?!=Layout::Legacy{return Err("Managed SPARK storage requires compatible transaction routing; files preserved".into())}
 Ok(())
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
 #[test]fn activate_managed_preserves_bytes_and_retries(){
  let t=tempfile::tempdir().unwrap();let root=HeldDirectory::open(t.path()).unwrap();
  let bytes=br#"{"schemaVersion":1,"builds":[]}"#;
  fs::write(root.path().join(usb_inventory::FILENAME),bytes).unwrap();
  activate_managed(&root).unwrap();activate_managed(&root).unwrap();
  assert_eq!(read_inventory(&root).unwrap().as_deref(),Some(bytes.as_slice()));
  assert!(!root.path().join(usb_inventory::FILENAME).exists());
  let layout=ManagedLayout::open(&root).unwrap();
  assert!(layout.inventory_dir().path().join(INVENTORY).exists());
  let name=format!("SPARK-EDIT-{}","a".repeat(64));let stage=create_stage(&root,&name).unwrap();
  assert_eq!(stage.path().parent(),Some(layout.transactions_dir().path()));
 }
 #[test]fn repeated_managed_mutations_do_not_repeat_migration(){
  let t=tempfile::tempdir().unwrap();let root=HeldDirectory::open(t.path()).unwrap();
  let bytes=br#"{"schemaVersion":1,"builds":[]}"#;
  fs::write(root.path().join(usb_inventory::FILENAME),bytes).unwrap();
  assert!(ensure_managed(&root).unwrap());
  for _ in 0..20{assert!(!ensure_managed(&root).unwrap());assert_eq!(read_inventory(&root).unwrap().as_deref(),Some(bytes.as_slice()));}
  fs::write(root.path().join(usb_inventory::FILENAME),bytes).unwrap();
  assert!(ensure_managed(&root).is_err());
 }
 #[test]fn interrupted_inventory_migration_resumes_without_losing_lock_state(){
  let t=tempfile::tempdir().unwrap();let root=HeldDirectory::open(t.path()).unwrap();
  let bytes=br#"{"schemaVersion":1,"builds":[{"filename":"example.zip","id":"example","version":"1","sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","locked":true}]}"#;
  let old=root.path().join(usb_inventory::FILENAME);
  fs::write(&old,bytes).unwrap();
  // Simulate interruption after layout initialization, before inventory rename.
  drop(initialize(&root).unwrap());
  assert_eq!(read_inventory(&root).unwrap().as_deref(),Some(bytes.as_slice()));
  assert!(InventoryRoute::open(&root).is_err());
  assert!(ensure_managed(&root).unwrap());
  assert!(!old.exists());
  assert_eq!(read_inventory(&root).unwrap().as_deref(),Some(bytes.as_slice()));
  assert!(!ensure_managed(&root).unwrap());
 }
 #[test]fn partial_unowned_layout_preserves_legacy_inventory_and_foreign_data(){
  let t=tempfile::tempdir().unwrap();let root=HeldDirectory::open(t.path()).unwrap();
  let bytes=br#"{"schemaVersion":1,"builds":[]}"#;
  let old=root.path().join(usb_inventory::FILENAME);fs::write(&old,bytes).unwrap();
  let partial=root.create_child(DIRECTORY).unwrap();
  let _transactions=partial.create_child(TRANSACTIONS).unwrap();
  fs::write(partial.path().join("foreign"),b"keep").unwrap();
  assert!(ensure_managed(&root).is_err());
  assert_eq!(fs::read(&old).unwrap(),bytes);
  assert_eq!(fs::read(partial.path().join("foreign")).unwrap(),b"keep");
  assert!(!partial.path().join(OWNER).exists());
 }
 #[test]fn migration_keeps_legacy_recovery_evidence_discoverable(){
  let t=tempfile::tempdir().unwrap();let root=HeldDirectory::open(t.path()).unwrap();
  let name=format!("SPARK-EDIT-{}","e".repeat(64));
  let stage=create_stage(&root,&name).unwrap();
  fs::write(stage.path().join("complete"),b"SPARK metadata edit complete\n").unwrap();
  fs::write(stage.path().join("foreign"),b"keep").unwrap();
  let path=stage.path().to_owned();drop(stage);
  // Storage primitive alone does not authorize relocation or removal.
  // The production caller excludes unresolved transactions before activation.
  assert!(ensure_managed(&root).unwrap());
  assert_eq!(stage_path(&root,&name).unwrap(),Some(path.clone()));
  assert_eq!(fs::read(path.join("foreign")).unwrap(),b"keep");
  assert_eq!(stages(&root).unwrap(),vec![path]);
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
