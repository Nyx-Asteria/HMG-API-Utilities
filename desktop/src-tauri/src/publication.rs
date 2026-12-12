//! Isolated, add-only publication primitive. Not connected to live USB or IPC.
//! Path-based checks are not a substitute for an OS-bound volume handle.
//! Caller must own the transaction directories exclusively. Never fall back
//! to a replace-capable rename or a copy directly to an installable filename.
use crate::transaction::{Entry,Journal,Observed};
use crate::transaction_journal::{IntentRecord,InventoryPayload};
use sha2::{Digest,Sha256};
use std::{fs,io::{self,Read,Write},path::Path};

const MAX:u64=crate::limits::PACKAGE;
fn digest(b:&[u8])->String{format!("{:x}",Sha256::digest(b))}
fn plain(m:&fs::Metadata)->bool{
 if m.file_type().is_symlink(){return false}
 #[cfg(windows)]{
  use std::os::windows::fs::MetadataExt;
  if m.file_attributes()&0x400!=0{return false}
 }
 true
}
pub(crate) fn directory(p:&Path)->Result<(),String>{
 let m=fs::symlink_metadata(p).map_err(|e|e.to_string())?;
 if !m.is_dir()||!plain(&m){return Err("Not a normal transaction directory".into())}
 Ok(())
}
fn vacant(dir:&Path,name:&str)->Result<(),String>{
 directory(dir)?;
 for entry in fs::read_dir(dir).map_err(|e|e.to_string())?{
  if entry.map_err(|e|e.to_string())?.file_name().to_string_lossy().eq_ignore_ascii_case(name){
   return Err("Destination filename already exists; preserved".into())
  }
 }
 Ok(())
}
pub(crate) fn observe(path:&Path,hash:&str,size:u64)->Observed{
 let m=match fs::symlink_metadata(path){
  Ok(m)=>m,Err(e) if e.kind()==io::ErrorKind::NotFound=>return Observed::Missing,Err(_)=>return Observed::Unreadable
 };
 if !m.is_file()||!plain(&m)||m.len()!=size{return Observed::Different}
 let file=match fs::File::open(path){Ok(f)=>f,Err(_)=>return Observed::Unreadable};
 let mut reader=file.take(size.saturating_add(1));let mut h=Sha256::new();let mut total=0u64;let mut buf=[0u8;65536];
 loop{match reader.read(&mut buf){
  Ok(0)=>break,Ok(n)=>{total+=n as u64;h.update(&buf[..n]);},Err(_)=>return Observed::Unreadable
 }}
 if total==size&&format!("{:x}",h.finalize())==hash{Observed::Exact}else{Observed::Different}
}
fn sync_dir(dir:&Path)->Result<(),String>{
 #[cfg(unix)]{fs::File::open(dir).and_then(|f|f.sync_all()).map_err(|e|e.to_string())?;}
 // Windows directory flush is not asserted by this adapter.
 #[cfg(not(unix))]let _=dir;
 Ok(())
}
#[cfg(target_os="linux")]
fn rename_no_replace(from:&Path,to:&Path)->io::Result<()>{
 use std::{ffi::CString,os::unix::ffi::OsStrExt};
 let a=CString::new(from.as_os_str().as_bytes()).map_err(|_|io::Error::new(io::ErrorKind::InvalidInput,"NUL path"))?;
 let b=CString::new(to.as_os_str().as_bytes()).map_err(|_|io::Error::new(io::ErrorKind::InvalidInput,"NUL path"))?;
 // Linux RENAME_NOREPLACE; unsupported filesystems fail closed.
 let r=unsafe{libc::renameat2(libc::AT_FDCWD,a.as_ptr(),libc::AT_FDCWD,b.as_ptr(),libc::RENAME_NOREPLACE)};
 if r==0{Ok(())}else{Err(io::Error::last_os_error())}
}
#[cfg(windows)]
fn rename_no_replace(from:&Path,to:&Path)->io::Result<()>{
 use std::os::windows::ffi::OsStrExt;
 #[link(name="kernel32")]
 extern "system"{fn MoveFileExW(existing:*const u16,new:*const u16,flags:u32)->i32;}
 fn wide(p:&Path)->io::Result<Vec<u16>>{
  let mut w:Vec<_>=p.as_os_str().encode_wide().collect();
  if w.contains(&0){return Err(io::Error::new(io::ErrorKind::InvalidInput,"NUL path"))}
  w.push(0);Ok(w)
 }
 let a=wide(from)?;let b=wide(to)?;
 // WRITE_THROUGH only: no REPLACE_EXISTING, no COPY_ALLOWED.
 let r=unsafe{MoveFileExW(a.as_ptr(),b.as_ptr(),8)};
 if r!=0{Ok(())}else{Err(io::Error::last_os_error())}
}
#[cfg(not(any(target_os="linux",windows)))]
fn rename_no_replace(_from:&Path,_to:&Path)->io::Result<()>{Err(io::Error::new(io::ErrorKind::Unsupported,"No safe publication primitive"))}


// All names here are single portable leaf components, never paths.
fn leaf(name:&str)->Result<(),String>{
 if name.is_empty()||name.len()>255||!name.is_ascii()||name=="."||name==".."||name.ends_with('.')||name.ends_with(' ')||name.bytes().any(|b|b<32||b==127||b"/\\:<>|\"?*".contains(&b)){return Err("Unsafe transaction filename".into())}
 let stem=name.split('.').next().unwrap_or("").trim_end_matches(' ').to_ascii_uppercase();
 if matches!(stem.as_str(),"CON"|"PRN"|"AUX"|"NUL")||(stem.len()==4&&(stem.starts_with("COM")||stem.starts_with("LPT"))&&stem.as_bytes()[3].is_ascii_digit()){return Err("Reserved transaction filename".into())}
 Ok(())
}
#[cfg(target_os="linux")]
fn relative_open(dir:&crate::destination::HeldDirectory,name:&str,create:bool)->Result<fs::File,String>{
 use std::{ffi::CString,os::fd::{AsRawFd,FromRawFd}};
 leaf(name)?;
 let name=CString::new(name).map_err(|_|"NUL filename")?;
 let flags=libc::O_NOFOLLOW|libc::O_CLOEXEC|libc::O_NONBLOCK|if create{libc::O_RDWR|libc::O_CREAT|libc::O_EXCL}else{libc::O_RDONLY};
 let fd=unsafe{libc::openat(dir.file().as_raw_fd(),name.as_ptr(),flags,0o600)};
 if fd<0{return Err(io::Error::last_os_error().to_string())}
 let f=unsafe{fs::File::from_raw_fd(fd)};
 let m=f.metadata().map_err(|e|e.to_string())?;
 if !m.is_file(){return Err("Not a regular transaction file".into())}
 Ok(f)
}
#[cfg(target_os="linux")]
fn relative_rename(from:&crate::destination::HeldDirectory,old:&str,to:&crate::destination::HeldDirectory,new:&str)->Result<(),String>{
 use std::{ffi::CString,os::fd::AsRawFd};
 leaf(old)?;leaf(new)?;
 if !from.same_volume(to){return Err("Cross-volume publication refused".into())}
 let a=CString::new(old).map_err(|_|"NUL filename")?;let b=CString::new(new).map_err(|_|"NUL filename")?;
 let r=unsafe{libc::renameat2(from.file().as_raw_fd(),a.as_ptr(),to.file().as_raw_fd(),b.as_ptr(),libc::RENAME_NOREPLACE)};
 if r==0{Ok(())}else{Err(io::Error::last_os_error().to_string())}
}
// Native root-relative file handles: no path fallback for writes.
#[cfg(windows)]
mod windows_relative{
 use super::*;
 use crate::destination::HeldDirectory;
 use std::{ffi::c_void,os::windows::{io::{AsRawHandle,FromRawHandle},fs::MetadataExt}};
 type Handle=*mut c_void;
 #[repr(C)]
 struct UnicodeString{length:u16,maximum_length:u16,buffer:*mut u16}
 #[repr(C)]
 struct ObjectAttributes{length:u32,root:Handle,name:*mut UnicodeString,attributes:u32,security:*mut c_void,qos:*mut c_void}
 #[repr(C)]
 struct IoStatus{status:usize,information:usize}
 #[link(name="ntdll")]
 extern "system"{
  fn NtCreateFile(handle:*mut Handle,access:u32,attributes:*mut ObjectAttributes,status:*mut IoStatus,allocation:*const i64,file_attributes:u32,share:u32,disposition:u32,options:u32,ea:*const c_void,ea_length:u32)->i32;
  fn RtlNtStatusToDosError(status:i32)->u32;
  fn NtSetInformationFile(handle:Handle,status:*mut IoStatus,information:*mut c_void,length:u32,class:u32)->i32;
 }
 fn nt_result(status:i32)->Result<(),String>{
  if status==0{Ok(())}else if status<0{Err(io::Error::from_raw_os_error(unsafe{RtlNtStatusToDosError(status)} as i32).to_string())}else{Err(format!("Unexpected native status {status:#x}"))}
 }
 pub(super) fn open(dir:&HeldDirectory,name:&str,create:bool,rename:bool)->Result<fs::File,String>{
  open_kind(dir,name,create,rename,false)
 }
 pub(super) fn open_kind(dir:&HeldDirectory,name:&str,create:bool,rename:bool,directory:bool)->Result<fs::File,String>{
  leaf(name)?;
  let mut wide:Vec<u16>=name.encode_utf16().collect();
  let len=(wide.len()*2) as u16;
  let mut unicode=UnicodeString{length:len,maximum_length:len,buffer:wide.as_mut_ptr()};
  let mut object=ObjectAttributes{length:std::mem::size_of::<ObjectAttributes>() as u32,root:dir.file().as_raw_handle(),name:&mut unicode,attributes:0x40,security:std::ptr::null_mut(),qos:std::ptr::null_mut()};
  let mut status=IoStatus{status:0,information:0};let mut handle=std::ptr::null_mut();
  // SYNCHRONIZE and synchronous non-directory open; do not follow reparse
  // points. FILE_CREATE never replaces. Share read only, not write/delete.
  let access=0x80000000|0x00100000|(if create&&!directory{0x40000000}else{0})|(if rename{0x00010000}else{0});
  let options=0x00200000|0x20|if directory{1}else{0x40};
  let result=unsafe{NtCreateFile(&mut handle,access,&mut object,&mut status,std::ptr::null(),if directory{0x10}else{0x80},if directory{3}else{1},if create{2}else{1},options,std::ptr::null(),0)};
  nt_result(result)?;
  if handle.is_null(){return Err("Missing native file handle".into())}
  let file=unsafe{fs::File::from_raw_handle(handle)};
  let meta=file.metadata().map_err(|e|e.to_string())?;
  if (if directory{!meta.is_dir()}else{!meta.is_file()})||meta.file_attributes()&0x400!=0{return Err("Not a normal transaction object".into())}
  Ok(file)
 }
 pub(super) fn delete(file:&fs::File)->Result<(),String>{
  let mut status=IoStatus{status:0,information:0};
  let mut remove:u8=1;
  nt_result(unsafe{NtSetInformationFile(file.as_raw_handle(),&mut status,(&mut remove as *mut u8).cast(),1,13)})
 }
 pub(super) fn rename(file:&fs::File,to:&HeldDirectory,name:&str)->Result<(),String>{
  leaf(name)?;
  // FILE_RENAME_INFORMATION: ReplaceIfExists=false, held root handle,
  // length in bytes, trailing UTF-16 filename. Respect ABI alignment.
  #[repr(C)]
  struct Header{replace:u8,root:Handle,length:u32,name:[u16;1]}
  let wide:Vec<u16>=name.encode_utf16().collect();
  let offset=std::mem::offset_of!(Header,name);
  let len=offset+wide.len()*2;
  let mut buffer=vec![0usize;(len.max(std::mem::size_of::<Header>())+std::mem::size_of::<usize>()-1)/std::mem::size_of::<usize>()];
  let ptr=buffer.as_mut_ptr().cast::<Header>();
  unsafe{
   std::ptr::addr_of_mut!((*ptr).replace).write(0);
   std::ptr::addr_of_mut!((*ptr).root).write(to.file().as_raw_handle());
   std::ptr::addr_of_mut!((*ptr).length).write((wide.len()*2) as u32);
   std::ptr::copy_nonoverlapping(wide.as_ptr(),buffer.as_mut_ptr().cast::<u8>().add(offset).cast::<u16>(),wide.len());
  }
  let mut status=IoStatus{status:0,information:0};
  nt_result(unsafe{NtSetInformationFile(file.as_raw_handle(),&mut status,buffer.as_mut_ptr().cast(),len as u32,10)})
 }
}
#[cfg(windows)]
pub(crate) fn create_relative_directory(dir:&crate::destination::HeldDirectory,name:&str)->Result<fs::File,String>{windows_relative::open_kind(dir,name,true,false,true)}
#[cfg(windows)]
fn relative_open(dir:&crate::destination::HeldDirectory,name:&str,create:bool)->Result<fs::File,String>{windows_relative::open(dir,name,create,false)}
#[cfg(windows)]
fn relative_sync(_dir:&crate::destination::HeldDirectory)->Result<(),String>{
 // File sync is performed during staging. Windows directory flush
 // durability is not asserted.
 Ok(())
}
#[cfg(target_os="linux")]
fn relative_sync(dir:&crate::destination::HeldDirectory)->Result<(),String>{dir.file().sync_all().map_err(|e|e.to_string())}

// Read a bounded regular file through the same held-directory, no-follow path
// used for transaction verification. No path-based fallback.
#[cfg(any(target_os="linux",windows))]
pub(crate) fn relative_read_bounded(dir:&crate::destination::HeldDirectory,name:&str,limit:u64)->Result<(Vec<u8>,fs::File),String>{
 dir.check()?;
 let f=relative_open(dir,name,false)?;
 let size=f.metadata().map_err(|e|e.to_string())?.len();
 if size>limit{return Err("Relative file exceeds inspection limit".into())}
 let mut bytes=Vec::new();
 (&f).take(limit.saturating_add(1)).read_to_end(&mut bytes).map_err(|e|e.to_string())?;
 if bytes.len() as u64!=size{return Err("Relative file changed during inspection".into())}
 dir.check()?;
 Ok((bytes,f))
}
#[cfg(any(target_os="linux",windows))]
pub(crate) fn relative_verify(dir:&crate::destination::HeldDirectory,name:&str,hash:&str,size:u64)->Result<(),String>{
 let f=relative_open(dir,name,false)?;
 verify_open_file(&f,hash,size)
}
#[cfg(any(target_os="linux",windows))]
fn verify_open_file(f:&fs::File,hash:&str,size:u64)->Result<(),String>{
 if f.metadata().map_err(|e|e.to_string())?.len()!=size{return Err("Relative file size mismatch".into())}
 let mut reader=f.take(size.saturating_add(1));let mut h=Sha256::new();let mut total=0u64;let mut buf=[0u8;65536];
 loop{let n=reader.read(&mut buf).map_err(|e|e.to_string())?;if n==0{break}total+=n as u64;h.update(&buf[..n]);}
 if total!=size||format!("{:x}",h.finalize())!=hash{return Err("Relative file hash mismatch".into())}
 Ok(())
}
#[cfg(any(target_os="linux",windows))]
pub(crate) fn relative_create(dir:&crate::destination::HeldDirectory,name:&str,bytes:&[u8],hash:&str,guard:&mut impl FnMut()->Result<(),String>)->Result<(),String>{
 leaf(name)?;
 if bytes.is_empty()||bytes.len() as u64>MAX||digest(bytes)!=hash{return Err("Staging bytes do not match reviewed digest".into())}
 guard()?;dir.check()?;vacant(dir.path(),name)?;
 let mut f=relative_open(dir,name,true)?;
 f.write_all(bytes).and_then(|_|f.sync_all()).map_err(|e|e.to_string())?;drop(f);
 guard()?;dir.check()?;relative_verify(dir,name,hash,bytes.len() as u64)?;
 relative_sync(dir)
}
#[cfg(any(target_os="linux",windows))]
pub(crate) fn relative_publish(stage:&crate::destination::HeldDirectory,part:&str,target:&crate::destination::HeldDirectory,name:&str,hash:&str,size:u64,guard:&mut impl FnMut()->Result<(),String>)->Result<(),String>{
 leaf(part)?;leaf(name)?;
 guard()?;stage.check()?;target.check()?;vacant(target.path(),name)?;
 if !stage.same_volume(target){return Err("Cross-volume publication refused".into())}
 #[cfg(target_os="linux")]
 {
  relative_verify(stage,part,hash,size)?;
  guard()?;stage.check()?;target.check()?;
  relative_rename(stage,part,target,name)?;
 }
 #[cfg(windows)]
 {
  let file=windows_relative::open(stage,part,false,true)?;
  verify_open_file(&file,hash,size)?;
  guard()?;stage.check()?;target.check()?;
  windows_relative::rename(&file,target,name)?;
  drop(file);
 }
 guard()?;stage.check()?;target.check()?;
 relative_verify(target,name,hash,size)?;
 relative_sync(stage)?;relative_sync(target)
}

// Only for exact transaction-owned files after a verified completion record.
// Linux unlinkat is name-relative, not an atomic compare-and-unlink.
#[cfg(any(target_os="linux",windows))]
pub(crate) fn relative_remove_verified(dir:&crate::destination::HeldDirectory,name:&str,hash:&str,size:u64,guard:&mut impl FnMut()->Result<(),String>)->Result<(),String>{
 leaf(name)?;guard()?;dir.check()?;
 #[cfg(windows)]{
  let file=windows_relative::open(dir,name,false,true)?;
  verify_open_file(&file,hash,size)?;
  guard()?;dir.check()?;windows_relative::delete(&file)?;drop(file);
 }
 #[cfg(target_os="linux")]{
  use std::{ffi::CString,os::{fd::AsRawFd,unix::fs::MetadataExt}};
  let file=relative_open(dir,name,false)?;verify_open_file(&file,hash,size)?;
  let original=file.metadata().map_err(|e|e.to_string())?;
  guard()?;dir.check()?;
  let current=relative_open(dir,name,false)?.metadata().map_err(|e|e.to_string())?;
  if original.dev()!=current.dev()||original.ino()!=current.ino()||original.len()!=current.len(){return Err("Cleanup object changed".into())}
  let leaf=CString::new(name).map_err(|_|"NUL filename")?;
  if unsafe{libc::unlinkat(dir.file().as_raw_fd(),leaf.as_ptr(),0)}!=0{return Err(io::Error::last_os_error().to_string())}
 }
 guard()?;dir.check()?;vacant(dir.path(),name)?;relative_sync(dir)
}

// Remove only the exact empty directory already verified by its owner.
// Never recurse, and never delete an unexpected directory at the same name.
#[cfg(any(target_os="linux",windows))]
pub(crate) fn relative_remove_empty_directory(parent:&crate::destination::HeldDirectory,stage:crate::destination::HeldDirectory,guard:&mut impl FnMut()->Result<(),String>)->Result<(),String>{
 let name=stage.path().file_name().and_then(|n|n.to_str()).ok_or("Invalid cleanup directory name")?.to_owned();
 leaf(&name)?;guard()?;parent.check()?;stage.check()?;
 if stage.path().parent()!=Some(parent.path())||!parent.same_volume(&stage){return Err("Cleanup directory outside held parent".into())}
 if fs::read_dir(stage.path()).map_err(|e|e.to_string())?.next().is_some(){return Err("Cleanup directory not empty; preserved".into())}
 #[cfg(windows)]{
  // Existing directory handle intentionally denies delete sharing. Capture
  // its identity before releasing it; compare against a native relative
  // DELETE handle before deleting. The kernel refuses nonempty directories.
  let expected=stage.identity_token()?;drop(stage);
  let file=windows_relative::open_kind(parent,&name,false,true,true)?;
  if crate::destination::directory_identity_token(&file)?!=expected{return Err("Cleanup directory changed".into())}
  guard()?;parent.check()?;windows_relative::delete(&file)?;drop(file);
 }
 #[cfg(target_os="linux")]{
  use std::{ffi::CString,os::{fd::AsRawFd,unix::fs::OpenOptionsExt}};
  let current=fs::OpenOptions::new().read(true).custom_flags(libc::O_DIRECTORY|libc::O_NOFOLLOW|libc::O_CLOEXEC).open(parent.path().join(&name)).map_err(|e|e.to_string())?;
  if !stage.matches_handle(&current)?{return Err("Cleanup directory changed".into())}
  guard()?;parent.check()?;stage.check()?;
  let leaf=CString::new(name.as_str()).map_err(|_|"NUL cleanup name")?;
  if unsafe{libc::unlinkat(parent.file().as_raw_fd(),leaf.as_ptr(),libc::AT_REMOVEDIR)}!=0{return Err(io::Error::last_os_error().to_string())}
 }
 parent.check()?;vacant(parent.path(),&name)?;relative_sync(parent)
}

// Move an already authenticated directory intact, never merge or replace.
// Caller verifies transaction ownership before consuming the held directory.
#[cfg(any(target_os="linux",windows))]
pub(crate) fn relative_move_directory(parent:&crate::destination::HeldDirectory,stage:crate::destination::HeldDirectory,target:&crate::destination::HeldDirectory,guard:&mut impl FnMut()->Result<(),String>)->Result<(),String>{
 let name=stage.path().file_name().and_then(|n|n.to_str()).ok_or("Invalid migration name")?.to_owned();
 leaf(&name)?;guard()?;parent.check()?;stage.check()?;target.check()?;
 if stage.path().parent()!=Some(parent.path())||!parent.same_volume(&stage)||!parent.same_volume(target){return Err("Directory migration crosses held boundaries".into())}
 vacant(target.path(),&name)?;
 #[cfg(windows)]{
  let expected=stage.identity_token()?;drop(stage);
  let file=windows_relative::open_kind(parent,&name,false,true,true)?;
  if crate::destination::directory_identity_token(&file)?!=expected{return Err("Migration directory changed".into())}
  guard()?;parent.check()?;target.check()?;
  windows_relative::rename(&file,target,&name)?;drop(file);
  let moved=crate::destination::HeldDirectory::open(&target.path().join(&name))?;
  if moved.identity_token()?!=expected{return Err("Migration readback identity mismatch".into())}
 }
 #[cfg(target_os="linux")]{
  guard()?;stage.check()?;parent.check()?;target.check()?;
  relative_rename(parent,&name,target,&name)?;
  let moved=crate::destination::HeldDirectory::open(&target.path().join(&name))?;
  if !stage.matches_handle(moved.file())?{return Err("Migration readback identity mismatch".into())}
 }
 parent.check()?;target.check()?;vacant(parent.path(),&name)?;
 relative_sync(parent)?;relative_sync(target)
}

fn create_verified(dir:&Path,name:&str,bytes:&[u8],hash:&str,guard:&mut impl FnMut()->Result<(),String>)->Result<(),String>{
 if bytes.is_empty()||bytes.len() as u64>MAX||digest(bytes)!=hash{return Err("Staging bytes do not match reviewed digest".into())}
 #[cfg(any(target_os="linux",windows))]{
  let held=crate::destination::HeldDirectory::open(dir)?;
  return relative_create(&held,name,bytes,hash,guard)
 }
 #[cfg(not(any(target_os="linux",windows)))]{
 guard()?;vacant(dir,name)?;
 let path=dir.join(name);
 let mut f=fs::OpenOptions::new().create_new(true).write(true).open(&path).map_err(|e|e.to_string())?;
 // On failure retain the non-installable partial for review.
 f.write_all(bytes).and_then(|_|f.sync_all()).map_err(|e|e.to_string())?;drop(f);
 guard()?;
 if observe(&path,hash,bytes.len() as u64)!=Observed::Exact{return Err("Staging readback failed".into())}
 sync_dir(dir)
 }
}
fn publish_verified(stage:&Path,part:&str,target:&Path,name:&str,hash:&str,size:u64,guard:&mut impl FnMut()->Result<(),String>)->Result<(),String>{
 #[cfg(any(target_os="linux",windows))]{
  let source=crate::destination::HeldDirectory::open(stage)?;
  let destination=crate::destination::HeldDirectory::open(target)?;
  return relative_publish(&source,part,&destination,name,hash,size,guard)
 }
 #[cfg(not(any(target_os="linux",windows)))]{
 guard()?;directory(stage)?;vacant(target,name)?;
 let src=stage.join(part);let dst=target.join(name);
 if observe(&src,hash,size)!=Observed::Exact{return Err("Staged bytes not exact; preserve for review".into())}
 guard()?;
 rename_no_replace(&src,&dst).map_err(|e|format!("No-clobber publication failed: {e}"))?;
 guard()?;
 if observe(&dst,hash,size)!=Observed::Exact{return Err("Publication occurred but readback failed; recovery required".into())}
 sync_dir(stage)?;sync_dir(target)?;
 Ok(())
 }
}
fn entry(j:&Journal,index:usize)->Result<&Entry,String>{
 if !j.validate(){return Err("Invalid transaction".into())}
 j.entries.get(index).ok_or("Unknown transaction entry".into())
}
// These functions are not production write authority. A future handle-bound
// adapter must establish directory ownership, volume identity and exclusion.
pub(crate) fn stage_package(j:&Journal,index:usize,stage:&Path,bytes:&[u8],guard:&mut impl FnMut()->Result<(),String>)->Result<(),String>{
 let e=entry(j,index)?;
 if bytes.len() as u64!=e.bytes{return Err("Staging size mismatch".into())}
 create_verified(stage,&format!("package-{index:03}.part"),bytes,&e.sha256,guard)
}
pub(crate) fn publish_package(j:&Journal,index:usize,stage:&Path,updates:&Path,guard:&mut impl FnMut()->Result<(),String>)->Result<(),String>{
 let e=entry(j,index)?;
 publish_verified(stage,&format!("package-{index:03}.part"),updates,&e.filename,&e.sha256,e.bytes,guard)
}
// Only the missing-inventory case is implemented. Existing metadata needs
// an exclusive handle-bound replacement protocol; never overwrite it here.
pub(crate) fn publish_initial_inventory(j:&Journal,stage:&Path,updates:&Path,root:&Path,bytes:&[u8],expected:&str,guard:&mut impl FnMut()->Result<(),String>)->Result<(),String>{
 if !j.validate()||bytes.len()>1024*1024||digest(bytes)!=expected{return Err("Invalid inventory commit".into())}
 guard()?;directory(updates)?;
 for e in &j.entries{if observe(&updates.join(&e.filename),&e.sha256,e.bytes)!=Observed::Exact{return Err("Package publication incomplete; inventory unchanged".into())}}
 vacant(root,"SPARK-Inventory.json")?;
 create_verified(stage,"inventory.part",bytes,expected,guard)?;
 // Recheck all finals before publishing metadata.
 guard()?;
 for e in &j.entries{if observe(&updates.join(&e.filename),&e.sha256,e.bytes)!=Observed::Exact{return Err("Package changed; inventory unchanged".into())}}
 publish_verified(stage,"inventory.part",root,"SPARK-Inventory.json",expected,bytes.len() as u64,guard)
}
// Existing metadata is never overwritten. Move the exact old inventory into
// the owned transaction directory, then publish the prepared replacement via
// no-clobber rename. The brief missing-inventory state is recoverable ONLY
// with the exact original backup and local intent/payload. No auto-delete.
// Caller must ensure exclusive directory/volume ownership and validate schema.
pub(crate) fn inventory_path(root:&Path)->Result<Option<std::path::PathBuf>,String>{
 let held=crate::destination::HeldDirectory::open(root)?;
 crate::inventory_route::inventory_location(&held)
}
pub(crate) fn verify_finals(j:&Journal,updates:&Path)->Result<(),String>{
 directory(updates)?;
 for e in &j.entries{
  if observe(&updates.join(&e.filename),&e.sha256,e.bytes)!=Observed::Exact{
   return Err("Package publication incomplete or changed; inventory unchanged".into())
  }
 }
 Ok(())
}
fn verify_finals_held(j:&Journal,updates:&crate::destination::HeldDirectory)->Result<(),String>{
 updates.check()?;
 for e in &j.entries{relative_verify(updates,&e.filename,&e.sha256,e.bytes)?;}
 Ok(())
}
pub(crate) fn commit_inventory(record:&IntentRecord,payload:&InventoryPayload,stage:&Path,updates:&Path,root:&Path,guard:&mut impl FnMut()->Result<(),String>)->Result<(),String>{
 let stage=crate::destination::HeldDirectory::open(stage)?;
 let updates=crate::destination::HeldDirectory::open(updates)?;
 let root=crate::destination::HeldDirectory::open(root)?;
 commit_inventory_held(record,payload,&stage,&updates,&root,guard)
}
pub(crate) fn commit_inventory_held(record:&IntentRecord,payload:&InventoryPayload,held_stage:&crate::destination::HeldDirectory,held_updates:&crate::destination::HeldDirectory,held_root:&crate::destination::HeldDirectory,guard:&mut impl FnMut()->Result<(),String>)->Result<(),String>{
 let stage=held_stage.path();
 let route=crate::inventory_route::InventoryRoute::open(held_root)?;
 let mut check=||{guard()?;route.check()?;held_stage.check()?;held_updates.check()?;held_root.check()?;if !held_root.same_volume(held_stage)||!held_root.same_volume(held_updates){return Err("Transaction crosses filesystem boundary".into())}Ok(())};
 let guard=&mut check;
 payload.validate(record)?;
 let j=record.model();let next_hash=&record.next_inventory_sha256;let next_size=payload.next.len() as u64;
 guard()?;directory(stage)?;verify_finals_held(&j,held_updates)?;
 let backup=stage.join("inventory.previous");
 let pending=stage.join("inventory.part");
 let current=route.current()?;
 let backup_state=match &payload.previous{
  Some(b)=>observe(&backup,record.previous_inventory_sha256.as_deref().unwrap(),b.len() as u64),
  None=>match fs::symlink_metadata(&backup){Err(e) if e.kind()==io::ErrorKind::NotFound=>Observed::Missing,_=>Observed::Different}
 };
 if matches!(backup_state,Observed::Different|Observed::Unreadable){return Err("Unexpected inventory backup; preserve for review".into())}
 let pending_state=observe(&pending,next_hash,next_size);
 if matches!(pending_state,Observed::Different|Observed::Unreadable){return Err("Unexpected pending inventory; preserve for review".into())}
 if let Some(p)=&current{
  if observe(p,next_hash,next_size)==Observed::Exact{
   if payload.previous.is_some()&&backup_state!=Observed::Exact{return Err("New inventory found without original backup; review".into())}
   return Ok(())
  }
 }
 match (&payload.previous,&current,backup_state){
  (None,None,Observed::Missing)=>{},
  (Some(old),Some(p),Observed::Missing) if observe(p,record.previous_inventory_sha256.as_deref().unwrap(),old.len() as u64)==Observed::Exact=>{},
  (Some(_),None,Observed::Exact)=>{}, // interrupted after old inventory moved
  _=>return Err("Inventory changed or recovery state ambiguous; preserve for review".into())
 }
 if pending_state==Observed::Missing{relative_create(held_stage,"inventory.part",&payload.next,next_hash,guard)?;}
 guard()?;verify_finals_held(&j,held_updates)?;
 if let (Some(old),Some(path))=(&payload.previous,&current){
  if route.current()?.as_ref()!=Some(path)||observe(path,record.previous_inventory_sha256.as_deref().unwrap(),old.len() as u64)!=Observed::Exact{return Err("Original inventory changed before backup".into())}
  vacant(stage,"inventory.previous")?;
  guard()?;
  let name=path.file_name().and_then(|n|n.to_str()).ok_or("Invalid inventory filename")?;
  relative_publish(route.dir(),name,held_stage,"inventory.previous",record.previous_inventory_sha256.as_deref().unwrap(),old.len() as u64,guard)?;
  guard()?;
  if observe(&backup,record.previous_inventory_sha256.as_deref().unwrap(),old.len() as u64)!=Observed::Exact{return Err("Original inventory backup readback failed; recovery required".into())}
  relative_sync(route.dir())?;relative_sync(held_stage)?;
 }
 guard()?;verify_finals_held(&j,held_updates)?;
 if let Some(old)=&payload.previous{
  if observe(&backup,record.previous_inventory_sha256.as_deref().unwrap(),old.len() as u64)!=Observed::Exact{return Err("Original inventory backup missing; recovery required".into())}
 }
 relative_publish(held_stage,"inventory.part",route.dir(),route.filename(),next_hash,next_size,guard)?;
 route.verify(next_hash,next_size)
}
#[cfg(test)]
mod tests{
 use super::*;use std::path::PathBuf;
 fn fixture()->(tempfile::TempDir,Journal,PathBuf,PathBuf){
  let d=tempfile::tempdir().unwrap();let stage=d.path().join("stage");let updates=d.path().join("updates");
  fs::create_dir(&stage).unwrap();fs::create_dir(&updates).unwrap();
  let j=Journal{volume_id:"fixture".into(),root:"fixture".into(),capacity:1000000,entries:vec![Entry{filename:"package.zip".into(),sha256:digest(b"package"),bytes:7}]};
  (d,j,stage,updates)
 }
 fn ok()->Result<(),String>{Ok(())}
 #[test]fn publication_and_inventory_order(){
  let (d,j,s,u)=fixture();let b=b"package";let metadata=b"{}";let h=digest(metadata);
  fs::write(u.join("keep.txt"),b"original").unwrap();
  assert!(publish_initial_inventory(&j,&s,&u,d.path(),metadata,&h,&mut ok).is_err());
  stage_package(&j,0,&s,b,&mut ok).unwrap();
  assert!(!u.join("package.zip").exists());publish_package(&j,0,&s,&u,&mut ok).unwrap();
  assert_eq!(fs::read(u.join("package.zip")).unwrap(),b);assert!(!s.join("package-000.part").exists());
  publish_initial_inventory(&j,&s,&u,d.path(),metadata,&h,&mut ok).unwrap();
  assert_eq!(fs::read(d.path().join("SPARK-Inventory.json")).unwrap(),metadata);
  assert!(publish_initial_inventory(&j,&s,&u,d.path(),metadata,&h,&mut ok).is_err());
  assert_eq!(fs::read(u.join("keep.txt")).unwrap(),b"original");
 }
 fn intent(j:&Journal,previous:Option<&[u8]>,next:&[u8])->(IntentRecord,InventoryPayload){
  use crate::transaction_journal::FileIntent;
  (IntentRecord{retirements:vec![],schema_version:1,volume_id:j.volume_id.clone(),root:j.root.clone(),capacity:j.capacity,destination_snapshot:digest(b"scan"),entries:j.entries.iter().map(|e|FileIntent{filename:e.filename.clone(),sha256:e.sha256.clone(),bytes:e.bytes,package_id:"example".into(),version:"1".into(),locked:true}).collect(),previous_inventory_sha256:previous.map(digest),next_inventory_sha256:digest(next)},InventoryPayload{previous:previous.map(|b|b.to_vec()),next:next.to_vec()})
 }
 #[test]fn managed_inventory_commit_and_interrupted_backup(){
  let (d,j,s,u)=fixture();let root=crate::destination::HeldDirectory::open(d.path()).unwrap();
  let layout=crate::inventory_route::initialize(&root).unwrap();
  let target=layout.inventory_dir().path().join(crate::inventory_route::INVENTORY);
  fs::write(&target,b"old").unwrap();
  let (r,payload)=intent(&j,Some(b"old"),b"new");
  stage_package(&j,0,&s,b"package",&mut ok).unwrap();publish_package(&j,0,&s,&u,&mut ok).unwrap();
  // Simulate interruption after moving the original inventory out.
  fs::rename(&target,s.join("inventory.previous")).unwrap();
  fs::write(s.join("inventory.part"),b"new").unwrap();
  commit_inventory(&r,&payload,&s,&u,d.path(),&mut ok).unwrap();
  assert_eq!(fs::read(&target).unwrap(),b"new");
  assert_eq!(fs::read(s.join("inventory.previous")).unwrap(),b"old");
  assert!(!d.path().join("SPARK-Inventory.json").exists());
  commit_inventory(&r,&payload,&s,&u,d.path(),&mut ok).unwrap();
  fs::write(d.path().join("SPARK-Inventory.json"),b"foreign").unwrap();
  assert!(commit_inventory(&r,&payload,&s,&u,d.path(),&mut ok).is_err());
  assert_eq!(fs::read(&target).unwrap(),b"new");
 }
 #[test]fn existing_inventory_preserved_and_committed(){
  let (d,j,s,u)=fixture();let root=d.path();let p=root.join("SPARK-Inventory.json");fs::write(&p,b"old").unwrap();
  let (r,payload)=intent(&j,Some(b"old"),b"new");
  assert!(commit_inventory(&r,&payload,&s,&u,root,&mut ok).is_err());assert_eq!(fs::read(&p).unwrap(),b"old");
  stage_package(&j,0,&s,b"package",&mut ok).unwrap();publish_package(&j,0,&s,&u,&mut ok).unwrap();
  commit_inventory(&r,&payload,&s,&u,root,&mut ok).unwrap();
  assert_eq!(fs::read(&p).unwrap(),b"new");assert_eq!(fs::read(s.join("inventory.previous")).unwrap(),b"old");
  commit_inventory(&r,&payload,&s,&u,root,&mut ok).unwrap();
 }
 #[test]fn resume_after_backup_without_overwrite(){
  let (d,j,s,u)=fixture();let root=d.path();
  let (r,payload)=intent(&j,Some(b"old"),b"new");
  stage_package(&j,0,&s,b"package",&mut ok).unwrap();publish_package(&j,0,&s,&u,&mut ok).unwrap();
  fs::write(s.join("inventory.previous"),b"old").unwrap();fs::write(s.join("inventory.part"),b"new").unwrap();
  let p=root.join("SPARK-Inventory.json");fs::write(&p,b"foreign").unwrap();
  assert!(commit_inventory(&r,&payload,&s,&u,root,&mut ok).is_err());assert_eq!(fs::read(&p).unwrap(),b"foreign");
  fs::remove_file(&p).unwrap(); // simulate original backed up, no final metadata
  commit_inventory(&r,&payload,&s,&u,root,&mut ok).unwrap();assert_eq!(fs::read(&p).unwrap(),b"new");
  assert_eq!(fs::read(s.join("inventory.previous")).unwrap(),b"old");
 }
 #[test]fn missing_old_without_backup_is_not_recoverable(){
  let (d,j,s,u)=fixture();let (r,p)=intent(&j,Some(b"old"),b"new");
  stage_package(&j,0,&s,b"package",&mut ok).unwrap();publish_package(&j,0,&s,&u,&mut ok).unwrap();
  assert!(commit_inventory(&r,&p,&s,&u,d.path(),&mut ok).is_err());
  assert!(!d.path().join("SPARK-Inventory.json").exists());
 }
 #[test]fn kernel_no_clobber(){
  let (_d,_j,s,u)=fixture();let a=s.join("test.part");let b=u.join("test.zip");fs::write(&a,b"new").unwrap();fs::write(&b,b"old").unwrap();
  assert!(rename_no_replace(&a,&b).is_err());assert_eq!(fs::read(a).unwrap(),b"new");assert_eq!(fs::read(b).unwrap(),b"old");
 }
 #[test]fn collision_and_tamper(){
  let (_d,j,s,u)=fixture();assert!(stage_package(&j,0,&s,b"changed",&mut ok).is_err());
  stage_package(&j,0,&s,b"package",&mut ok).unwrap();fs::write(u.join("PACKAGE.ZIP"),b"existing").unwrap();
  assert!(publish_package(&j,0,&s,&u,&mut ok).is_err());assert_eq!(fs::read(u.join("PACKAGE.ZIP")).unwrap(),b"existing");
  fs::remove_file(u.join("PACKAGE.ZIP")).unwrap();fs::write(s.join("package-000.part"),b"changed").unwrap();
  assert!(publish_package(&j,0,&s,&u,&mut ok).is_err());assert!(!u.join("package.zip").exists());
 }
 #[test]fn interruption_before_publication(){
  let (_d,j,s,u)=fixture();stage_package(&j,0,&s,b"package",&mut ok).unwrap();
  let mut count=0;let mut guard=||{count+=1;if count==2{Err("destination disconnected".into())}else{Ok(())}};
  assert!(publish_package(&j,0,&s,&u,&mut guard).is_err());assert!(!u.join("package.zip").exists());assert!(s.join("package-000.part").exists());
 }
 #[cfg(unix)]
 #[test]fn symlink_stage_rejected(){
  let (d,j,s,_u)=fixture();let link=d.path().join("link");std::os::unix::fs::symlink(&s,&link).unwrap();
  assert!(stage_package(&j,0,&link,b"package",&mut ok).is_err());assert_eq!(fs::read_dir(s).unwrap().count(),0);
 }
}

#[cfg(all(test,target_os="linux"))]
mod relative_tests{
 use super::*;use crate::destination::HeldDirectory;
 #[test]fn relative_rename_uses_original_directory_not_replaced_path(){
  let t=tempfile::tempdir().unwrap();let src=t.path().join("src");let dst=t.path().join("dst");
  fs::create_dir(&src).unwrap();fs::create_dir(&dst).unwrap();fs::write(src.join("x.part"),b"exact").unwrap();
  let a=HeldDirectory::open(&src).unwrap();let b=HeldDirectory::open(&dst).unwrap();
  fs::rename(&dst,t.path().join("old")).unwrap();fs::create_dir(&dst).unwrap();
  assert!(b.check().is_err());
  relative_rename(&a,"x.part",&b,"x.zip").unwrap();
  assert_eq!(fs::read(t.path().join("old/x.zip")).unwrap(),b"exact");assert!(!dst.join("x.zip").exists());
 }
 #[test]fn relative_open_rejects_symlinks_and_existing_files(){
  use std::os::unix::fs::symlink;
  let t=tempfile::tempdir().unwrap();let dir=HeldDirectory::open(t.path()).unwrap();
  fs::write(t.path().join("original"),b"old").unwrap();symlink(t.path().join("original"),t.path().join("link")).unwrap();
  assert!(relative_open(&dir,"link",false).is_err());assert!(relative_open(&dir,"original",true).is_err());
  assert!(relative_open(&dir,"../outside",true).is_err());assert_eq!(fs::read(t.path().join("original")).unwrap(),b"old");
 }
 #[test]fn relative_rename_never_clobbers(){
  let t=tempfile::tempdir().unwrap();let dir=HeldDirectory::open(t.path()).unwrap();
  fs::write(t.path().join("a"),b"new").unwrap();fs::write(t.path().join("b"),b"old").unwrap();
  assert!(relative_rename(&dir,"a",&dir,"b").is_err());assert_eq!(fs::read(t.path().join("b")).unwrap(),b"old");assert_eq!(fs::read(t.path().join("a")).unwrap(),b"new");
 }
}

#[cfg(all(test,windows))]
mod windows_relative_tests{
 use super::*;use crate::destination::HeldDirectory;
 #[test]fn native_relative_create_and_no_clobber(){
  let t=tempfile::tempdir().unwrap();let a=t.path().join("stage");let b=t.path().join("updates");
  fs::create_dir(&a).unwrap();fs::create_dir(&b).unwrap();
  let source=HeldDirectory::open(&a).unwrap();let target=HeldDirectory::open(&b).unwrap();
  let bytes=b"verified";let hash=digest(bytes);
  relative_create(&source,"x.part",bytes,&hash,&mut ||Ok(())).unwrap();
  assert!(relative_create(&source,"x.part",bytes,&hash,&mut ||Ok(())).is_err());
  fs::write(b.join("x.zip"),b"foreign").unwrap();
  let file=windows_relative::open(&source,"x.part",false,true).unwrap();
  assert!(windows_relative::rename(&file,&target,"x.zip").is_err());drop(file);
  assert_eq!(fs::read(b.join("x.zip")).unwrap(),b"foreign");
  relative_publish(&source,"x.part",&target,"y.zip",&hash,bytes.len() as u64,&mut ||Ok(())).unwrap();
  assert_eq!(fs::read(b.join("y.zip")).unwrap(),bytes);assert!(!a.join("x.part").exists());
 }
 #[test]fn rejects_nonleaf_and_directory(){
  let t=tempfile::tempdir().unwrap();let dir=HeldDirectory::open(t.path()).unwrap();
  fs::create_dir(t.path().join("folder")).unwrap();
  assert!(relative_open(&dir,"folder",false).is_err());assert!(relative_open(&dir,"../outside",true).is_err());
 }
}
