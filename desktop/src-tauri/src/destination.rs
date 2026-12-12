//! Held directory identity checks for removable-media preparation.
//! Read-only: these checks do not grant write authority. In particular a
//! check followed by a path-based write is not an atomic handle-relative write.
use std::{fs::{self,File,OpenOptions},path::{Path,PathBuf}};
#[derive(Debug,PartialEq,Eq)]
pub(crate) struct Identity{volume:u64,object:u64}
#[cfg(target_os="linux")]
fn open_dir(path:&Path)->Result<File,String>{
 use std::os::unix::fs::OpenOptionsExt;
 OpenOptions::new().read(true).custom_flags(libc::O_DIRECTORY|libc::O_NOFOLLOW|libc::O_CLOEXEC).open(path).map_err(|e|e.to_string())
}
#[cfg(target_os="linux")]
fn identity(file:&File)->Result<Identity,String>{
 use std::os::unix::fs::MetadataExt;
 let m=file.metadata().map_err(|e|e.to_string())?;
 if !m.is_dir(){return Err("Expected a directory handle".into())}
 Ok(Identity{volume:m.dev(),object:m.ino()})
}
#[cfg(windows)]
fn open_dir(path:&Path)->Result<File,String>{
 use std::os::windows::fs::OpenOptionsExt;
 // BACKUP_SEMANTICS permits directory handles; OPEN_REPARSE_POINT prevents
 // following the final component. Share read/write, not delete.
 OpenOptions::new().read(true).share_mode(3).custom_flags(0x02000000|0x00200000).open(path).map_err(|e|e.to_string())
}
#[cfg(windows)]
fn identity(file:&File)->Result<Identity,String>{
 use std::os::windows::io::AsRawHandle;
 #[repr(C)]
 struct Info{attributes:u32,creation:[u32;2],access:[u32;2],write:[u32;2],serial:u32,size_high:u32,size_low:u32,links:u32,index_high:u32,index_low:u32}
 #[link(name="kernel32")]
 extern "system"{fn GetFileInformationByHandle(handle:*mut std::ffi::c_void,info:*mut Info)->i32;}
 let mut info=std::mem::MaybeUninit::<Info>::uninit();
 if unsafe{GetFileInformationByHandle(file.as_raw_handle(),info.as_mut_ptr())}==0{return Err(std::io::Error::last_os_error().to_string())}
 let info=unsafe{info.assume_init()};
 if info.attributes&0x10==0||info.attributes&0x400!=0{return Err("Not a normal directory handle".into())}
 Ok(Identity{volume:info.serial as u64,object:((info.index_high as u64)<<32)|info.index_low as u64})
}
#[cfg(not(any(target_os="linux",windows)))]
fn open_dir(_: &Path)->Result<File,String>{Err("Unsupported destination identity platform".into())}
#[cfg(not(any(target_os="linux",windows)))]
fn identity(_: &File)->Result<Identity,String>{Err("Unsupported destination identity platform".into())}
#[cfg(windows)]
pub(crate) fn directory_identity_token(file:&File)->Result<Identity,String>{identity(file)}
#[derive(Debug)]
pub(crate) struct HeldDirectory{path:PathBuf,file:File,original:Identity}
impl HeldDirectory{
 pub(crate) fn open(path:&Path)->Result<Self,String>{
  crate::publication::directory(path)?;
  let file=open_dir(path)?;let original=identity(&file)?;
  let held=Self{path:path.to_owned(),file,original};held.check()?;Ok(held)
 }
 pub(crate) fn file(&self)->&File{&self.file}
 pub(crate) fn path(&self)->&Path{&self.path}
 pub(crate) fn check(&self)->Result<(),String>{
  if identity(&self.file)?!=self.original{return Err("Held directory identity changed".into())}
  crate::publication::directory(&self.path)?;
  let current=open_dir(&self.path)?;
  if identity(&current)?!=self.original{return Err("Destination directory replaced or remounted".into())}
  Ok(())
 }
 // Set the hidden attribute on the exact held directory, preserving all
 // other attributes. A dot prefix alone is not hidden on Windows.
 #[cfg(windows)]
 pub(crate) fn hide(&self)->Result<(),String>{
  use std::os::windows::io::AsRawHandle;
  #[repr(C)]
  struct BasicInfo{creation:i64,access:i64,write:i64,change:i64,attributes:u32}
  #[link(name="kernel32")]
  extern "system"{
   fn GetFileInformationByHandleEx(handle:*mut std::ffi::c_void,class:i32,info:*mut std::ffi::c_void,size:u32)->i32;
   fn SetFileInformationByHandle(handle:*mut std::ffi::c_void,class:i32,info:*const std::ffi::c_void,size:u32)->i32;
  }
  self.check()?;
  // The regular directory handle is read-only. Open a second handle with
  // FILE_WRITE_ATTRIBUTES and no delete sharing, then compare identity.
  use std::os::windows::fs::OpenOptionsExt;
  let file=OpenOptions::new().access_mode(0x180).share_mode(3).custom_flags(0x02000000|0x00200000).open(&self.path).map_err(|e|e.to_string())?;
  if identity(&file)?!=self.original{return Err("Hidden directory identity changed".into())}
  let mut info=std::mem::MaybeUninit::<BasicInfo>::zeroed();
  let size=std::mem::size_of::<BasicInfo>() as u32;
  if unsafe{GetFileInformationByHandleEx(file.as_raw_handle(),0,info.as_mut_ptr().cast(),size)}==0{return Err(std::io::Error::last_os_error().to_string())}
  let old=unsafe{info.assume_init()};
  // Zero timestamps request no timestamp changes.
  let next=BasicInfo{creation:0,access:0,write:0,change:0,attributes:(old.attributes&!0x80)|2};
  if unsafe{SetFileInformationByHandle(file.as_raw_handle(),0,(&next as *const BasicInfo).cast(),size)}==0{return Err(std::io::Error::last_os_error().to_string())}
  use std::os::windows::fs::MetadataExt;
  if file.metadata().map_err(|e|e.to_string())?.file_attributes()&2==0{return Err("Hidden attribute verification failed".into())}
  self.check()
 }
 #[cfg(not(windows))]
 pub(crate) fn hide(&self)->Result<(),String>{self.check()}
 #[cfg(windows)]
 pub(crate) fn identity_token(&self)->Result<Identity,String>{identity(&self.file)}
 pub(crate) fn matches_handle(&self,file:&File)->Result<bool,String>{Ok(identity(file)?==self.original)}
 pub(crate) fn same_volume(&self,other:&Self)->bool{self.original.volume==other.original.volume}
}

#[cfg(target_os="linux")]
fn create_child_native(parent:&HeldDirectory,name:&str)->Result<File,String>{
 use std::{ffi::CString,os::fd::{AsRawFd,FromRawFd}};
 let name=CString::new(name).map_err(|_|"NUL directory name")?;
 let fd=parent.file.as_raw_fd();
 if unsafe{libc::mkdirat(fd,name.as_ptr(),0o700)}!=0{return Err(std::io::Error::last_os_error().to_string())}
 let child=unsafe{libc::openat(fd,name.as_ptr(),libc::O_DIRECTORY|libc::O_NOFOLLOW|libc::O_CLOEXEC|libc::O_RDONLY)};
 if child<0{return Err(std::io::Error::last_os_error().to_string())}
 let file=unsafe{File::from_raw_fd(child)};
 parent.file.sync_all().map_err(|e|e.to_string())?;
 Ok(file)
}
#[cfg(windows)]
fn create_child_native(parent:&HeldDirectory,name:&str)->Result<File,String>{
 crate::publication::create_relative_directory(parent,name)
}
#[cfg(not(any(target_os="linux",windows)))]
fn create_child_native(_:&HeldDirectory,_:&str)->Result<File,String>{Err("Unsupported directory creation platform".into())}
impl HeldDirectory{
 pub(crate) fn create_child(&self,name:&str)->Result<Self,String>{
  // Only fixed application-owned ASCII names; no supplied paths.
  if name!=".SPARK"&&(name.is_empty()||name.len()>100||!name.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-'||b==b'_')){return Err("Unsafe transaction directory name".into())}
  self.check()?;
  if child(&self.path,name)?.is_some(){return Err("Transaction directory already exists; preserved".into())}
  let file=create_child_native(self,name)?;
  let original=identity(&file)?;
  let held=Self{path:self.path.join(name),file,original};
  if !self.same_volume(&held){return Err("New directory crosses filesystem boundary".into())}
  self.check()?;held.check()?;Ok(held)
 }
}

fn child(parent:&Path,name:&str)->Result<Option<PathBuf>,String>{
 let mut found=None;
 for entry in fs::read_dir(parent).map_err(|e|e.to_string())?{
  let entry=entry.map_err(|e|e.to_string())?;
  if entry.file_name().to_string_lossy().eq_ignore_ascii_case(name){
   if found.is_some(){return Err(format!("Ambiguous destination directory: {name}"))}
   crate::publication::directory(&entry.path())?;
   found=Some(entry.path());
  }
 }
 Ok(found)
}
// Retain every existing component. If a component was absent, reject a newly
// appearing one during preparation instead of silently adopting its contents.
#[derive(Debug)]
pub(crate) struct Destination{root:HeldDirectory,hmg:Option<HeldDirectory>,updates:Option<HeldDirectory>}
impl Destination{
 pub(crate) fn root(&self)->&HeldDirectory{&self.root}
 pub(crate) fn updates(&self)->Option<&HeldDirectory>{self.updates.as_ref()}
 // Only after a fresh snapshot is approved; never adopt a directory that
 // appeared since the original review.
 pub(crate) fn ensure_updates(&mut self)->Result<(),String>{
  self.check()?;
  if self.hmg.is_none(){self.hmg=Some(self.root.create_child("HMGAPI")?);}
  self.check()?;
  if self.updates.is_none(){self.updates=Some(self.hmg.as_ref().ok_or("Missing HMGAPI directory")?.create_child("updates")?);}
  self.check()
 }
 pub(crate) fn open(root:&Path)->Result<Self,String>{
  let root=HeldDirectory::open(root)?;
  let hmg=child(&root.path,"HMGAPI")?.map(|p|HeldDirectory::open(&p)).transpose()?;
  let updates=match &hmg{Some(h)=>child(&h.path,"updates")?.map(|p|HeldDirectory::open(&p)).transpose()?,None=>None};
  let d=Self{root,hmg,updates};d.check()?;Ok(d)
 }
 pub(crate) fn check(&self)->Result<(),String>{
  self.root.check()?;
  let hmg=child(&self.root.path,"HMGAPI")?;
  if hmg.as_deref()!=self.hmg.as_ref().map(|d|d.path.as_path()){return Err("HMGAPI directory layout changed".into())}
  if let Some(h)=&self.hmg{
   h.check()?;if !self.root.same_volume(h){return Err("HMGAPI crosses a filesystem boundary".into())}
   let updates=child(&h.path,"updates")?;
   if updates.as_deref()!=self.updates.as_ref().map(|d|d.path.as_path()){return Err("Updates directory layout changed".into())}
   if let Some(u)=&self.updates{u.check()?;if !self.root.same_volume(u){return Err("Updates crosses a filesystem boundary".into())}}
  }
  self.root.check()
 }
}
#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn unchanged_layout_and_missing_component(){
  let t=tempfile::tempdir().unwrap();
  let d=Destination::open(t.path()).unwrap();d.check().unwrap();
  fs::create_dir(t.path().join("HMGAPI")).unwrap();assert!(d.check().is_err());
  let d=Destination::open(t.path()).unwrap();d.check().unwrap();
  fs::create_dir(t.path().join("HMGAPI/updates")).unwrap();assert!(d.check().is_err());
  Destination::open(t.path()).unwrap().check().unwrap();
 }
 #[test]fn rejects_file_in_layout(){
  let t=tempfile::tempdir().unwrap();fs::write(t.path().join("HMGAPI"),b"foreign").unwrap();
  assert!(Destination::open(t.path()).is_err());
 }
 #[cfg(target_os="linux")]
 #[test]fn detects_replaced_directory_even_at_same_path(){
  let t=tempfile::tempdir().unwrap();let p=t.path().join("HMGAPI");fs::create_dir_all(p.join("updates")).unwrap();
  let d=Destination::open(t.path()).unwrap();
  fs::rename(p.join("updates"),p.join("previous")).unwrap();fs::create_dir(p.join("updates")).unwrap();
  assert!(d.check().is_err());
 }
 #[cfg(target_os="linux")]
 #[test]fn rejects_symlink_and_ambiguous_case(){
  use std::os::unix::fs::symlink;
  let t=tempfile::tempdir().unwrap();let other=tempfile::tempdir().unwrap();
  symlink(other.path(),t.path().join("HMGAPI")).unwrap();assert!(Destination::open(t.path()).is_err());
  fs::remove_file(t.path().join("HMGAPI")).unwrap();
  fs::create_dir(t.path().join("HMGAPI")).unwrap();fs::create_dir(t.path().join("hmgapi")).unwrap();
  assert!(Destination::open(t.path()).is_err());
 }
 #[cfg(windows)]
 #[test]fn held_directory_prevents_rename_or_detects_replacement(){
  let t=tempfile::tempdir().unwrap();let p=t.path().join("HMGAPI");fs::create_dir_all(p.join("updates")).unwrap();
  let d=Destination::open(t.path()).unwrap();
  if fs::rename(p.join("updates"),p.join("previous")).is_ok(){
   fs::create_dir(p.join("updates")).unwrap();assert!(d.check().is_err());
  }else{d.check().unwrap();}
 }
}

#[cfg(test)]
mod creation_tests{
 use super::*;
 #[test]fn empty_destination_creates_only_expected_layout(){
  let t=tempfile::tempdir().unwrap();let mut d=Destination::open(t.path()).unwrap();
  assert!(d.updates().is_none());d.ensure_updates().unwrap();d.check().unwrap();
  assert!(t.path().join("HMGAPI/updates").is_dir());d.ensure_updates().unwrap();
 }
 #[test]fn changed_layout_not_adopted(){
  let t=tempfile::tempdir().unwrap();let mut d=Destination::open(t.path()).unwrap();
  fs::create_dir(t.path().join("HMGAPI")).unwrap();assert!(d.ensure_updates().is_err());
  assert!(!t.path().join("HMGAPI/updates").exists());
 }
}
