use crate::{destination::HeldDirectory,publication};
use std::{fs,path::{Path,PathBuf}};
pub(crate) const DIRECTORY:&str=".SPARK";
pub(crate) const INVENTORY:&str="Inventory.json";
pub(crate) const LEGACY_INVENTORY:&str="SPARK-Inventory.json";
pub(crate) const TRANSACTIONS:&str="Transactions";
pub(crate) const OWNER:&str="Layout";
pub(crate) const OWNER_BYTES:&[u8]=b"SPARK USB layout v1\n";
#[derive(Debug,PartialEq,Eq)]
pub(crate) enum Layout{Legacy,Managed,Conflict}
pub(crate) fn child(parent:&Path,name:&str)->Result<Option<PathBuf>,String>{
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
pub(crate) fn hash(bytes:&[u8])->String{use sha2::{Digest,Sha256};format!("{:x}",Sha256::digest(bytes))}
// Enumerate reserved entries once per directory, including duplicate
// case variants even when the other inventory is absent.
fn reserved(parent:&Path,names:&[&str],strict:bool)->Result<Vec<Option<PathBuf>>,String>{
 let mut result=vec![None;names.len()];
 for e in fs::read_dir(parent).map_err(|e|e.to_string())?{
  let e=e.map_err(|e|e.to_string())?;let n=e.file_name();let n=n.to_string_lossy();
  if let Some(index)=names.iter().position(|x|n.eq_ignore_ascii_case(x)){
   if result[index].is_some(){return Err("Ambiguous SPARK layout name".into())}
   result[index]=Some(e.path());
  }else if strict{return Err("Unrecognized managed storage entry; preserved".into())}
 }
 Ok(result)
}
pub(crate) fn inspect(root:&HeldDirectory)->Result<Layout,String>{
 root.check()?;
 let slots=reserved(root.path(),&[DIRECTORY,LEGACY_INVENTORY],false)?;
 let Some(path)=&slots[0] else{return Ok(Layout::Legacy)};
 let managed=HeldDirectory::open(path)?;
 if !root.same_volume(&managed){return Err("SPARK layout crosses volume boundary".into())}
 let entries=match reserved(managed.path(),&[OWNER,TRANSACTIONS,INVENTORY],true){Ok(e)=>e,Err(_)=>return Ok(Layout::Conflict)};
 let (Some(marker),Some(path))=(&entries[0],&entries[1])else{return Ok(Layout::Conflict)};
 if publication::observe(marker,&hash(OWNER_BYTES),OWNER_BYTES.len() as u64)!=crate::transaction::Observed::Exact{return Ok(Layout::Conflict)}
 let stages=HeldDirectory::open(path)?;
 if !root.same_volume(&stages){return Err("SPARK transactions cross volume boundary".into())}
 if slots[1].is_some()&&entries[2].is_some(){return Ok(Layout::Conflict)}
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
  let slots=reserved(root.path(),&[DIRECTORY,LEGACY_INVENTORY],false)?;
  let entries=reserved(self.directory.path(),&[OWNER,TRANSACTIONS,INVENTORY],true)?;
  if slots[0].as_deref()!=Some(self.directory.path())||entries[1].as_deref()!=Some(self.transactions.path())||entries[0].is_none()||slots[1].is_some()&&entries[2].is_some(){return Err("SPARK storage layout changed".into())}
  publication::relative_verify(&self.directory,OWNER,&hash(OWNER_BYTES),OWNER_BYTES.len() as u64)?;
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
pub(crate) fn inventory_location(root:&HeldDirectory)->Result<Option<PathBuf>,String>{
 match inspect(root)?{
  Layout::Conflict=>Err("Conflicting SPARK storage layout; preserve for review".into()),
  Layout::Legacy=>child(root.path(),LEGACY_INVENTORY),
  Layout::Managed=>{
   let layout=ManagedLayout::open(root)?;
   let old=child(root.path(),LEGACY_INVENTORY)?;
   let new=child(layout.inventory_dir().path(),INVENTORY)?;
   if old.is_some()&&new.is_some(){return Err("Conflicting inventories; preserve for review".into())}
   layout.check(root)?;Ok(new.or(old))
  }
 }
}

// Bind the inventory destination for a whole publication operation. A managed
// layout still containing its legacy inventory must be migrated first.
// The selected parent remains fixed even while inventory is temporarily absent.
pub(crate) struct InventoryRoute<'a>{root:&'a HeldDirectory,managed:Option<ManagedLayout>}
impl<'a> InventoryRoute<'a>{
 pub(crate) fn open(root:&'a HeldDirectory)->Result<Self,String>{
  let managed=match inspect(root)?{
   Layout::Legacy=>None,
   Layout::Managed=>Some(ManagedLayout::open(root)?),
   Layout::Conflict=>return Err("Conflicting SPARK storage layout".into())
  };
  let route=Self{root,managed};route.check()?;Ok(route)
 }
 pub(crate) fn dir(&self)->&HeldDirectory{self.managed.as_ref().map(|m|m.inventory_dir()).unwrap_or(self.root)}
 pub(crate) fn filename(&self)->&'static str{if self.managed.is_some(){INVENTORY}else{LEGACY_INVENTORY}}
 pub(crate) fn check(&self)->Result<(),String>{
  self.root.check()?;
  match &self.managed{
   Some(m)=>{m.check(self.root)?;if child(self.root.path(),LEGACY_INVENTORY)?.is_some(){return Err("Legacy inventory must be migrated before managed publication".into())}},
   None=>if inspect(self.root)?!=Layout::Legacy{return Err("Inventory route changed during publication".into())}
  }
  Ok(())
 }
 pub(crate) fn current(&self)->Result<Option<PathBuf>,String>{self.check()?;child(self.dir().path(),self.filename())}
 pub(crate) fn verify(&self,hash:&str,size:u64)->Result<(),String>{
  self.check()?;
  let path=self.current()?.ok_or("Missing inventory")?;
  let name=path.file_name().and_then(|n|n.to_str()).ok_or("Invalid inventory name")?;
  publication::relative_verify(self.dir(),name,hash,size)?;
  self.check()
 }
}

// Both layouts are discoverable; duplicate IDs never grant recovery authority.
pub(crate) fn valid_stage_name(name:&str)->bool{
 let Some(id)=name.strip_prefix("SPARK-TXN-").or_else(||name.strip_prefix("SPARK-EDIT-"))else{return false};
 id.len()==64&&id.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))
}
pub(crate) fn stages(root:&HeldDirectory)->Result<Vec<PathBuf>,String>{
 let managed=match inspect(root)?{Layout::Legacy=>None,Layout::Managed=>Some(ManagedLayout::open(root)?),Layout::Conflict=>return Err("Conflicting SPARK storage layout".into())};
 let mut names=std::collections::HashSet::new();let mut out=Vec::new();
 let mut collect=|parent:&HeldDirectory,strict:bool|->Result<(),String>{
  parent.check()?;
  for e in fs::read_dir(parent.path()).map_err(|e|e.to_string())?{
   let e=e.map_err(|e|e.to_string())?;let name=e.file_name();let n=name.to_string_lossy();
   let reserved=n.to_ascii_lowercase().starts_with("spark-txn-")||n.to_ascii_lowercase().starts_with("spark-edit-");
   if !reserved&&!strict{continue}
   if !valid_stage_name(&n)||!names.insert(n.to_ascii_lowercase()){return Err("Unknown or duplicate SPARK transaction directory; preserved".into())}
   let stage=HeldDirectory::open(&e.path())?;
   if !root.same_volume(&stage){return Err("Transaction crosses volume boundary".into())}
   out.push(e.path());if out.len()>8192{return Err("Too many transaction directories".into())}
  }
  parent.check()
 };
 collect(root,false)?;
 if let Some(layout)=&managed{collect(layout.transactions_dir(),true)?;layout.check(root)?;}
 root.check()?;out.sort();Ok(out)
}
pub(crate) fn stage_path(root:&HeldDirectory,name:&str)->Result<Option<PathBuf>,String>{
 if !valid_stage_name(name){return Err("Invalid SPARK transaction name".into())}
 let old=child(root.path(),name)?;
 let new=match inspect(root)?{Layout::Legacy=>None,Layout::Managed=>{let layout=ManagedLayout::open(root)?;child(layout.transactions_dir().path(),name)?},Layout::Conflict=>return Err("Conflicting SPARK storage layout".into())};
 if old.is_some()&&new.is_some(){return Err("Duplicate transaction directory; preserved".into())}
 let result=new.or(old);
 if let Some(p)=&result{if p.file_name().and_then(|n|n.to_str())!=Some(name){return Err("Unexpected transaction name casing".into())}let stage=HeldDirectory::open(p)?;if !root.same_volume(&stage){return Err("Transaction crosses volume boundary".into())}}
 root.check()?;Ok(result)
}
pub(crate) fn create_stage(root:&HeldDirectory,name:&str)->Result<HeldDirectory,String>{
 if stage_path(root,name)?.is_some(){return Err("Transaction directory already exists; preserved".into())}
 let stage=match inspect(root)?{
  Layout::Legacy=>root.create_child(name)?,
  Layout::Managed=>{let layout=ManagedLayout::open(root)?;let stage=layout.transactions_dir().create_child(name)?;layout.check(root)?;stage},
  Layout::Conflict=>return Err("Conflicting SPARK storage layout".into())
 };
 check_stage(root,&stage,name)?;Ok(stage)
}
pub(crate) fn check_stage(root:&HeldDirectory,stage:&HeldDirectory,name:&str)->Result<(),String>{
 root.check()?;stage.check()?;
 if !root.same_volume(stage)||stage_path(root,name)?.as_deref()!=Some(stage.path()){return Err("Transaction stage identity or location changed".into())}
 Ok(())
}
#[cfg(test)]
mod stage_tests{
 use super::*;
 #[test]fn both_layouts_discover_and_create_without_duplicate_adoption(){
  let t=tempfile::tempdir().unwrap();let root=HeldDirectory::open(t.path()).unwrap();
  let old=format!("SPARK-TXN-{}","a".repeat(64));let new=format!("SPARK-EDIT-{}","b".repeat(64));
  let legacy=create_stage(&root,&old).unwrap();
  let managed=initialize(&root).unwrap();let nested=create_stage(&root,&new).unwrap();
  assert_eq!(nested.path().parent(),Some(managed.transactions_dir().path()));
  assert_eq!(stages(&root).unwrap().len(),2);check_stage(&root,&legacy,&old).unwrap();
  assert!(create_stage(&root,&old).is_err());
  let _duplicate=managed.transactions_dir().create_child(&old).unwrap();
  assert!(stages(&root).is_err());assert!(stage_path(&root,&old).is_err());assert!(legacy.path().exists());assert!(nested.path().exists());
 }
}

// Only after the caller has verified durable completion and removed every
// exact owned file. Empty-directory removal cannot discard foreign content.
pub(crate) fn remove_empty_stage(root:&HeldDirectory,stage:HeldDirectory)->Result<(),String>{
 let name=stage.path().file_name().and_then(|n|n.to_str()).ok_or("Invalid stage name")?.to_owned();
 check_stage(root,&stage,&name)?;
 if stage.path().parent()==Some(root.path()){
  publication::relative_remove_empty_directory(root,stage,&mut ||root.check())
 }else{
  let layout=ManagedLayout::open(root)?;
  publication::relative_remove_empty_directory(layout.transactions_dir(),stage,&mut ||layout.check(root))
 }
}
#[cfg(test)]
mod cleanup_tests{
 use super::*;
 #[test]fn only_empty_stage_is_removed(){
  let t=tempfile::tempdir().unwrap();let root=HeldDirectory::open(t.path()).unwrap();
  let layout=initialize(&root).unwrap();let name=format!("SPARK-TXN-{}","c".repeat(64));
  let stage=create_stage(&root,&name).unwrap();
  fs::write(stage.path().join("foreign"),b"keep").unwrap();
  assert!(remove_empty_stage(&root,stage).is_err());
  let path=stage_path(&root,&name).unwrap().unwrap();
  assert_eq!(fs::read(path.join("foreign")).unwrap(),b"keep");
  fs::remove_file(path.join("foreign")).unwrap();
  remove_empty_stage(&root,HeldDirectory::open(&path).unwrap()).unwrap();
  assert!(stage_path(&root,&name).unwrap().is_none());layout.check(&root).unwrap();
 }
}

// Only call with a stage whose local receipt and marker have been verified.
// Unknown/unowned root entries remain untouched.
pub(crate) fn relocate_verified_stage(root:&HeldDirectory,stage:HeldDirectory)->Result<(),String>{
 let name=stage.path().file_name().and_then(|n|n.to_str()).ok_or("Invalid migration stage")?.to_owned();
 check_stage(root,&stage,&name)?;
 if stage.path().parent()!=Some(root.path()){return Ok(())}
 let layout=ManagedLayout::open(root)?;
 publication::relative_move_directory(root,stage,layout.transactions_dir(),&mut ||layout.check(root))?;
 let path=stage_path(root,&name)?.ok_or("Missing relocated transaction")?;
 if path.parent()!=Some(layout.transactions_dir().path()){return Err("Unexpected migrated stage location".into())}
 Ok(())
}
#[cfg(test)]
mod relocation_tests{
 use super::*;
 #[test]fn verified_stage_relocation_preserves_bytes_and_is_idempotent(){
  let t=tempfile::tempdir().unwrap();let root=HeldDirectory::open(t.path()).unwrap();
  let name=format!("SPARK-TXN-{}","d".repeat(64));let stage=create_stage(&root,&name).unwrap();
  fs::write(stage.path().join("receipt"),b"exact evidence").unwrap();
  let layout=initialize(&root).unwrap();
  relocate_verified_stage(&root,stage).unwrap();
  let path=stage_path(&root,&name).unwrap().unwrap();
  assert_eq!(path.parent(),Some(layout.transactions_dir().path()));
  assert_eq!(fs::read(path.join("receipt")).unwrap(),b"exact evidence");
  assert!(!root.path().join(&name).exists());
  relocate_verified_stage(&root,HeldDirectory::open(&path).unwrap()).unwrap();
 }
}

#[cfg(all(test,target_os="linux"))]
#[test]fn duplicate_managed_inventory_names_fail_even_without_legacy_inventory(){
 let t=tempfile::tempdir().unwrap();let root=HeldDirectory::open(t.path()).unwrap();let layout=initialize(&root).unwrap();
 fs::write(layout.inventory_dir().path().join(INVENTORY),b"one").unwrap();fs::write(layout.inventory_dir().path().join("inventory.json"),b"two").unwrap();
 assert_eq!(inspect(&root).unwrap(),Layout::Conflict);assert!(layout.check(&root).is_err());
}
