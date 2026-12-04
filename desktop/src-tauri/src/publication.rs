//! Isolated, add-only publication primitive. Not connected to live USB or IPC.
//! Path-based checks are not a substitute for an OS-bound volume handle.
//! Caller must own the transaction directories exclusively. Never fall back
//! to a replace-capable rename or a copy directly to an installable filename.
use crate::transaction::{Entry,Journal,Observed};
use sha2::{Digest,Sha256};
use std::{fs,io::{self,Read,Write},path::Path};

const MAX:u64=64*1024*1024;
fn digest(b:&[u8])->String{format!("{:x}",Sha256::digest(b))}
fn plain(m:&fs::Metadata)->bool{
 if m.file_type().is_symlink(){return false}
 #[cfg(windows)]{
  use std::os::windows::fs::MetadataExt;
  if m.file_attributes()&0x400!=0{return false}
 }
 true
}
fn directory(p:&Path)->Result<(),String>{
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
fn observe(path:&Path,hash:&str,size:u64)->Observed{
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

fn create_verified(dir:&Path,name:&str,bytes:&[u8],hash:&str,guard:&mut impl FnMut()->Result<(),String>)->Result<(),String>{
 if bytes.is_empty()||bytes.len() as u64>MAX||digest(bytes)!=hash{return Err("Staging bytes do not match reviewed digest".into())}
 guard()?;vacant(dir,name)?;
 let path=dir.join(name);
 let mut f=fs::OpenOptions::new().create_new(true).write(true).open(&path).map_err(|e|e.to_string())?;
 // On failure retain the non-installable partial for review.
 f.write_all(bytes).and_then(|_|f.sync_all()).map_err(|e|e.to_string())?;drop(f);
 guard()?;
 if observe(&path,hash,bytes.len() as u64)!=Observed::Exact{return Err("Staging readback failed".into())}
 sync_dir(dir)
}
fn publish_verified(stage:&Path,part:&str,target:&Path,name:&str,hash:&str,size:u64,guard:&mut impl FnMut()->Result<(),String>)->Result<(),String>{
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
