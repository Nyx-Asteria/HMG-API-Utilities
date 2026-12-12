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
 if child(root.path(),LEGACY_INVENTORY)?.is_some()&&child(managed.path(),INVENTORY)?.is_some(){return Ok(Layout::Conflict)}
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
