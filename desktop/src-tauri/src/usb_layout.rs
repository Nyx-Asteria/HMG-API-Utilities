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
