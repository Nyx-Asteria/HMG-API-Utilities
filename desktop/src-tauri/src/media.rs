//! Read-only media discovery. No mounting, formatting or writes.
use serde::{Deserialize,Serialize};
use crate::usb_inventory;
use std::{path::{Path,PathBuf},fs,io::Read,process::Command};
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
pub struct Volume{pub id:String,pub root:String,pub label:String,pub filesystem:String,pub capacity:u64,pub free:u64}
#[derive(Debug,Serialize)]
pub struct Inventory{volume:Volume,entries:Vec<Entry>,warnings:Vec<String>,metadata:usb_inventory::MetadataStatus}
#[derive(Debug,Serialize)]
struct Entry{filename:String,bytes:u64,package:Option<crate::archive::Candidate>,warning:Option<String>,association:Option<usb_inventory::Association>}
fn output(mut cmd:Command)->Result<Vec<u8>,String>{
 let r=cmd.output().map_err(|e|format!("Media discovery unavailable: {e}"))?;
 if !r.status.success(){return Err(format!("Media discovery failed: {}",String::from_utf8_lossy(&r.stderr).chars().take(500).collect::<String>()))}
 if r.stdout.len()>2*1024*1024{return Err("Media discovery output exceeds limit".into())}Ok(r.stdout)
}
#[cfg(target_os="windows")]
fn discover()->Result<Vec<Volume>,String>{
 use std::os::windows::process::CommandExt;
 let mut cmd=Command::new("powershell.exe");
 cmd.creation_flags(0x08000000).args(["-NoProfile","-NonInteractive","-Command",r#"
 $ErrorActionPreference='Stop'
 [Console]::OutputEncoding=[System.Text.Encoding]::UTF8
 # Query each storage provider once, then join by disk number and drive letter.
 # Keep the same USB / non-system / exFAT / UniqueId eligibility rules.
 $disks=@(Get-Disk | Where-Object {$_.BusType -eq 'USB' -and -not $_.IsBoot -and -not $_.IsSystem})
 $rows=@()
 if ($disks.Count -gt 0) {
   $numbers=@($disks | ForEach-Object {$_.Number})
   $parts=@(Get-Partition | Where-Object {$_.DriveLetter -and $numbers -contains $_.DiskNumber})
   if ($parts.Count -gt 0) {
     $volumes=@(Get-Volume | Where-Object {$_.DriveLetter -and $_.FileSystem -eq 'exFAT' -and $_.UniqueId})
     $rows=@(foreach ($part in $parts) {
       foreach ($v in @($volumes | Where-Object {$_.DriveLetter -eq $part.DriveLetter})) {
         [pscustomobject]@{id=[string]$v.UniqueId;root=([string]$part.DriveLetter+':\');label=[string]$v.FileSystemLabel;filesystem=[string]$v.FileSystem;capacity=[uint64]$v.Size;free=[uint64]$v.SizeRemaining}
       }
     })
   }
 }
 ConvertTo-Json -InputObject $rows -Compress
 "#]);
 serde_json::from_slice(&output(cmd)?).map_err(|e|format!("Invalid Windows volume response: {e}"))
}
#[cfg(target_os="linux")]
#[derive(Deserialize)]
struct BlockList{blockdevices:Vec<Block>}
#[cfg(target_os="linux")]
#[derive(Deserialize)]
struct Block{
 name:String,#[serde(rename="type")] kind:String,tran:Option<String>,fstype:Option<String>,uuid:Option<String>,label:Option<String>,
 mountpoints:Option<Vec<Option<String>>>,#[serde(default)] children:Vec<Block>,fssize:Option<u64>,fsavail:Option<u64>
}
#[cfg(target_os="linux")]
fn linux_volumes(list:BlockList)->Vec<Volume>{
 fn visit(b:&Block,usb:bool,out:&mut Vec<Volume>){
  let usb=usb||b.kind=="disk"&&b.tran.as_deref()==Some("usb");
  if usb&&b.fstype.as_deref().is_some_and(|s|s.eq_ignore_ascii_case("exfat")){
   if let (Some(uuid),Some(capacity),Some(free),Some(mounts))=(&b.uuid,b.fssize,b.fsavail,&b.mountpoints){
    for root in mounts.iter().flatten().filter(|p|p.starts_with('/')&&*p!="/"&&*p!="/boot"&&*p!="/home"){
     out.push(Volume{id:format!("{}:{}",b.name,uuid),root:root.clone(),label:b.label.clone().unwrap_or_default(),filesystem:"exFAT".into(),capacity,free});
    }
   }
  }
  for child in &b.children{visit(child,usb,out)}
 }
 let mut out=vec![];for b in &list.blockdevices{visit(b,false,&mut out)}out
}
#[cfg(target_os="linux")]
fn discover()->Result<Vec<Volume>,String>{
 let mut cmd=Command::new("lsblk");cmd.args(["--json","--bytes","--output","NAME,TYPE,TRAN,FSTYPE,UUID,LABEL,MOUNTPOINTS,FSSIZE,FSAVAIL"]);
 let list=serde_json::from_slice(&output(cmd)?).map_err(|e|format!("Invalid lsblk response: {e}"))?;
 Ok(linux_volumes(list))
}
#[cfg(not(any(target_os="windows",target_os="linux")))]
fn discover()->Result<Vec<Volume>,String>{Err("Unsupported media platform".into())}
fn select_volume(id:&str,root:&str)->Result<Volume,String>{
 select_discovered_volume(&discover()?,id,root)
}
fn select_discovered_volume(volumes:&[Volume],id:&str,root:&str)->Result<Volume,String>{
 let mut matches=volumes.iter().filter(|v|v.id==id);
 let v=matches.next().ok_or("Selected USB volume disconnected or changed")?;
 if matches.next().is_some()||v.root!=root||!v.filesystem.eq_ignore_ascii_case("exfat")||volumes.iter().filter(|x|x.root.eq_ignore_ascii_case(root)).count()!=1{return Err("USB volume identity or mount location ambiguous".into())}
 Ok(v.clone())
}
fn same_volume(a:&Volume,b:&Volume)->bool{
 a.id==b.id&&a.root==b.root&&a.capacity==b.capacity&&a.filesystem.eq_ignore_ascii_case(&b.filesystem)
}
fn child_dir(parent:&Path,name:&str)->Result<Option<PathBuf>,String>{
 let mut matches=vec![];
 for entry in fs::read_dir(parent).map_err(|e|e.to_string())?{
  let e=entry.map_err(|e|e.to_string())?;
  if e.file_name().to_string_lossy().eq_ignore_ascii_case(name){
   let kind=e.file_type().map_err(|e|e.to_string())?;
   if !kind.is_dir()||kind.is_symlink(){return Err(format!("{name} is not a normal directory"))}
   matches.push(e.path());
  }
 }
 if matches.len()>1{return Err(format!("Ambiguous directory: {name}"))}Ok(matches.pop())
}
fn scan(root:&Path)->Result<(Vec<Entry>,Vec<String>),String>{
 let mut rows=vec![];let mut warnings=vec![];
 let Some(hmg)=child_dir(root,"HMGAPI")?else{return Ok((rows,vec!["HMGAPI directory not present; no files created.".into()]))};
 let Some(updates)=child_dir(&hmg,"updates")?else{return Ok((rows,vec!["updates directory not present; no files created.".into()]))};
 let mut budget=0u64;
 for item in fs::read_dir(updates).map_err(|e|e.to_string())?{
  if rows.len()>=512{warnings.push("Inventory limited to 512 entries".into());break}
  let item=item.map_err(|e|e.to_string())?;let filename=item.file_name().to_string_lossy().into_owned();
  let kind=item.file_type().map_err(|e|e.to_string())?;
  let mut row=Entry{filename,bytes:0,package:None,warning:None,association:None};
  if !kind.is_file()||kind.is_symlink(){row.warning=Some("Not a regular file; untouched".into());rows.push(row);continue}
  row.bytes=item.metadata().map_err(|e|e.to_string())?.len();
  if !row.filename.to_ascii_lowercase().ends_with(".zip"){row.warning=Some("Unrecognized file; untouched".into());rows.push(row);continue}
  if row.bytes>crate::limits::PACKAGE||budget.saturating_add(row.bytes)>crate::limits::BATCH{row.warning=Some("Inspection budget exceeded; untouched".into());rows.push(row);continue}
  budget+=row.bytes;
  let result=(||->Result<crate::archive::Candidate,String>{
   let mut b=vec![];fs::File::open(item.path()).map_err(|e|e.to_string())?.take(crate::limits::PACKAGE+1).read_to_end(&mut b).map_err(|e|e.to_string())?;
   if b.len() as u64!=row.bytes{return Err("File changed during inspection".into())}
   let i=crate::archive::inspect(&b)?;
   if i.candidates.len()!=1||i.candidates[0].path!="(archive root)"{return Err("Not a standalone installable package".into())}
   Ok(i.candidates.into_iter().next().unwrap())
  })();
  match result{Ok(p)=>row.package=Some(p),Err(e)=>row.warning=Some(e)}rows.push(row);
 }
 rows.sort_by(|a,b|a.filename.cmp(&b.filename));Ok((rows,warnings))
}
#[derive(Debug,Serialize)]
pub struct UsbTreeEntry{path:String,directory:bool,bytes:u64,modified:Option<u64>}
#[derive(Debug,Serialize)]
pub struct UsbTree{volume:Volume,entries:Vec<UsbTreeEntry>,limited:bool,fingerprint:String,unreadable:Vec<String>}
fn tree_snapshot(root:&Path)->Result<(Vec<UsbTreeEntry>,bool,String,Vec<String>),String>{
 use sha2::{Digest,Sha256};
 let mut pending=vec![(root.to_path_buf(),String::new(),0usize)];
 let mut entries=Vec::new();let mut limited=false;let mut unreadable=Vec::new();
 while let Some((dir,prefix,depth))=pending.pop(){
  if depth>24{limited=true;continue}
  let children=match fs::read_dir(&dir){
   Ok(v)=>v,
   Err(e) if !prefix.is_empty()&&matches!(e.kind(),std::io::ErrorKind::PermissionDenied|std::io::ErrorKind::NotFound)=>{if unreadable.len()<128{unreadable.push(prefix.clone());}else{limited=true;}continue},
   Err(e)=>return Err(e.to_string())
  };
  for item in children{
   if entries.len()>=8192{limited=true;break}
   let item=match item{Ok(v)=>v,Err(e) if matches!(e.kind(),std::io::ErrorKind::PermissionDenied|std::io::ErrorKind::NotFound)=>{limited=true;continue},Err(e)=>return Err(e.to_string())};
   let kind=match item.file_type(){Ok(v)=>v,Err(e) if matches!(e.kind(),std::io::ErrorKind::PermissionDenied|std::io::ErrorKind::NotFound)=>{limited=true;continue},Err(e)=>return Err(e.to_string())};
   if kind.is_symlink()||(!kind.is_dir()&&!kind.is_file()){continue}
   let name=item.file_name().to_string_lossy().into_owned();
   if name.contains('/')||name.contains('\\')||name.chars().any(char::is_control){continue}
   let path=if prefix.is_empty(){name.clone()}else{format!("{prefix}/{name}")};
   let meta=match fs::symlink_metadata(item.path()){Ok(v)=>v,Err(e) if matches!(e.kind(),std::io::ErrorKind::PermissionDenied|std::io::ErrorKind::NotFound)=>{if unreadable.len()<128{unreadable.push(path.clone());}else{limited=true;}continue},Err(e)=>return Err(e.to_string())};
   if meta.file_type().is_symlink(){continue}
   #[cfg(target_os="windows")] {use std::os::windows::fs::MetadataExt;if meta.file_attributes()&0x400!=0{continue}}
   // The root's Windows system metadata is not user diagnostic content.
   if prefix.is_empty()&&kind.is_dir()&&name.eq_ignore_ascii_case("System Volume Information"){continue}
   let modified=meta.modified().ok().and_then(|t|t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d|d.as_millis().min(u64::MAX as u128) as u64);
   entries.push(UsbTreeEntry{path:path.clone(),directory:kind.is_dir(),bytes:if kind.is_dir(){0}else{meta.len()},modified});
   if kind.is_dir(){pending.push((item.path(),path,depth+1));}
  }
  if entries.len()>=8192{limited=true;break}
 }
 entries.sort_by(|a,b|a.path.cmp(&b.path));
 unreadable.sort();unreadable.dedup();
 let fingerprint=format!("{:x}",Sha256::digest(serde_json::to_vec(&(&entries,limited,&unreadable)).map_err(|e|e.to_string())?));
 Ok((entries,limited,fingerprint,unreadable))
}
const MAX_LOG_BYTES:u64=16*1024*1024;
fn log_path(root:&Path,relative:&str)->Result<PathBuf,String>{
 if relative.is_empty()||relative.len()>4096||relative.contains('\\')||relative.chars().any(char::is_control){return Err("Invalid USB log path".into())}
 let parts:Vec<_>=relative.split('/').collect();
 if parts.iter().any(|p|p.is_empty()||*p=="."||*p==".."||p.contains(':')||p.eq_ignore_ascii_case(".SPARK")||p.eq_ignore_ascii_case("SPARK-Inventory.json")||p.to_ascii_lowercase().starts_with("spark-txn-")||p.to_ascii_lowercase().starts_with("spark-edit-")){return Err("Invalid USB log path".into())}
 let name=parts.last().unwrap().to_ascii_lowercase();
 let rotated=name.rsplit_once(".log.").is_some_and(|(prefix,suffix)|!prefix.is_empty()&&!suffix.is_empty()&&suffix.len()<=6&&suffix.bytes().all(|b|b.is_ascii_digit()));
 if !(name.ends_with(".log")||name.ends_with(".txt")||name.ends_with(".json")||name.ends_with("_short")||name.ends_with("_long")||rotated){return Err("Unsupported text log type".into())}
 let mut path=root.to_path_buf();
 for (i,part) in parts.iter().enumerate(){
  path.push(part);let meta=fs::symlink_metadata(&path).map_err(|e|e.to_string())?;
  if meta.file_type().is_symlink(){return Err("USB log links are not supported".into())}
  #[cfg(target_os="windows")] {use std::os::windows::fs::MetadataExt;if meta.file_attributes()&0x400!=0{return Err("USB reparse points are not supported".into())}}
  if i+1<parts.len(){if !meta.is_dir(){return Err("Invalid log directory".into())}}else if !meta.is_file(){return Err("Not a regular log file".into())}
 }
 if !path.canonicalize().map_err(|e|e.to_string())?.starts_with(root.canonicalize().map_err(|e|e.to_string())?){return Err("Log outside USB root".into())}
 Ok(path)
}
fn read_log_bytes(id:&str,root:&str,relative:&str)->Result<Vec<u8>,String>{
 let v=select_volume(id,root)?;let guard=crate::destination::HeldDirectory::open(Path::new(&v.root))?;
 let path=log_path(guard.path(),relative)?;
 let mut bytes=Vec::new();fs::File::open(&path).map_err(|e|e.to_string())?.take(MAX_LOG_BYTES+1).read_to_end(&mut bytes).map_err(|e|e.to_string())?;
 if bytes.len() as u64>MAX_LOG_BYTES{return Err("Log exceeds 16 MiB viewing/export limit".into())}
 guard.check()?;if !same_volume(&v,&select_volume(id,root)?){return Err("USB changed during log read".into())}Ok(bytes)
}
#[tauri::command]
pub async fn read_usb_log(id:String,root:String,relative:String)->Result<String,String>{
 tauri::async_runtime::spawn_blocking(move||read_log_bytes(&id,&root,&relative).map(|b|String::from_utf8_lossy(&b).into_owned())).await.map_err(|e|e.to_string())?
}
#[tauri::command]
pub async fn export_usb_log(id:String,root:String,relative:String)->Result<bool,String>{
 tauri::async_runtime::spawn_blocking(move||{
  let bytes=read_log_bytes(&id,&root,&relative)?;
  let name=relative.rsplit('/').next().ok_or("Missing log filename")?;
  let Some(path)=rfd::FileDialog::new().set_file_name(name).save_file()else{return Ok(false)};
  // Export only to a user-selected new file outside the source USB.
  let parent=path.parent().ok_or("Missing export directory")?.canonicalize().map_err(|e|e.to_string())?;
  if parent.starts_with(Path::new(&root).canonicalize().map_err(|e|e.to_string())?){return Err("Select an export location outside the source USB".into())}
  use std::io::Write;let mut file=fs::OpenOptions::new().write(true).create_new(true).open(path).map_err(|e|e.to_string())?;
  file.write_all(&bytes).and_then(|_|file.sync_all()).map_err(|e|e.to_string())?;Ok(true)
 }).await.map_err(|e|e.to_string())?
}
const MAX_LOG_BUNDLE:u64=256*1024*1024;
fn bundle_log_paths(paths:&[String])->Result<(),String>{
 if paths.is_empty()||paths.len()>1024{return Err("Select between 1 and 1024 log files".into())}
 let mut seen=std::collections::HashSet::new();
 for path in paths{
  if path.is_empty()||path.len()>4096||path.contains('\\')||path.chars().any(char::is_control)||path.split('/').any(|p|p.is_empty()||p=="."||p==".."||p.contains(':')||p.to_ascii_lowercase().starts_with("spark-txn-")||p.to_ascii_lowercase().starts_with("spark-edit-")||p.eq_ignore_ascii_case("SPARK-Inventory.json")||p.eq_ignore_ascii_case(".SPARK")){return Err("Invalid diagnostic archive path".into())}
  if !seen.insert(path.to_lowercase()){return Err("Duplicate diagnostic archive path".into())}
 }
 Ok(())
}
fn write_log_bundle<W:std::io::Write+std::io::Seek>(writer:W,root:&Path,paths:&[String],mut check:impl FnMut()->Result<(),String>)->Result<W,String>{
 use std::io::Write;
 bundle_log_paths(paths)?;
 let mut zip=zip::ZipWriter::new(writer);let mut total=0u64;
 let mut ordered=paths.to_vec();ordered.sort();
 for relative in ordered{
  check()?;
  let path=log_path(root,&relative)?;
  let mut bytes=Vec::new();fs::File::open(&path).map_err(|e|e.to_string())?.take(MAX_LOG_BYTES+1).read_to_end(&mut bytes).map_err(|e|e.to_string())?;
  if bytes.len() as u64>MAX_LOG_BYTES{return Err(format!("Log exceeds 16 MiB limit: {relative}"))}
  total=total.checked_add(bytes.len() as u64).ok_or("Diagnostic size overflow")?;
  if total>MAX_LOG_BUNDLE{return Err("Diagnostic bundle exceeds 256 MiB uncompressed limit".into())}
  zip.start_file(relative,zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated)).map_err(|e|e.to_string())?;
  zip.write_all(&bytes).map_err(|e|e.to_string())?;check()?;
 }
 zip.finish().map_err(|e|e.to_string())
}
#[tauri::command]
pub async fn export_usb_logs(id:String,root:String,paths:Vec<String>)->Result<bool,String>{
 tauri::async_runtime::spawn_blocking(move||{
  bundle_log_paths(&paths)?;
  let volume=select_volume(&id,&root)?;
  let held=crate::destination::HeldDirectory::open(Path::new(&volume.root))?;
  let Some(path)=rfd::FileDialog::new().add_filter("ZIP archive",&["zip"]).set_file_name("SPARK-Diagnostics.zip").save_file()else{return Ok(false)};
  let parent=path.parent().ok_or("Missing export directory")?.canonicalize().map_err(|e|e.to_string())?;
  let output_dir=crate::destination::HeldDirectory::open(&parent)?;
  if output_dir.same_volume(&held){return Err("Select a location outside the source USB".into())}
  let filename=path.file_name().ok_or("Missing export filename")?;
  let destination=parent.join(filename);
  let mut temporary=tempfile::NamedTempFile::new_in(&parent).map_err(|e|e.to_string())?;
  let mut check=||{held.check()?;output_dir.check()?;Ok(())};
  write_log_bundle(temporary.as_file_mut(),held.path(),&paths,&mut check)?;
  temporary.as_file().sync_all().map_err(|e|e.to_string())?;
  check()?;if !same_volume(&volume,&select_volume(&id,&root)?){return Err("USB changed during diagnostic export".into())}
  temporary.persist_noclobber(destination).map_err(|e|e.to_string())?;Ok(true)
 }).await.map_err(|e|e.to_string())?
}
#[cfg(test)]
mod log_bundle_tests{
 use super::*;
 #[test]fn original_paths_and_bytes_survive(){
  let d=tempfile::tempdir().unwrap();fs::create_dir(d.path().join("NCPU_logs")).unwrap();
  let paths=vec!["NCPU_logs/NCPU_Session_1_Short.log".to_string(),"NCPU_logs/NCPU_Session_1_Long.log".to_string()];
  let content=b"[Status] ready\r\n\xff";
  for p in &paths{fs::write(d.path().join(p),content).unwrap();}
  let out=write_log_bundle(std::io::Cursor::new(Vec::new()),d.path(),&paths,||Ok(())).unwrap();
  let mut archive=zip::ZipArchive::new(out).unwrap();assert_eq!(archive.len(),2);
  for p in paths{let mut bytes=Vec::new();archive.by_name(&p).unwrap().read_to_end(&mut bytes).unwrap();assert_eq!(bytes,content);}
 }
 #[test]fn rotated_logs_and_internal_exclusion(){
  let d=tempfile::tempdir().unwrap();fs::write(d.path().join("hmgapi-log.log.1"),b"rotated").unwrap();fs::write(d.path().join("bad.log.exe"),b"bad").unwrap();fs::create_dir(d.path().join(".SPARK")).unwrap();fs::write(d.path().join(".SPARK/receipt.log"),b"private").unwrap();
  assert!(log_path(d.path(),"hmgapi-log.log.1").is_ok());assert!(log_path(d.path(),"bad.log.exe").is_err());assert!(log_path(d.path(),".SPARK/receipt.log").is_err());
 }
 #[test]fn rejects_unsafe_and_duplicate_paths(){
  for p in ["../file.log","/file.log","x/../file.log","SPARK-TXN-123/a.log","x\\a.log"]{assert!(bundle_log_paths(&[p.into()]).is_err());}
  assert!(bundle_log_paths(&["a.log".into(),"A.log".into()]).is_err());
 }
}
#[tauri::command]
pub async fn open_usb_folder(id:String,root:String,relative:String)->Result<(),String>{
 tauri::async_runtime::spawn_blocking(move||{
  let volume=select_volume(&id,&root)?;
  let base=crate::destination::HeldDirectory::open(Path::new(&volume.root))?;
  let mut path=base.path().to_path_buf();
  if !relative.is_empty(){
   if relative.len()>4096||relative.contains('\\')||relative.chars().any(char::is_control){return Err("Invalid USB folder".into())}
   for part in relative.split('/'){
    if part.is_empty()||part=="."||part==".."||part.contains(':'){return Err("Invalid USB folder".into())}
    path.push(part);
    let held=crate::destination::HeldDirectory::open(&path)?;
    if !base.same_volume(&held){return Err("Folder crosses USB volume boundary".into())}
   }
  }
  let held=crate::destination::HeldDirectory::open(&path)?;base.check()?;held.check()?;
  if !base.same_volume(&held)||!same_volume(&volume,&select_volume(&id,&root)?){return Err("USB changed before opening folder".into())}
  #[cfg(windows)]{Command::new("explorer.exe").arg(held.path()).spawn().map_err(|e|e.to_string())?;Ok(())}
  #[cfg(target_os="linux")]{Command::new("xdg-open").arg(held.path()).spawn().map_err(|e|e.to_string())?;Ok(())}
  #[cfg(not(any(windows,target_os="linux")))]{Err("Unsupported platform".into())}
 }).await.map_err(|e|e.to_string())?
}
#[tauri::command]
pub async fn inspect_usb_tree(id:String,root:String)->Result<UsbTree,String>{
 tauri::async_runtime::spawn_blocking(move||{
  let volume=select_volume(&id,&root)?;
  let held=crate::destination::HeldDirectory::open(Path::new(&volume.root))?;
  let (entries,limited,fingerprint,unreadable)=tree_snapshot(held.path())?;held.check()?;
  let current=select_volume(&id,&root)?;
  if !same_volume(&volume,&current){return Err("Volume changed during directory scan".into())}
  Ok(UsbTree{volume:current,entries,limited,fingerprint,unreadable})
 }).await.map_err(|e|e.to_string())?
}
#[tauri::command]
pub async fn list_usb_volumes()->Result<Vec<Volume>,String>{
 tauri::async_runtime::spawn_blocking(discover).await.map_err(|e|e.to_string())?
}
// A separate metadata-edit receipt preserves exact old/new bytes. Pending
// receipts block subsequent writes until manually reviewed, never auto-adopted.
fn pending_edit(root:&Path)->Result<bool,String>{
 let held=crate::destination::HeldDirectory::open(root)?;
 for path in crate::inventory_route::stages(&held)?{
  let name=path.file_name().unwrap_or_default().to_string_lossy();
  if name.to_ascii_lowercase().starts_with("spark-edit-"){crate::publication::directory(&path)?;
   // Completion is a fixed marker; unknown/malformed receipts block edits.
   let done=path.join("complete");
   if crate::publication::observe(&done,&edit_digest(b"SPARK metadata edit complete\n"),b"SPARK metadata edit complete\n".len() as u64)!=crate::transaction::Observed::Exact{return Ok(true)}
  }
 }Ok(false)
}
fn edit_digest(bytes:&[u8])->String{use sha2::{Digest,Sha256};format!("{:x}",Sha256::digest(bytes))}
#[derive(serde::Serialize,serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct EditReceipt{volume_id:String,root:String,capacity:u64,operation:String,targets:Vec<crate::transaction_journal::FileIntent>,prior:Option<Vec<u8>>,next:Vec<u8>}
fn create_edit_stage(d:&crate::destination::Destination,recovery:&crate::recovery_store::AppRecovery,seed:&str,receipt:&EditReceipt)->Result<crate::destination::HeldDirectory,String>{
 let nonce=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e|e.to_string())?.as_nanos();
 let name=format!("SPARK-EDIT-{}",edit_digest(format!("{seed}:{nonce}").as_bytes()));
 let bytes=serde_json::to_vec(receipt).map_err(|e|e.to_string())?;
 recovery.save_edit_under_lock(&name,&bytes)?;
 crate::inventory_route::create_stage(d.root(),&name)
}
// Run only under existing mutation exclusion, after independently selecting
// the volume. Passive discovery remains read-only. Historical stages with
// missing receipts or unexpected contents are preserved.
fn cleanup_historical_stages(recovery:&crate::recovery_store::AppRecovery,d:&crate::destination::Destination,v:&Volume)->Result<(),String>{
 for path in crate::inventory_route::stages(d.root())?{
  let name=path.file_name().and_then(|n|n.to_str()).ok_or("Invalid stage name")?;
  if let Some(id)=name.strip_prefix("SPARK-TXN-"){
   let result=(||->Result<(),String>{
    let Some(stored)=recovery.completed_record_under_lock(id)? else{return Ok(())};
    if stored.intent.volume_id!=v.id||stored.intent.root!=v.root||stored.intent.capacity!=v.capacity{return Err("Historical completion belongs to another volume".into())}
    if crate::owned_stage::OwnedStage::cleanup_historical(d,&stored)?{return Ok(())}
    if path.parent()==Some(d.root().path())&&crate::inventory_route::inspect(d.root())?==crate::inventory_route::Layout::Managed{
     let stage=crate::owned_stage::OwnedStage::reopen(d,&stored)?;
     stage.review_entries(&stored)?;
     // Release the OwnedStage handle before obtaining the relocation handle.
     drop(stage);
     let stage=crate::destination::HeldDirectory::open(&path)?;
     crate::inventory_route::relocate_verified_stage(d.root(),stage)?;
    }
    Ok(())
   })();
   if let Err(e)=result{eprintln!("[Warning] Historical install stage preserved: {e}");}
  }else if name.starts_with("SPARK-EDIT-")&&recovery.has_edit_receipt(name)?{
   let result=(||->Result<(),String>{
    let bytes=recovery.load_edit_under_lock(name)?;
    let receipt:EditReceipt=serde_json::from_slice(&bytes).map_err(|e|e.to_string())?;
    if receipt.volume_id!=v.id||receipt.root!=v.root||receipt.capacity!=v.capacity{return Err("Historical edit belongs to another volume".into())}
    if !recovery.edit_cleanup_authorized(name,&bytes)?{return Ok(())}
    let stage=crate::destination::HeldDirectory::open(&path)?;
    if fs::read_dir(stage.path()).map_err(|e|e.to_string())?.next().is_none(){
     crate::inventory_route::remove_empty_stage(d.root(),stage)?;
     recovery.finish_edit_cleanup(name,&bytes)?;
    }else{
     remove_compacted_edit(d,stage,recovery,&receipt)?;
    }
    Ok(())
   })();
   if let Err(e)=result{eprintln!("[Warning] Historical edit stage preserved: {e}");}
  }
 }
 Ok(())
}
fn require_editable_usb(recovery:&crate::recovery_store::AppRecovery,d:&crate::destination::Destination)->Result<(),String>{
 crate::usb_layout::require_readable_layout(d.root())?;
 if pending_edit(d.root().path())?{return Err("Pending USB metadata edit requires review".into())}
 for path in crate::inventory_route::stages(d.root())?{
  let name=path.file_name().unwrap_or_default().to_string_lossy();
  if name.to_ascii_lowercase().starts_with("spark-txn-"){
   let rid=name.strip_prefix("SPARK-TXN-").ok_or("Unexpected transaction name")?;
   if !recovery.completed_under_lock(rid)?{return Err("Interrupted installation requires review before editing packages".into())}
  }
 }Ok(())
}
fn complete_edit(stage:&crate::destination::HeldDirectory,guard:&mut impl FnMut()->Result<(),String>)->Result<(),String>{
 let marker=b"SPARK metadata edit complete\n";
 crate::publication::relative_create(stage,"complete",marker,&edit_digest(marker),guard)
}
// Compact only files whose exact bytes are authorized by the local receipt.
 // Retain the completion marker as durable history; do not recursively remove anything.
fn compact_edit(d:&crate::destination::Destination,stage:&crate::destination::HeldDirectory,recovery:&crate::recovery_store::AppRecovery,receipt:&EditReceipt,execute:bool)->Result<(),String>{
 use crate::{publication as p,transaction::Observed};
 let name=stage.path().file_name().and_then(|x|x.to_str()).ok_or("Invalid edit stage name")?;
 let bytes=recovery.load_edit_under_lock(name)?;
 if serde_json::to_vec(receipt).map_err(|e|e.to_string())?!=bytes{return Err("Local edit receipt changed".into())}
 let marker=b"SPARK metadata edit complete\n";
 let mut guard=||{d.check()?;stage.check()?;p::relative_verify(stage,"complete",&edit_digest(marker),marker.len() as u64)};
 guard()?;
 let inventory=usb_inventory::read_exact(d.root().path())?;
 let committed=inventory.as_deref()==Some(receipt.next.as_slice());
 let restored=inventory==receipt.prior;
 if !committed&&!restored{return Err("Inventory no longer matches completed edit; evidence retained".into())}
 let updates=d.updates().ok_or("Missing updates directory")?;
 let mut candidates=Vec::<(String,String,u64)>::new();
 for (i,e) in receipt.targets.iter().enumerate(){
  let retired=format!("retired-{i:03}.package");
  let observed=p::observe(&stage.path().join(&retired),&e.sha256,e.bytes);
  let original=p::observe(&updates.path().join(&e.filename),&e.sha256,e.bytes);
  if receipt.operation=="delete"&&committed{
   if original!=Observed::Missing||!matches!(observed,Observed::Missing|Observed::Exact){return Err("Completed delete target changed; evidence retained".into())}
   if observed==Observed::Exact{candidates.push((retired,e.sha256.clone(),e.bytes));}
  }else if original!=Observed::Exact||observed!=Observed::Missing{return Err("Restored or locked target changed; evidence retained".into())}
 }
 let mut metadata=vec![("inventory.part",receipt.next.as_slice()),("inventory.proposed",receipt.next.as_slice())];
 if let Some(old)=&receipt.prior{metadata.push(("inventory.previous",old));metadata.push(("inventory.original",old));}
 for (file,data) in metadata{let hash=edit_digest(data);match p::observe(&stage.path().join(file),&hash,data.len() as u64){Observed::Missing=>{},Observed::Exact=>candidates.push((file.into(),hash,data.len() as u64)),_=>return Err("Edit metadata changed; evidence retained".into())}}
 // Historical delete intent is reconstructible from the exact local receipt.
 // Unknown files are never deleted or silently ignored.
 if receipt.operation=="delete"{
  let prior=receipt.prior.as_ref().ok_or("Missing original deletion inventory")?;
  let intent=serde_json::to_vec(&serde_json::json!({"operation":"delete-batch","volume":receipt.volume_id,"targets":receipt.targets,"previous":edit_digest(prior),"next":edit_digest(&receipt.next)})).map_err(|e|e.to_string())?;
  let hash=edit_digest(&intent);
  match p::observe(&stage.path().join("edit.json"),&hash,intent.len() as u64){Observed::Missing=>{},Observed::Exact=>candidates.push(("edit.json".into(),hash,intent.len() as u64)),_=>return Err("Historical deletion intent differs; preserved".into())}
 }
 for entry in fs::read_dir(stage.path()).map_err(|e|e.to_string())?{
  let entry=entry.map_err(|e|e.to_string())?;let n=entry.file_name();
  if n!="complete"&&!candidates.iter().any(|(file,_,_)|n.to_str()==Some(file.as_str())){return Err("Unexpected edit stage content; preserved".into())}
 }
 if !execute{return Ok(())}
 for (file,hash,size) in candidates{p::relative_remove_verified(stage,&file,&hash,size,&mut guard)?;}
 recovery.authorize_edit_cleanup(name,&bytes)
}
// Consumes the held stage so Windows can acquire a DELETE handle only
// after its no-delete-share directory handle has been released.
fn remove_compacted_edit(d:&crate::destination::Destination,stage:crate::destination::HeldDirectory,recovery:&crate::recovery_store::AppRecovery,receipt:&EditReceipt)->Result<(),String>{
 let name=stage.path().file_name().and_then(|n|n.to_str()).ok_or("Invalid edit stage name")?.to_owned();
 let bytes=serde_json::to_vec(receipt).map_err(|e|e.to_string())?;
 if !recovery.edit_cleanup_authorized(&name,&bytes)?{return Err("Missing edit cleanup permit".into())}
 for e in fs::read_dir(stage.path()).map_err(|e|e.to_string())?{if e.map_err(|e|e.to_string())?.file_name()!="complete"{return Err("Edit stage not compacted; preserved".into())}}
 let marker=b"SPARK metadata edit complete\n";
 crate::publication::relative_remove_verified(&stage,"complete",&edit_digest(marker),marker.len() as u64,&mut ||d.check())?;
 crate::inventory_route::remove_empty_stage(d.root(),stage)?;
 recovery.finish_edit_cleanup(&name,&bytes)
}
fn commit_edit_inventory(d:&crate::destination::Destination,stage:&crate::destination::HeldDirectory,prior:Option<&[u8]>,next:&[u8],guard:&mut impl FnMut()->Result<(),String>)->Result<(),String>{
 let route=crate::inventory_route::InventoryRoute::open(d.root())?;
 let mut checked=||{guard()?;route.check()};let guard=&mut checked;
 let current=route.current()?;
 if usb_inventory::read_exact(d.root().path())?.as_deref()!=prior{return Err("Inventory changed before edit; preserve receipt".into())}
 let next_hash=edit_digest(next);
 crate::publication::relative_create(stage,"inventory.part",next,&next_hash,guard)?;
 if let Some(old)=prior{
  let name=current.as_ref().and_then(|p|p.file_name()).and_then(|n|n.to_str()).ok_or("Original inventory missing")?;
  crate::publication::relative_publish(route.dir(),name,stage,"inventory.previous",&edit_digest(old),old.len() as u64,guard)?;
 }else if route.current()?.is_some(){return Err("Inventory appeared during edit".into())}
 crate::publication::relative_publish(stage,"inventory.part",route.dir(),route.filename(),&next_hash,next.len() as u64,guard)?;
 if usb_inventory::read_exact(d.root().path())?.as_deref()!=Some(next){return Err("Inventory edit readback failed; receipt preserved".into())}
 Ok(())
}
// A lock edit affects one exact archive and its inventory record only.
// Inspect the named file via the held updates directory; do not read unrelated ZIPs.
fn inspect_lock_target(updates:&crate::destination::HeldDirectory,filename:&str,sha256:&str)->Result<(crate::archive::Candidate,u64,fs::File),String>{
 if !filename.to_ascii_lowercase().ends_with(".zip"){return Err("Lock target is not a package ZIP".into())}
 let (bytes,held)=crate::publication::relative_read_bounded(updates,filename,crate::limits::PACKAGE)?;
 let size=bytes.len() as u64;
 let inspected=crate::archive::inspect(&bytes)?;
 let mut candidates=inspected.candidates;
 if candidates.len()!=1||candidates[0].path!="(archive root)"||candidates[0].sha256!=sha256{return Err("Package changed or not recognized".into())}
 Ok((candidates.pop().unwrap(),size,held))
}
#[tauri::command]
pub async fn set_usb_package_lock(recovery:tauri::State<'_,std::sync::Arc<crate::recovery_store::AppRecovery>>,session:tauri::State<'_,std::sync::Arc<InstallSession>>,id:String,root:String,filename:String,sha256:String,locked:bool,confirmed:bool)->Result<(),String>{
 if !confirmed{return Err("Explicit USB write confirmation required".into())}
 let recovery=recovery.inner().clone();let session=session.inner().clone();
 tauri::async_runtime::spawn_blocking(move||{
  let v=select_volume(&id,&root)?;let d=crate::destination::Destination::open(Path::new(&v.root))?;
  let _session=session.0.lock().map_err(|_|"Installation session unavailable")?;
  if _session.status.running{return Err("Installation in progress".into())}
  recovery.with_exclusive(d.root(),||{
   cleanup_historical_stages(&recovery,&d,&v)?;
   require_editable_usb(&recovery,&d)?;
   let prior=usb_inventory::read_exact(d.root().path())?;
   let updates=d.updates().ok_or("Missing updates directory")?;
   let (c,bytes,held_target)=inspect_lock_target(updates,&filename,&sha256)?;
   let next=usb_inventory::change_lock(prior.as_deref(),&filename,&c,locked)?;
   if prior.as_deref()==Some(next.as_slice()){return Ok(())}
   if crate::usb_layout::ensure_managed(d.root())?{cleanup_historical_stages(&recovery,&d,&v)?;}
   let receipt=EditReceipt{volume_id:v.id.clone(),root:v.root.clone(),capacity:v.capacity,operation:"lock".into(),targets:vec![crate::transaction_journal::FileIntent{filename:filename.clone(),sha256:sha256.clone(),bytes,package_id:c.id.clone(),version:c.version.clone(),locked}],prior:prior.clone(),next:next.clone()};
   let stage=create_edit_stage(&d,&recovery,&format!("{}:{}:{}:{}",v.id,filename,sha256,edit_digest(&next)),&receipt)?;
   // Windows relative_open grants read sharing only: keeping this exact
   // verified file open denies concurrent write/delete for the whole edit.
   // Linux cannot promise mandatory exclusion, so keep its repeated checks.
   let mut guard=||{
    d.check()?;stage.check()?;updates.check()?;
    #[cfg(windows)]{
     if held_target.metadata().map_err(|e|e.to_string())?.len()!=bytes{return Err("Held lock target changed".into())}
     Ok(())
    }
    #[cfg(not(windows))]{crate::publication::relative_verify(updates,&filename,&sha256,bytes)}
   };
   commit_edit_inventory(&d,&stage,prior.as_deref(),&next,&mut guard)?;
   complete_edit(&stage,&mut guard)?;
   drop(held_target);
   if let Err(e)=compact_edit(&d,&stage,&recovery,&receipt,true).and_then(|_|remove_compacted_edit(&d,stage,&recovery,&receipt)){eprintln!("[Warning] Completed lock receipt retained: {e}");}
   Ok(())
  })
 }).await.map_err(|e|e.to_string())?
}
// Move only the exact unlocked ZIP to a non-installable staging name.
// Keep original bytes until the updated inventory is verified.
#[derive(Clone,serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DeleteTarget{filename:String,sha256:String}
#[tauri::command]
pub async fn delete_usb_package(recovery:tauri::State<'_,std::sync::Arc<crate::recovery_store::AppRecovery>>,session:tauri::State<'_,std::sync::Arc<InstallSession>>,id:String,root:String,filename:String,sha256:String,confirmed:bool)->Result<(),String>{
 delete_packages(recovery.inner().clone(),session.inner().clone(),id,root,vec![DeleteTarget{filename,sha256}],confirmed).await
}
#[tauri::command]
pub async fn delete_usb_packages(recovery:tauri::State<'_,std::sync::Arc<crate::recovery_store::AppRecovery>>,session:tauri::State<'_,std::sync::Arc<InstallSession>>,id:String,root:String,targets:Vec<DeleteTarget>,confirmed:bool)->Result<(),String>{
 delete_packages(recovery.inner().clone(),session.inner().clone(),id,root,targets,confirmed).await
}
async fn delete_packages(recovery:std::sync::Arc<crate::recovery_store::AppRecovery>,session:std::sync::Arc<InstallSession>,id:String,root:String,targets:Vec<DeleteTarget>,confirmed:bool)->Result<(),String>{
 if !confirmed{return Err("Explicit USB write confirmation required".into())}
 if targets.is_empty()||targets.len()>crate::limits::PACKAGES{return Err("Select between 1 and 256 packages".into())}
 tauri::async_runtime::spawn_blocking(move||{
  let v=select_volume(&id,&root)?;let d=crate::destination::Destination::open(Path::new(&v.root))?;
  let state=session.0.lock().map_err(|_|"Installation session unavailable")?;
  if state.status.running{return Err("Installation in progress".into())}
  recovery.with_exclusive(d.root(),||{
   cleanup_historical_stages(&recovery,&d,&v)?;
   require_editable_usb(&recovery,&d)?;
   let prior=usb_inventory::read_exact(d.root().path())?.ok_or("Package lock state is unknown; explicitly unlock before deletion")?;
   let (rows,warnings)=scan(d.root().path())?;
   if warnings.iter().any(|w|w.contains("limited"))||rows.iter().any(|r|r.warning.as_deref().is_some_and(|w|w.contains("budget")||w.contains("changed"))){return Err("Incomplete inventory".into())}
   let updates=d.updates().ok_or("Missing updates directory")?;
   let mut next=prior.clone();let mut reviewed=Vec::new();let mut names=std::collections::HashSet::new();
   // Validate the ENTIRE selection before moving any archive.
   for target in &targets{
    if !names.insert(target.filename.to_ascii_lowercase()){return Err("Duplicate deletion target".into())}
    let row=rows.iter().find(|r|r.filename==target.filename&&r.package.as_ref().is_some_and(|p|p.sha256==target.sha256)).ok_or("Package changed or not recognized")?;
    let c=row.package.as_ref().unwrap();
    next=usb_inventory::remove_unlocked(&next,&row.filename,c)?;
    crate::publication::relative_verify(updates,&row.filename,&c.sha256,row.bytes)?;
    reviewed.push(crate::transaction_journal::FileIntent{filename:row.filename.clone(),sha256:c.sha256.clone(),bytes:row.bytes,package_id:c.id.clone(),version:c.version.clone(),locked:false});
   }
   if !same_volume(&v,&select_volume(&id,&root)?){return Err("USB changed before deletion".into())}
   if usb_inventory::read_exact(d.root().path())?.as_deref()!=Some(prior.as_slice()){return Err("Inventory changed before deletion".into())}
   if crate::usb_layout::ensure_managed(d.root())?{cleanup_historical_stages(&recovery,&d,&v)?;}
   let receipt=EditReceipt{volume_id:v.id.clone(),root:v.root.clone(),capacity:v.capacity,operation:"delete".into(),targets:reviewed.clone(),prior:Some(prior.clone()),next:next.clone()};
   let stage=create_edit_stage(&d,&recovery,&format!("delete:{}:{}",v.id,edit_digest(&next)),&receipt)?;
   let intent=serde_json::to_vec(&serde_json::json!({"operation":"delete-batch","volume":v.id,"targets":reviewed,"previous":edit_digest(&prior),"next":edit_digest(&next)})).map_err(|e|e.to_string())?;
   let mut guard=||{d.check()?;stage.check()};
   crate::publication::relative_create(&stage,"edit.json",&intent,&edit_digest(&intent),&mut guard)?;
   crate::publication::relative_create(&stage,"inventory.original",&prior,&edit_digest(&prior),&mut guard)?;
   crate::publication::relative_create(&stage,"inventory.proposed",&next,&edit_digest(&next),&mut guard)?;
   for (i,e) in reviewed.iter().enumerate(){
    crate::publication::relative_publish(updates,&e.filename,&stage,&format!("retired-{i:03}.package"),&e.sha256,e.bytes,&mut guard)?;
   }
   let mut inventory_guard=||{d.check()?;stage.check()?;for (i,e) in reviewed.iter().enumerate(){crate::publication::relative_verify(&stage,&format!("retired-{i:03}.package"),&e.sha256,e.bytes)?;}Ok(())};
   commit_edit_inventory(&d,&stage,Some(&prior),&next,&mut inventory_guard)?;
   complete_edit(&stage,&mut inventory_guard)?;
   if let Err(e)=compact_edit(&d,&stage,&recovery,&receipt,true).and_then(|_|remove_compacted_edit(&d,stage,&recovery,&receipt)){eprintln!("[Warning] Completed deletion receipt retained: {e}");}
   Ok(())
  })
 }).await.map_err(|e|e.to_string())?
}
// Recover by rolling back an unfinished edit when the original inventory
// is still present (or its exact backup is present). If next is committed,
// verify all effects and finalize. Never execute a new deletion from a receipt.
fn recover_edit(d:&crate::destination::Destination,v:&Volume,recovery:&crate::recovery_store::AppRecovery,name:&str,execute:bool,expected_action:Option<&str>)->Result<String,String>{
 crate::inventory_route::InventoryRoute::open(d.root())?.check()?;
 use crate::{publication as p,transaction::Observed};
 let bytes=recovery.load_edit_under_lock(name)?;
 let receipt:EditReceipt=serde_json::from_slice(&bytes).map_err(|e|e.to_string())?;
 if receipt.volume_id!=v.id||receipt.root!=v.root||receipt.capacity!=v.capacity||receipt.targets.is_empty()||receipt.targets.len()>crate::limits::PACKAGES||!["lock","delete"].contains(&receipt.operation.as_str()){return Err("Edit receipt does not match this USB".into())}
 let path=crate::inventory_route::stage_path(d.root(),name)?.ok_or("Missing edit stage")?;
 let stage=crate::destination::HeldDirectory::open(&path)?;
 if !d.root().same_volume(&stage){return Err("Edit stage crosses volume boundary".into())}
 if recovery.edit_cleanup_authorized(name,&bytes)?&&fs::read_dir(stage.path()).map_err(|e|e.to_string())?.next().is_none(){
  let action="Remove verified empty completed edit";
  if !execute{return Ok(action.into())}
  if expected_action!=Some(action){return Err("Recovery action changed since review".into())}
  crate::inventory_route::remove_empty_stage(d.root(),stage)?;
  recovery.finish_edit_cleanup(name,&bytes)?;
  return Ok("Completed edit cleanup verified".into())
 }
 let updates=d.updates().ok_or("Missing updates directory")?;
 let next_hash=edit_digest(&receipt.next);usb_inventory::parse(&receipt.next)?;
 if let Some(old)=&receipt.prior{usb_inventory::parse(old)?;}
 let route=crate::inventory_route::InventoryRoute::open(d.root())?;
 let current=route.current()?;
 let next_present=current.as_ref().is_some_and(|x|p::observe(x,&next_hash,receipt.next.len() as u64)==Observed::Exact);
 let prior_present=match &receipt.prior{Some(old)=>current.as_ref().is_some_and(|x|p::observe(x,&edit_digest(old),old.len() as u64)==Observed::Exact),None=>current.is_none()};
 let backup=match &receipt.prior{Some(old)=>p::observe(&stage.path().join("inventory.previous"),&edit_digest(old),old.len() as u64),None=>Observed::Missing};
 if matches!(backup,Observed::Different|Observed::Unreadable)||!(next_present||prior_present||current.is_none()&&backup==Observed::Exact){return Err("Inventory differs from approved edit; preserve for review".into())}
 let pending=p::observe(&stage.path().join("inventory.part"),&next_hash,receipt.next.len() as u64);
 if matches!(pending,Observed::Different|Observed::Unreadable){return Err("Partial inventory differs; manual review required".into())}
 let marker=b"SPARK metadata edit complete\n";
 let completion=p::observe(&stage.path().join("complete"),&edit_digest(marker),marker.len() as u64);
 if completion==Observed::Exact{
  if execute&&expected_action!=Some("Remove verified temporary files from a completed edit"){return Err("Recovery action changed since review".into())}
  compact_edit(d,&stage,recovery,&receipt,execute)?;
  if execute{remove_compacted_edit(d,stage,recovery,&receipt)?;}
  return Ok(if execute{"Completed edit cleanup verified"}else{"Remove verified temporary files from a completed edit"}.into())
 }
 if completion!=Observed::Missing{return Err("Edit completion marker is damaged".into())}
 let mut guard=||{d.check()?;stage.check()?;route.check()};
 for (i,e) in receipt.targets.iter().enumerate(){
  let original=p::observe(&updates.path().join(&e.filename),&e.sha256,e.bytes);
  let retired=p::observe(&stage.path().join(format!("retired-{i:03}.package")),&e.sha256,e.bytes);
  if receipt.operation=="lock"{if original!=Observed::Exact||retired!=Observed::Missing{return Err("Lock target changed".into())}}
  else if next_present{if original!=Observed::Missing||retired!=Observed::Exact{return Err("Committed deletion target differs".into())}}
  else if !matches!((original,retired),(Observed::Exact,Observed::Missing)|(Observed::Missing,Observed::Exact)){return Err("Deletion target ambiguous; preserve for review".into())}
 }
 let action=if next_present{"Finalize verified edit"}else{"Restore original packages and inventory"};
 if !execute{return Ok(action.into())}
 if expected_action!=Some(action){return Err("Recovery action changed since review; review again".into())}
 if !next_present{
  if receipt.operation=="delete"{for (i,e) in receipt.targets.iter().enumerate(){let name=format!("retired-{i:03}.package");if p::observe(&stage.path().join(&name),&e.sha256,e.bytes)==Observed::Exact{p::relative_publish(&stage,&name,updates,&e.filename,&e.sha256,e.bytes,&mut guard)?;}}}
  if !prior_present{let old=receipt.prior.as_ref().ok_or("Missing original inventory")?;p::relative_publish(&stage,"inventory.previous",route.dir(),route.filename(),&edit_digest(old),old.len() as u64,&mut guard)?;}
  if usb_inventory::read_exact(d.root().path())?!=receipt.prior{return Err("Restored inventory differs".into())}
 }else{route.verify(&next_hash,receipt.next.len() as u64)?;}
 complete_edit(&stage,&mut guard)?;
 if let Err(e)=compact_edit(d,&stage,recovery,&receipt,true).and_then(|_|remove_compacted_edit(d,stage,recovery,&receipt)){eprintln!("[Warning] Completed recovered edit retained: {e}");}
 Ok(if next_present{"Edit finalized"}else{"Original packages restored"}.into())
}
#[tauri::command]
pub async fn recover_usb_edit(recovery:tauri::State<'_,std::sync::Arc<crate::recovery_store::AppRecovery>>,session:tauri::State<'_,std::sync::Arc<InstallSession>>,id:String,root:String,name:String,confirmed:bool,expected_action:Option<String>)->Result<String,String>{
 let recovery=recovery.inner().clone();let session=session.inner().clone();
 tauri::async_runtime::spawn_blocking(move||{
  let v=select_volume(&id,&root)?;let d=crate::destination::Destination::open(Path::new(&v.root))?;
  let state=session.0.lock().map_err(|_|"Installation session unavailable")?;
  if state.status.running{return Err("Installation in progress".into())}
  recovery.with_exclusive(d.root(),||recover_edit(&d,&v,&recovery,&name,confirmed,expected_action.as_deref()))
 }).await.map_err(|e|e.to_string())?
}
#[derive(Serialize)]
pub struct UsbMetadata{volume:Volume,metadata:usb_inventory::MetadataStatus}
// Read-only portable metadata refresh. Cached package identities remain UI hints;
// every native mutation still validates the actual destination and target bytes.
#[tauri::command]
pub async fn inspect_usb_metadata(id:String,root:String)->Result<UsbMetadata,String>{
 tauri::async_runtime::spawn_blocking(move||{
  let volume=select_volume(&id,&root)?;
  let held=crate::destination::HeldDirectory::open(Path::new(&volume.root))?;
  let metadata=usb_inventory::read(held.path());
  held.check()?;
  let current=select_volume(&id,&root)?;
  if !same_volume(&volume,&current){return Err("Volume changed during metadata scan".into())}
  Ok(UsbMetadata{volume:current,metadata})
 }).await.map_err(|e|e.to_string())?
}
#[tauri::command]
pub async fn inspect_usb_volume(id:String,root:String)->Result<Inventory,String>{
 tauri::async_runtime::spawn_blocking(move||{
  let volume=select_volume(&id,&root)?;
  let root_path=Path::new(&volume.root);
  let metadata=usb_inventory::read(root_path);
  let (mut entries,warnings)=scan(root_path)?;
  for e in &mut entries{e.association=Some(usb_inventory::associate(&metadata,&e.filename,e.package.as_ref()));}
  let current=select_volume(&id,&root)?;
  if !same_volume(&current,&volume){return Err("Volume changed during scan".into())}
  Ok(Inventory{volume:current,entries,warnings,metadata})
 }).await.map_err(|e|e.to_string())?
}
#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn managed_edit_commit_preserves_exact_backup(){
  let t=tempfile::tempdir().unwrap();let d=crate::destination::Destination::open(t.path()).unwrap();
  let layout=crate::usb_layout::initialize(d.root()).unwrap();
  let old=br#"{"schemaVersion":1,"builds":[]}"#;
  let next=br#"{"schemaVersion":1,"builds":[{"filename":"a.zip","id":"a","version":"1","sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","locked":true}]}"#;
  fs::write(layout.inventory_dir().path().join(crate::usb_layout::INVENTORY),old).unwrap();
  let stage=layout.transactions_dir().create_child("fixture").unwrap();
  commit_edit_inventory(&d,&stage,Some(old),next,&mut ||d.check()).unwrap();
  assert_eq!(usb_inventory::read_exact(d.root().path()).unwrap().as_deref(),Some(next.as_slice()));
  assert_eq!(fs::read(stage.path().join("inventory.previous")).unwrap(),old);
  assert!(!d.root().path().join(usb_inventory::FILENAME).exists());
 }
 #[test]fn usb_log_paths_are_bounded_and_relative(){
  let d=tempfile::tempdir().unwrap();let p=d.path().join("NCPU_logs");fs::create_dir(&p).unwrap();fs::write(p.join("NCPU_Session_1_Short"),b"test").unwrap();
  assert!(log_path(d.path(),"NCPU_logs/NCPU_Session_1_Short").is_ok());
  for bad in ["../outside.txt","/outside.txt","C:/outside.txt","NCPU_logs/../outside.txt","NCPU_logs//a.txt","NCPU_logs/a.zip"]{assert!(log_path(d.path(),bad).is_err());}
 }
 #[test]fn bounded_test_delay(){assert_eq!(test_delay_ms(None),0);assert_eq!(test_delay_ms(Some("invalid")),0);assert_eq!(test_delay_ms(Some("3000")),3000);assert_eq!(test_delay_ms(Some("999999")),10000);}
 #[test]fn discovery_selection_rejects_ambiguous_and_changed_mounts(){
  let a=Volume{id:"a".into(),root:"F:\\".into(),label:"USB".into(),filesystem:"exFAT".into(),capacity:100,free:50};
  assert_eq!(select_discovered_volume(&[a.clone()],"a",&a.root).unwrap(),a);
  assert!(select_discovered_volume(&[],"a",&a.root).is_err());
  assert!(select_discovered_volume(&[a.clone(),a.clone()],"a",&a.root).is_err());
  let mut b=a.clone();b.id="b".into();b.root="f:\\".into();
  assert!(select_discovered_volume(&[a.clone(),b],"a",&a.root).is_err());
  assert!(select_discovered_volume(&[a.clone()],"a","G:\\").is_err());
  let mut b=a.clone();b.filesystem="NTFS".into();
  assert!(select_discovered_volume(&[b],"a",&a.root).is_err());
 }
 #[test]fn volume_identity(){let a=Volume{id:"a".into(),root:"/mnt/usb".into(),label:"USB".into(),filesystem:"exFAT".into(),capacity:100,free:50};let mut b=a.clone();b.free=20;assert!(same_volume(&a,&b));b.id="b".into();assert!(!same_volume(&a,&b));}
 #[test]fn snapshot_detects_change(){let d=tempfile::tempdir().unwrap();let p=d.path().join("HMGAPI/updates");fs::create_dir_all(&p).unwrap();let (a,w)=scan(d.path()).unwrap();let m=usb_inventory::read(d.path());let old=destination_snapshot(&a,&w,&m).unwrap();fs::write(p.join("unrelated.txt"),b"x").unwrap();let (b,w)=scan(d.path()).unwrap();assert_ne!(old,destination_snapshot(&b,&w,&m).unwrap());}
 #[test]fn tree_detects_external_changes(){let d=tempfile::tempdir().unwrap();let (_,_,a,_)=tree_snapshot(d.path()).unwrap();fs::create_dir(d.path().join("NCPU_logs")).unwrap();fs::write(d.path().join("NCPU_logs/session.txt"),b"log").unwrap();let (rows,limited,b,_)=tree_snapshot(d.path()).unwrap();assert!(!limited);assert_ne!(a,b);assert!(rows.iter().any(|r|r.path=="NCPU_logs/session.txt"&&!r.directory&&r.bytes==3));}
 #[test]fn lock_target_reads_only_exact_named_archive(){
  use std::io::{Cursor,Write};
  let temp=tempfile::tempdir().unwrap();
  let path=temp.path().join("HMGAPI/updates");fs::create_dir_all(&path).unwrap();
  let mut writer=zip::ZipWriter::new(Cursor::new(Vec::new()));
  writer.start_file("mod.json",zip::write::SimpleFileOptions::default()).unwrap();
  writer.write_all(br#"{"id":"example","name":"Example","version":"1.0","hmgapi":">=1.0"}"#).unwrap();
  let bytes=writer.finish().unwrap().into_inner();
  fs::write(path.join("target.zip"),&bytes).unwrap();
  // The old all-file scan hit its limit on a large directory, regardless of target.
  for i in 0..513{fs::write(path.join(format!("unrelated-{i}.zip")),b"not a zip").unwrap();}
  let held=crate::destination::HeldDirectory::open(&path).unwrap();
  let hash=edit_digest(&bytes);
  let (candidate,size,target_handle)=inspect_lock_target(&held,"target.zip",&hash).unwrap();
  assert_eq!(candidate.id,"example");assert_eq!(size,bytes.len() as u64);
  assert!(inspect_lock_target(&held,"target.zip",&"0".repeat(64)).is_err());
  assert!(inspect_lock_target(&held,"../target.zip",&hash).is_err());
  assert!(inspect_lock_target(&held,"unrelated-0.zip",&hash).is_err());
  #[cfg(windows)]{
   // The read-only sharing contract is the reason repeated hashes can be
   // avoided on Windows, not a timestamp or an advisory cache.
   assert!(fs::OpenOptions::new().write(true).open(path.join("target.zip")).is_err());
   assert!(fs::rename(path.join("target.zip"),path.join("renamed.zip")).is_err());
  }
  drop(target_handle);
  fs::write(path.join("target.zip"),b"changed").unwrap();
  assert!(inspect_lock_target(&held,"target.zip",&hash).is_err());
 }
 #[test]fn missing_dirs_not_created(){let d=tempfile::tempdir().unwrap();assert!(scan(d.path()).unwrap().0.is_empty());assert!(!d.path().join("HMGAPI").exists());}
 #[test]fn unknown_preserved(){let d=tempfile::tempdir().unwrap();let p=d.path().join("HMGAPI/updates");fs::create_dir_all(&p).unwrap();fs::write(p.join("keep.txt"),b"hello").unwrap();let (r,_)=scan(d.path()).unwrap();assert_eq!(r.len(),1);assert!(r[0].package.is_none());assert_eq!(fs::read(p.join("keep.txt")).unwrap(),b"hello");}
 #[cfg(target_os="linux")]
 #[test]fn usb_only(){let list:BlockList=serde_json::from_str(r#"{"blockdevices":[{"name":"sdb","type":"disk","tran":"usb","children":[{"name":"sdb1","type":"part","fstype":"exfat","uuid":"ABCD","mountpoints":["/media/usb"],"fssize":1000,"fsavail":500}]},{"name":"sda","type":"disk","tran":"sata","fstype":"exfat","uuid":"NO","mountpoints":["/mnt/internal"],"fssize":1000,"fsavail":500}]}"#).unwrap();assert_eq!(linux_volumes(list).len(),1);}
}

#[derive(Debug,Serialize)]
pub(crate) struct TransferPreview{
 #[serde(flatten)] plan:crate::transfer_plan::Plan,
 resolved:Vec<crate::sources::ResolvedTransfer>,
 dependencies:Vec<crate::dependency_review::Finding>,
 staged:Vec<crate::staging::StagedSummary>,
 prepared:Option<crate::prepared_install::PreparedSummary>,
 recovery_id:Option<String>,
 locked_decisions:Vec<crate::transfer_plan::LockedDecision>,
 locked_review_token:Option<String>,
 #[serde(skip)] inventory_digest:Option<String>,
 #[serde(skip)] stage_allowed:bool,
 #[serde(skip)] volume:Volume,
 #[serde(skip)] snapshot:String,
 #[serde(skip)] destination:crate::destination::Destination,
 #[serde(skip)] retirements:Vec<crate::transaction_journal::FileIntent>,
}
// Snapshot includes all names, exact inspected package digests, and portable metadata.
fn inventory_digest(root:&Path)->Result<Option<String>,String>{
 use sha2::{Sha256,Digest};
 Ok(usb_inventory::read_exact(root)?.map(|b|format!("{:x}",Sha256::digest(b))))
}
fn destination_snapshot(entries:&[Entry],warnings:&[String],metadata:&usb_inventory::MetadataStatus)->Result<String,String>{
 use sha2::{Sha256,Digest};
 let mut warnings=warnings.to_vec();warnings.sort();
 let bytes=serde_json::to_vec(&(entries,warnings,metadata)).map_err(|e|e.to_string())?;
 Ok(format!("{:x}",Sha256::digest(bytes)))
}
#[derive(Clone,serde::Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
pub(crate) struct UpdateTarget{repository:String,package_id:String,filename:String,sha256:String}
#[derive(serde::Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
pub(crate) struct LockedOverride{policy:crate::transfer_plan::LockedPolicy,token:String}
#[tauri::command]
pub async fn preview_usb_transfer(store:tauri::State<'_,crate::sources::SourceStore>,settings:tauri::State<'_,crate::Store>,id:String,root:String,requests:Vec<crate::sources::PlanRequest>,verify_bytes:Option<bool>,update_targets:Option<Vec<UpdateTarget>>)->Result<TransferPreview,String>{
 prepare_transfer(&store,&settings,id,root,requests,verify_bytes.unwrap_or(false),None,update_targets.unwrap_or_default(),None).await
}
// Explicit preparation only; never writes to selected USB. No frontend
// invocation until the owner-facing installation confirmation is integrated.
#[tauri::command]
pub async fn prepare_usb_recovery(store:tauri::State<'_,crate::sources::SourceStore>,settings:tauri::State<'_,crate::Store>,recovery:tauri::State<'_,std::sync::Arc<crate::recovery_store::AppRecovery>>,id:String,root:String,requests:Vec<crate::sources::PlanRequest>,update_targets:Option<Vec<UpdateTarget>>,locked_override:Option<LockedOverride>)->Result<TransferPreview,String>{
 prepare_transfer(&store,&settings,id,root,requests,true,Some(recovery.inner().clone()),update_targets.unwrap_or_default(),locked_override).await
}
async fn prepare_transfer(store:&crate::sources::SourceStore,settings:&crate::Store,id:String,root:String,requests:Vec<crate::sources::PlanRequest>,verify_bytes:bool,recovery:Option<std::sync::Arc<crate::recovery_store::AppRecovery>>,update_targets:Vec<UpdateTarget>,locked_override:Option<LockedOverride>)->Result<TransferPreview,String>{
 use crate::transfer_plan::{Existing,Lock,LockedPolicy,plan_with_skips,locked_decisions};
 if requests.is_empty()||requests.len()>crate::limits::PACKAGES{return Err("Select between 1 and 256 package releases".into())}
 let policy=crate::read_settings(&settings.0.lock().map_err(|e|e.to_string())?)?.locked_version_policy;
 let preference="latest";
 let (incoming,resolved)=crate::sources::transfer_candidates(store,&requests,&preference)?;
 let mut planning_incoming=incoming.clone();
 if update_targets.len()>512{return Err("Too many update targets".into())}
 let update_keys:Vec<_>=requests.iter().map(|r|(r.repository.clone(),r.package_id.clone())).collect();
 let (destination_id,destination_root)=(id.clone(),root.clone());
 let mut preview=tauri::async_runtime::spawn_blocking(move||{
  let volume=select_volume(&id,&root)?;
  let path=Path::new(&volume.root);
  let destination=crate::destination::Destination::open(path)?;
  crate::usb_layout::require_readable_layout(destination.root())?;
  if pending_edit(path)?{return Err("Pending USB metadata edit requires review".into())}
  let raw_inventory=usb_inventory::read_exact(path);
  let metadata=match &raw_inventory{Ok(bytes)=>usb_inventory::status_from_bytes(bytes.as_deref()),Err(_)=>usb_inventory::read(path)};
  let (entries,warnings)=scan(path)?;
  let complete=!warnings.iter().any(|w|w.contains("limited"))&&!entries.iter().any(|e|e.warning.as_deref().is_some_and(|w|w.contains("budget")||w.contains("changed")));
  let existing:Vec<_>=entries.iter().map(|e|{
   let a=usb_inventory::associate(&metadata,&e.filename,e.package.as_ref());
   Existing{filename:e.filename.clone(),id:e.package.as_ref().map(|p|p.id.clone()),version:e.package.as_ref().map(|p|p.version.clone()),sha256:e.package.as_ref().map(|p|p.sha256.clone()),lock:match a.lock_state.as_str(){"locked"=>Lock::Locked,"unlocked"=>Lock::Unlocked,_=>Lock::Unknown}}
  }).collect();
  let current=select_volume(&id,&root)?;
  if !same_volume(&current,&volume){return Err("Volume changed during planning".into())}
  destination.check()?;
  let mut retirements=Vec::new();
  let mut update_indices=std::collections::HashSet::new();
  let mut seen=std::collections::HashSet::new();
  for target in &update_targets{
   let index=update_keys.iter().position(|(repo,pkg)|repo==&target.repository&&pkg==&target.package_id).ok_or("Update target has no matching request")?;
   let new=&planning_incoming[index];
   if new.intent==crate::transfer_plan::Intent::AddHistorical{return Err("Update must use the latest published release".into())}
   if !seen.insert(target.filename.to_ascii_lowercase()){return Err("Duplicate update target".into())}
   let row=entries.iter().find(|r|r.filename==target.filename&&r.package.as_ref().is_some_and(|p|p.id==new.id&&p.sha256==target.sha256)).ok_or("Installed update target changed")?;
   let old=row.package.as_ref().unwrap();
   if crate::version_match::compare_versions(&new.version,&old.version)!=Some(std::cmp::Ordering::Greater){return Err("Replacement must be strictly newer than installed build".into())}
   let association=usb_inventory::associate(&metadata,&row.filename,Some(old));
   if let Some(origin)=association.provenance.as_ref(){if crate::sources::key(&origin.repository)?!=target.repository{return Err("Installed package origin differs from update source".into())}}
   // Unknown or locked records are preserved, never implicitly unlocked.
   if association.lock_state=="unlocked"{
    retirements.push(crate::transaction_journal::FileIntent{filename:row.filename.clone(),sha256:old.sha256.clone(),bytes:row.bytes,package_id:old.id.clone(),version:old.version.clone(),locked:false});
   }
   update_indices.insert(index);
  }
  // Allow coexistence only for explicit updates. The head unit's handling of
  // multiple versions is not established; ordinary installs stay conservative.
  let snapshot=destination_snapshot(&entries,&warnings,&metadata)?;
  let decisions=locked_decisions(&existing,&planning_incoming,&update_indices);
  // Bind an Ask answer to exact volume, destination snapshot, candidate hashes
  // and update targets. A changed review cannot silently reuse the answer.
  let review_bytes=serde_json::to_vec(&(&current.id,&current.root,current.capacity,&snapshot,planning_incoming.iter().map(|i|(&i.id,&i.version,&i.sha256,&i.filename)).collect::<Vec<_>>(),update_targets.iter().map(|t|(&t.repository,&t.package_id,&t.filename,&t.sha256)).collect::<Vec<_>>())).map_err(|e|e.to_string())?;
  let token=edit_digest(&review_bytes);
  let effective=crate::transfer_plan::resolve_locked_policy(policy,locked_override.as_ref().map(|a|(a.policy,a.token.as_str())),&token,!decisions.is_empty())?;
  let needs_choice=effective==LockedPolicy::Ask&&!decisions.is_empty();
  let skip:std::collections::HashSet<_>=if effective==LockedPolicy::Skip{decisions.iter().map(|d|d.index).collect()}else{std::collections::HashSet::new()};
  // A skipped package must never supply a retirement permit, even if a
  // malformed mixed selection repeats its internal package identity.
  retirements.retain(|e|!skip.iter().any(|&i|planning_incoming[i].id.eq_ignore_ascii_case(&e.package_id)));
  let mut result=plan_with_skips(&existing,&planning_incoming,current.free,complete,metadata.status!="invalid",!update_indices.is_empty(),&skip);
  if skip.iter().any(|&i|planning_incoming.iter().enumerate().any(|(j,x)|j!=i&&!skip.contains(&j)&&x.id.eq_ignore_ascii_case(&planning_incoming[i].id))){result.blockers.push("Skipped update overlaps another request for the same package; review selection".into());}
  for (i,step) in result.steps.iter_mut().enumerate(){
   if !update_indices.contains(&i)&&step.action=="copy"&&existing.iter().any(|e|e.id.as_deref()==Some(step.id.as_str())){
    result.blockers.push(format!("{}: ordinary installation cannot introduce an unreviewed second build",step.id));step.action="blocked".into();
   }
   if update_indices.contains(&i)&&step.action=="copy"{step.retire_after_verified_commit=retirements.iter().filter(|e|e.package_id==step.id).map(|e|e.filename.clone()).collect();}
  }
  // An already-present replacement cannot grant a new retirement permit.
  retirements.retain(|e|result.steps.iter().any(|s|s.id==e.package_id&&s.action=="copy"));
  let selected:Vec<_>=resolved.iter().enumerate().filter(|(i,_)|!skip.contains(i)).map(|(_,r)|r.review_package()).collect();
  let usb:Vec<_>=entries.iter().filter(|e|!retirements.iter().any(|x|x.filename==e.filename)).filter_map(|e|e.package.as_ref()).map(|c|crate::dependency_review::Package{
   id:c.id.clone(),version:c.version.clone(),sha256:c.sha256.clone(),origin:None,requires:c.requires.clone(),conflicts:c.conflicts.clone(),selected:false
  }).collect();
  let dependencies=crate::dependency_review::review(&selected,&usb);
  for f in &dependencies{if f.blocking{result.blockers.push(format!("{}: {} — {}",f.owner,f.relation,f.message));}}
  let stage_allowed=!needs_choice&&result.blockers.is_empty()&&raw_inventory.is_ok();
  if raw_inventory.is_err(){result.blockers.push("USB inventory could not be read safely.".into());}
  let inventory_digest=if stage_allowed{use sha2::{Sha256,Digest};raw_inventory?.map(|b|format!("{:x}",Sha256::digest(b)))}else{None};
  Ok::<_,String>(TransferPreview{plan:result,resolved,dependencies,staged:vec![],prepared:None,recovery_id:None,locked_decisions:if needs_choice{decisions}else{vec![]},locked_review_token:if needs_choice{Some(token)}else{None},inventory_digest,stage_allowed,volume:current,snapshot,destination,retirements})
 }).await.map_err(|e|e.to_string())??;
 if verify_bytes&&preview.stage_allowed{
  let indices:Vec<_>=preview.plan.steps.iter().enumerate().filter(|(_,s)|s.action=="copy").map(|(i,_)|i).collect();
  if !indices.is_empty(){
   let batch=crate::staging::stage(&incoming,&preview.resolved,&indices).await?;
   preview.destination.check()?;
   // Revalidate destination and inventory after network and local staging latency.
   let volume=preview.volume.clone();let snapshot=preview.snapshot.clone();let required=preview.plan.required_bytes;let expected_inventory=preview.inventory_digest.clone();
   let previous=tauri::async_runtime::spawn_blocking(move||{
    let now=select_volume(&destination_id,&destination_root)?;
    if !same_volume(&volume,&now){return Err("USB changed during package verification".to_owned())}
    let root=Path::new(&now.root);let previous=usb_inventory::read_exact(root)?;let metadata=usb_inventory::status_from_bytes(previous.as_deref());let (entries,warnings)=scan(root)?;
    if destination_snapshot(&entries,&warnings,&metadata)?!=snapshot{return Err("USB contents or inventory changed during verification; retry".to_owned())}
    use sha2::{Sha256,Digest};
    if previous.as_ref().map(|b|format!("{:x}",Sha256::digest(b)))!=expected_inventory{return Err("Exact inventory bytes changed during verification".to_owned())}
    let final_volume=select_volume(&destination_id,&destination_root)?;
    if !same_volume(&now,&final_volume)||final_volume.free<required{return Err("USB changed or has insufficient space after verification".to_owned())}
    Ok(previous)
   }).await.map_err(|e|e.to_string())??;
   // Bind real reviewed artifacts to exact inventory and transaction intent.
   // Ordinary preview discards temporary data; explicit recovery preparation persists locally.
   preview.staged=batch.files.iter().map(|f|crate::staging::StagedSummary{id:f.summary.id.clone(),version:f.summary.version.clone(),sha256:f.summary.sha256.clone(),bytes:f.summary.bytes,publisher_digest_verified:f.summary.publisher_digest_verified}).collect();
   preview.destination.check()?;
   let prepared=crate::prepared_install::bind(&preview.volume,&preview.snapshot,previous,&incoming,&preview.resolved,&preview.plan,batch,std::mem::take(&mut preview.retirements))?;
   // Keep the original destination handle across blocking local preparation.
   let destination=preview.destination;
   let (destination,summary,recovery_id)=tauri::async_runtime::spawn_blocking(move||{
    destination.check()?;
    let summary=prepared.rehearse(&destination)?;
    let recovery_id=if let Some(recovery)=recovery{
     let saved=recovery.save(destination.root(),&prepared.intent,&prepared.payload,&mut |i|prepared.read_package(i))?;
     Some(saved.id)
    }else{None};
    destination.check()?;
    Ok::<_,String>((destination,summary,recovery_id))
   }).await.map_err(|e|e.to_string())??;
   preview.destination=destination;preview.prepared=Some(summary);preview.recovery_id=recovery_id;
   // Rehearsal uses private temporary storage only; no USB mutation.
  }
 }
 Ok(preview)
}


// Retirement is a second, restartable phase within the original owned stage.
// It never starts until all replacement packages and append inventory verify.
pub(crate) fn retirement_phase(d:&crate::destination::Destination,stage:&crate::owned_stage::OwnedStage,stored:&crate::recovery_store::StoredTransaction,execute:bool)->Result<(),String>{
 use crate::{publication as p,transaction::Observed};
 let intent=&stored.intent;if intent.retirements.is_empty(){return Ok(())}
 let updates=d.updates().ok_or("Missing updates directory")?;let held=stage.held();
 let final_bytes=usb_inventory::retirement_inventory(intent,&stored.payload)?;
 let final_hash=edit_digest(&final_bytes);let append_hash=&intent.next_inventory_sha256;let append_size=stored.payload.next.len() as u64;
 let route=crate::inventory_route::InventoryRoute::open(d.root())?;
 let mut guard=||{route.check()?;stage.check(d)?;stage.review_entries(stored)?;for e in &intent.entries{p::relative_verify(updates,&e.filename,&e.sha256,e.bytes)?;}Ok(())};
 guard()?;
 let current=route.current()?;
 let old_backup=p::observe(&stage.path().join("retirement.inventory.previous"),append_hash,append_size);
 let pending=p::observe(&stage.path().join("retirement.inventory.part"),&final_hash,final_bytes.len() as u64);
 if matches!(old_backup,Observed::Different|Observed::Unreadable)||matches!(pending,Observed::Different|Observed::Unreadable){return Err("Unexpected retirement inventory; preserve for review".into())}
 let final_present=current.as_ref().is_some_and(|x|p::observe(x,&final_hash,final_bytes.len() as u64)==Observed::Exact);
 let append_present=current.as_ref().is_some_and(|x|p::observe(x,append_hash,append_size)==Observed::Exact);
 if !(append_present&&old_backup==Observed::Missing||current.is_none()&&old_backup==Observed::Exact&&pending==Observed::Exact||final_present&&old_backup==Observed::Exact&&pending==Observed::Missing){return Err("Retirement inventory differs from reviewed transaction".into())}
 // Preflight every old package before changing any of them.
 for (i,e) in intent.retirements.iter().enumerate(){
  let original=p::observe(&updates.path().join(&e.filename),&e.sha256,e.bytes);
  let retired=p::observe(&stage.path().join(format!("retired-{i:03}.package")),&e.sha256,e.bytes);
  let ok=if final_present{original==Observed::Missing&&retired==Observed::Exact}else{matches!((original,retired),(Observed::Exact,Observed::Missing)|(Observed::Missing,Observed::Exact))};
  if !ok{return Err("Retirement package changed or ambiguous; preserve for review".into())}
 }
 if !execute{return Ok(())}
 if !final_present{
  if pending==Observed::Missing{p::relative_create(held,"retirement.inventory.part",&final_bytes,&final_hash,&mut guard)?;}
  for (i,e) in intent.retirements.iter().enumerate(){
   let name=format!("retired-{i:03}.package");
   if p::observe(&stage.path().join(&name),&e.sha256,e.bytes)==Observed::Missing{
    p::relative_publish(updates,&e.filename,held,&name,&e.sha256,e.bytes,&mut guard)?;
   }
  }
  for (i,e) in intent.retirements.iter().enumerate(){
   p::relative_verify(held,&format!("retired-{i:03}.package"),&e.sha256,e.bytes)?;
  }
  if append_present{
   let name=current.as_ref().and_then(|x|x.file_name()).and_then(|x|x.to_str()).ok_or("Missing appended inventory")?;
   p::relative_publish(route.dir(),name,held,"retirement.inventory.previous",append_hash,append_size,&mut guard)?;
  }
  p::relative_publish(held,"retirement.inventory.part",route.dir(),route.filename(),&final_hash,final_bytes.len() as u64,&mut guard)?;
 }
 guard()?;
 route.verify(&final_hash,final_bytes.len() as u64)?;
 for (i,e) in intent.retirements.iter().enumerate(){
  p::relative_verify(held,&format!("retired-{i:03}.package"),&e.sha256,e.bytes)?;
  match fs::symlink_metadata(updates.path().join(&e.filename)){
   Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{},
   Err(e)=>return Err(e.to_string()),
   Ok(_)=>return Err("Retired package still present in updates".into())
  }
 }
 Ok(())
}
fn finish_retirement(d:&crate::destination::Destination,stage:&crate::owned_stage::OwnedStage,stored:&crate::recovery_store::StoredTransaction)->Result<(),String>{
 if stored.intent.retirements.is_empty(){return Ok(())}
 let (mut baseline,warnings)=scan(d.root().path())?;
 baseline.retain(|row|!stored.intent.entries.iter().any(|x|row.filename==x.filename&&row.package.as_ref().is_some_and(|p|p.sha256==x.sha256&&p.id==x.package_id&&p.version==x.version&&row.bytes==x.bytes)));
 restore_retirement_baseline(&mut baseline,stage,stored)?;
 let metadata=usb_inventory::status_from_bytes(stored.payload.previous.as_deref());
 if destination_snapshot(&baseline,&warnings,&metadata)?!=stored.intent.destination_snapshot{return Err("USB contents changed before retiring older packages; preserve for review".into())}
 retirement_phase(d,stage,stored,true)
}
// Recognize only exact fully published new packages and inventory checkpoints.
fn retirement_started(d:&crate::destination::Destination,stage:&crate::owned_stage::OwnedStage,stored:&crate::recovery_store::StoredTransaction)->Result<bool,String>{
 use crate::{publication as p,transaction::Observed};
 if stored.intent.retirements.is_empty(){return Ok(false)}
 let final_bytes=usb_inventory::retirement_inventory(&stored.intent,&stored.payload)?;
 let current=p::inventory_path(d.root().path())?;
 let checkpoint=current.as_ref().is_some_and(|x|p::observe(x,&stored.intent.next_inventory_sha256,stored.payload.next.len() as u64)==Observed::Exact||p::observe(x,&edit_digest(&final_bytes),final_bytes.len() as u64)==Observed::Exact);
 let backup=p::observe(&stage.path().join("retirement.inventory.previous"),&stored.intent.next_inventory_sha256,stored.payload.next.len() as u64);
 if checkpoint||backup==Observed::Exact{retirement_phase(d,stage,stored,false)?;return Ok(true)}
 for item in fs::read_dir(stage.path()).map_err(|e|e.to_string())?{
  let item=item.map_err(|e|e.to_string())?;let name=item.file_name();let n=name.to_string_lossy();
  if n.starts_with("retired-")||n.starts_with("retirement."){return Err("Retirement artifact without verified installation checkpoint".into())}
 }
 Ok(false)
}
// Reconstruct the original scan only from exact retained retirement bytes.
fn restore_retirement_baseline(baseline:&mut Vec<Entry>,stage:&crate::owned_stage::OwnedStage,stored:&crate::recovery_store::StoredTransaction)->Result<(),String>{
 for (i,e) in stored.intent.retirements.iter().enumerate(){
  if baseline.iter().any(|r|r.filename==e.filename){continue}
  let name=format!("retired-{i:03}.package");
  crate::publication::relative_verify(stage.held(),&name,&e.sha256,e.bytes)?;
  let mut bytes=Vec::new();fs::File::open(stage.path().join(&name)).map_err(|e|e.to_string())?.take(e.bytes+1).read_to_end(&mut bytes).map_err(|e|e.to_string())?;
  if bytes.len() as u64!=e.bytes||edit_digest(&bytes)!=e.sha256{return Err("Retired bytes changed".into())}
  let inspection=crate::archive::inspect(&bytes)?;
  if inspection.candidates.len()!=1{return Err("Ambiguous retired package".into())}
  let c=inspection.candidates.into_iter().next().unwrap();
  if c.path!="(archive root)"||c.id!=e.package_id||c.version!=e.version||c.sha256!=e.sha256{return Err("Retired package identity changed".into())}
  baseline.push(Entry{filename:e.filename.clone(),bytes:e.bytes,package:Some(c),warning:None,association:None});
 }
 baseline.sort_by(|a,b|a.filename.cmp(&b.filename));Ok(())
}
// Native fresh-install adapter. Deliberately NOT registered as IPC until
// explicit review/approval, exclusion and real media testing are in place.
pub(crate) fn execute_fresh(
 recovery:&crate::recovery_store::AppRecovery,id:&str,root:&str,recovery_id:&str,
 canceled:&std::sync::atomic::AtomicBool,progress:&mut impl FnMut(crate::install_transaction::Progress)
)->Result<crate::install_transaction::Outcome,String>{
 use crate::{destination::Destination,owned_stage::OwnedStage,install_transaction};
 use std::sync::atomic::Ordering;
 let volume=select_volume(id,root)?;
 let path=Path::new(&volume.root);
 let mut destination=Destination::open(path)?;
 // Keep a separate held root for local-store exclusion while mutating the
 // Destination layout only after validating the original exact snapshot.
 let local_guard=crate::destination::HeldDirectory::open(path)?;
 recovery.with_stored(&local_guard,recovery_id,|local,stored|{
  if stored.completed()?{return Err("Transaction already completed; prepare a new installation".into())}
  let intent=&stored.intent;
  if intent.volume_id!=volume.id||intent.root!=volume.root||intent.capacity!=volume.capacity{return Err("Prepared transaction belongs to a different USB volume".into())}
  usb_inventory::validate_transaction_inventory(intent,&stored.payload)?;
  destination.check()?;local_guard.check()?;
  cleanup_historical_stages(recovery,&destination,&volume)?;
  require_editable_usb(recovery,&destination)?;
  let previous=usb_inventory::read_exact(path)?;
  if previous!=stored.payload.previous{return Err("USB inventory changed after preparation; review again".into())}
  let metadata=usb_inventory::status_from_bytes(previous.as_deref());
  let (entries,warnings)=scan(path)?;
  if destination_snapshot(&entries,&warnings,&metadata)?!=intent.destination_snapshot{return Err("USB contents changed after preparation; review again".into())}
  // A fresh execution never adopts any existing target, even exact bytes.
  if intent.entries.iter().any(|e|entries.iter().any(|x|x.filename.eq_ignore_ascii_case(&e.filename))){return Err("Prepared target already exists; preserved".into())}
  let required=intent.entries.iter().try_fold(2*1024*1024u64,|a,e|a.checked_add(e.bytes)).ok_or("Transfer size overflow")?;
  let now=select_volume(id,root)?;
  if !same_volume(&volume,&now)||now.free<required{return Err("USB changed or insufficient free space".into())}
  if canceled.load(Ordering::Acquire){return Ok(install_transaction::Outcome::Paused)}
  // Refuse an existing stage before creating the installation layout.
  // Recovery will use a separate, explicitly reviewed path.
  let stage_name=format!("SPARK-TXN-{}",stored.id);
  if crate::inventory_route::stage_path(destination.root(),&stage_name)?.is_some(){return Err("Transaction stage already exists; use recovery review".into())}
  if crate::usb_layout::ensure_managed(destination.root())?{cleanup_historical_stages(recovery,&destination,&volume)?;}
  destination.ensure_updates()?;
  let stage=OwnedStage::create(&destination,stored)?;
  let updates=destination.updates().ok_or("Missing updates directory")?;
  let mut guard=||{local_guard.check()?;stage.check(&destination)?;stage.review_entries(stored)};
  let result=install_transaction::execute_held(local,&stored.id,destination.root(),stage.held(),updates,&mut guard,&usb_inventory::validate_transaction_inventory,&mut |i|stored.read_package(i),canceled,progress)?;
  if result==install_transaction::Outcome::Complete{
   finish_retirement(&destination,&stage,stored)?;
   crate::recovery_store::mark_complete(local,&stored.id)?;
   let cleanup=if stored.intent.retirements.is_empty(){stage.compact_completed(&destination,stored)}else{usb_inventory::retirement_inventory(&stored.intent,&stored.payload).and_then(|bytes|stage.compact_retirement(&destination,stored,&bytes))};
   let cleanup=cleanup.and_then(|_|stage.remove_compacted(&destination,stored));
   if let Err(e)=cleanup{eprintln!("[Warning] Completed USB stage retained: {e}");}
   if let Err(e)=crate::recovery_store::reclaim_completed(local){eprintln!("[Warning] Completed local payload retained: {e}");}
  }
  Ok(result)
 })
}


#[derive(Clone,Serialize)]
pub(crate) struct InstallReview{
 recovery_id:String,volume:Volume,packages:Vec<crate::transaction_journal::FileIntent>,
 required_bytes:u64,warnings:Vec<String>,resume:bool,
 retirements:Vec<crate::transaction_journal::FileIntent>
}
// Read-only review of persisted exact bytes. No destination paths from
// the intent are used for selection. A review is not an execution permit.
#[tauri::command]
pub async fn review_usb_install(recovery:tauri::State<'_,std::sync::Arc<crate::recovery_store::AppRecovery>>,session:tauri::State<'_,std::sync::Arc<InstallSession>>,id:String,root:String,recovery_id:String)->Result<InstallReview,String>{
 let recovery=recovery.inner().clone();let session=session.inner().clone();
 tauri::async_runtime::spawn_blocking(move||{
  let volume=select_volume(&id,&root)?;
  let path=Path::new(&volume.root);
  let destination=crate::destination::Destination::open(path)?;
  let review=recovery.with_stored(destination.root(),&recovery_id,|_,stored|{
   if stored.completed()?{return Err("Transaction already completed; prepare a new installation".into())}
   let intent=&stored.intent;
   if intent.volume_id!=volume.id||intent.root!=volume.root||intent.capacity!=volume.capacity{return Err("Prepared transaction belongs to a different USB volume".into())}
   usb_inventory::validate_transaction_inventory(intent,&stored.payload)?;
   let previous=usb_inventory::read_exact(path)?;
   if previous!=stored.payload.previous{return Err("USB inventory changed; prepare again".into())}
   let metadata=usb_inventory::status_from_bytes(previous.as_deref());let (entries,warnings)=scan(path)?;
   if destination_snapshot(&entries,&warnings,&metadata)?!=intent.destination_snapshot{return Err("USB contents changed; prepare again".into())}
   if intent.entries.iter().any(|e|entries.iter().any(|x|x.filename.eq_ignore_ascii_case(&e.filename))){return Err("Prepared target already exists; preserved".into())}
   let stage_name=format!("SPARK-TXN-{}",stored.id);
   if crate::inventory_route::stage_path(destination.root(),&stage_name)?.is_some(){return Err("Existing transaction requires recovery review".into())}
   let required_bytes=intent.entries.iter().try_fold(2*1024*1024u64,|a,e|a.checked_add(e.bytes)).ok_or("Transfer size overflow")?;
   let now=select_volume(&id,&root)?;
   if !same_volume(&volume,&now)||now.free<required_bytes{return Err("USB changed or insufficient space".into())}
   destination.check()?;
   Ok(InstallReview{recovery_id:stored.id.clone(),volume:now,packages:intent.entries.clone(),retirements:intent.retirements.clone(),required_bytes,resume:false,warnings:vec![
    "Publisher signatures and head-unit compatibility have not been independently verified.".into(),
    if intent.retirements.is_empty(){"Existing files are preserved; interrupted transfers may require recovery.".into()}else{"Only the listed unlocked older builds will be retired after verification.".into()}
   ]})
  })?;
  session.remember(review.clone())?;
  Ok(review)
 }).await.map_err(|e|e.to_string())?
}


// Execution requires a reviewed transaction and explicit confirmation; never automatic.
#[derive(Clone,Serialize)]
pub(crate) struct InstallStatus{
 running:bool,phase:String,completed:Option<usize>,total:Option<usize>,recovery_id:Option<String>,cancel_requested:bool
}
impl Default for InstallStatus{
 fn default()->Self{Self{running:false,phase:"Idle".into(),completed:None,total:None,recovery_id:None,cancel_requested:false}}
}
#[derive(Default)]
struct SessionState{review:Option<InstallReview>,status:InstallStatus,cancel:Option<std::sync::Arc<std::sync::atomic::AtomicBool>>}
#[derive(Default)]
pub(crate) struct InstallSession(std::sync::Mutex<SessionState>);
impl InstallSession{
 fn remember(&self,review:InstallReview)->Result<(),String>{
  let mut s=self.0.lock().map_err(|_|"Installation session unavailable")?;
  if s.status.running{return Err("Installation already running".into())}
  s.review=Some(review);Ok(())
 }
 fn start(&self,id:&str,root:&str,recovery_id:&str)->Result<(std::sync::Arc<std::sync::atomic::AtomicBool>,bool),String>{
  let mut s=self.0.lock().map_err(|_|"Installation session unavailable")?;
  if s.status.running{return Err("Installation already running".into())}
  let r=s.review.as_ref().ok_or("Review this installation before confirming")?;
  if r.volume.id!=id||r.volume.root!=root||r.recovery_id!=recovery_id{return Err("Installation differs from reviewed transaction".into())}
  let resume=r.resume;
  s.review=None;
  let cancel=std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
  s.cancel=Some(cancel.clone());s.status=InstallStatus{running:true,phase:"Revalidating USB destination".into(),recovery_id:Some(recovery_id.into()),..Default::default()};
  Ok((cancel,resume))
 }
 fn update(&self,event:crate::install_transaction::Progress){
  use crate::install_transaction::Progress::*;
  if let Ok(mut s)=self.0.lock(){
   let (phase,completed,total)=match event{
    Checking=>("Checking transaction",None,None),
    Staging{index,total}=>("Staging packages on USB",Some(index),Some(total)),
    Publishing{index,total}=>("Publishing verified packages",Some(index),Some(total)),
    CommittingInventory=>("Committing inventory",None,None),
    Complete=>("Verified complete",None,None)
   };
   s.status.phase=phase.into();s.status.completed=completed;s.status.total=total;
  }
 }
 fn finish(&self,phase:&str){
  if let Ok(mut s)=self.0.lock(){s.status.running=false;s.status.phase=phase.into();s.cancel=None;}
 }
}

#[tauri::command]
pub fn usb_install_status(session:tauri::State<'_,std::sync::Arc<InstallSession>>)->Result<InstallStatus,String>{
 Ok(session.0.lock().map_err(|_|"Installation session unavailable")?.status.clone())
}
#[tauri::command]
pub fn pause_usb_install(session:tauri::State<'_,std::sync::Arc<InstallSession>>,recovery_id:String)->Result<(),String>{
 let mut s=session.0.lock().map_err(|_|"Installation session unavailable")?;
 if !s.status.running||s.status.recovery_id.as_deref()!=Some(recovery_id.as_str()){return Err("No matching active installation".into())}
 s.cancel.as_ref().ok_or("No active cancellation handle")?.store(true,std::sync::atomic::Ordering::Release);
 s.status.cancel_requested=true;Ok(())
}
// Explicit development-only interruption fixture; normal execution has no delay.
fn test_delay_ms(value:Option<&str>)->u64{
 value.and_then(|v|v.parse::<u64>().ok()).unwrap_or(0).min(10000)
}
fn interruption_test_delay_after_status(session:&InstallSession,event:crate::install_transaction::Progress,cancel:&std::sync::atomic::AtomicBool,ms:u64){
 use crate::install_transaction::Progress;
 use std::sync::atomic::Ordering;
 let eligible=matches!(&event,Progress::Staging{..}|Progress::Publishing{..});
 session.update(event);
 if ms==0||!eligible{return}
 let until=std::time::Instant::now()+std::time::Duration::from_millis(ms);
 while !cancel.load(Ordering::Acquire){
  let remaining=until.saturating_duration_since(std::time::Instant::now());
  if remaining.is_zero(){break}
  std::thread::sleep(remaining.min(std::time::Duration::from_millis(50)));
 }
}
#[tauri::command]
pub async fn execute_usb_install(recovery:tauri::State<'_,std::sync::Arc<crate::recovery_store::AppRecovery>>,session:tauri::State<'_,std::sync::Arc<InstallSession>>,id:String,root:String,recovery_id:String,confirmed:bool)->Result<String,String>{
 if !confirmed{return Err("Explicit installation confirmation required".into())}
 let recovery=recovery.inner().clone();let session=session.inner().clone();
 let (cancel,resume)=session.start(&id,&root,&recovery_id)?;
 let worker=session.clone();
 let delay=test_delay_ms(std::env::var("SPARK_TEST_TRANSFER_DELAY_MS").ok().as_deref());
 let result=tauri::async_runtime::spawn_blocking(move||{
  let mut progress=|p|{interruption_test_delay_after_status(&worker,p,&cancel,delay);};
  if resume{execute_resume(&recovery,&id,&root,&recovery_id,&cancel,&mut progress)}
  else{execute_fresh(&recovery,&id,&root,&recovery_id,&cancel,&mut progress)}
 }).await;
 match result{
  Ok(Ok(crate::install_transaction::Outcome::Complete))=>{session.finish("Verified complete");Ok("complete".into())},
  Ok(Ok(crate::install_transaction::Outcome::Paused))=>{session.finish("Paused");Ok("paused".into())},
  Ok(Err(e))=>{session.finish("Review required");Err(e)},
  Err(e)=>{session.finish("Review required");Err(e.to_string())}
 }
}


// Read-only recovery classification. A stage marker alone is not proof:
// reconstruct the original snapshot excluding ONLY verified transaction
// finals, and compare exact previous inventory from the local journal.
fn review_resume(volume:&Volume,destination:&crate::destination::Destination,stored:&crate::recovery_store::StoredTransaction,stage:&crate::owned_stage::OwnedStage)->Result<(crate::transaction::Recovery,u64),String>{
 crate::inventory_route::InventoryRoute::open(destination.root())?.check()?;
 if pending_edit(destination.root().path())?{return Err("Pending USB metadata edit requires review".into())}
 use crate::{transaction::{Recovery,Next},install_transaction};
 let intent=&stored.intent;
 if intent.volume_id!=volume.id||intent.root!=volume.root||intent.capacity!=volume.capacity{return Err("Recovery belongs to a different USB volume".into())}
 usb_inventory::validate_transaction_inventory(intent,&stored.payload)?;
 stage.check(destination)?;stage.review_entries(stored)?;
 let root=destination.root().path();let updates=destination.updates().ok_or("Recovery updates directory missing")?;
 let retiring=retirement_started(destination,stage,stored)?;
 let state=if retiring{Recovery::PackagesVerifiedMetadataPending}else{install_transaction::inspect(intent,&stored.payload,root,stage.path(),updates.path())?};
 let (entries,warnings)=scan(root)?;
 // The initial snapshot may have represented a missing HMGAPI/updates
 // directory. The only permitted normalization is the two known empty
 // layout warnings, never arbitrary warning removal.
 let mut baseline=entries;
 baseline.retain(|row|!intent.entries.iter().any(|x|row.filename==x.filename&&row.package.as_ref().is_some_and(|p|p.sha256==x.sha256&&p.id==x.package_id&&p.version==x.version&&row.bytes==x.bytes)));
 if retiring{restore_retirement_baseline(&mut baseline,stage,stored)?;}
 let metadata=usb_inventory::status_from_bytes(stored.payload.previous.as_deref());
 let mut matches=destination_snapshot(&baseline,&warnings,&metadata)?==intent.destination_snapshot;
 if baseline.is_empty()&&warnings.is_empty(){
  for warning in ["HMGAPI directory not present; no files created.","updates directory not present; no files created."]{
   matches|=destination_snapshot(&baseline,&[warning.into()],&metadata)?==intent.destination_snapshot;
  }
 }
 if !matches{return Err("Unrelated USB contents changed since preparation; preserve for review".into())}
 let required=match &state{
  Recovery::Pending(actions)=>actions.iter().zip(&intent.entries).filter(|(a,_)|**a==Next::Stage).try_fold(2*1024*1024u64,|a,(_,e)|a.checked_add(e.bytes)).ok_or("Recovery size overflow")?,
  Recovery::PackagesVerifiedMetadataPending=>2*1024*1024,
  Recovery::Complete=>0,
  _=>return Err("Ambiguous or damaged transaction; no files changed".into())
 };
 stage.check(destination)?;Ok((state,required))
}
#[derive(Serialize)]
pub(crate) struct RecoveryCandidate{recovery_id:String,status:String}
#[tauri::command]
pub async fn list_usb_recovery(id:String,root:String,recovery:tauri::State<'_,std::sync::Arc<crate::recovery_store::AppRecovery>>)->Result<Vec<RecoveryCandidate>,String>{
 let recovery=recovery.inner().clone();
 tauri::async_runtime::spawn_blocking(move||{
  let volume=select_volume(&id,&root)?;let d=crate::destination::Destination::open(Path::new(&volume.root))?;
  let mut rows=Vec::new();
  for path in crate::inventory_route::stages(d.root())?{
   let name=path.file_name().unwrap_or_default();
   if let Some(n)=name.to_str().filter(|n|n.starts_with("SPARK-EDIT-")){
    let done=crate::publication::observe(&path.join("complete"),&edit_digest(b"SPARK metadata edit complete\n"),b"SPARK metadata edit complete\n".len() as u64)==crate::transaction::Observed::Exact;
    if done&&matches!(recovery.has_edit_receipt(n),Ok(false)){continue}
    if rows.len()>=64{return Err("Too many pending recovery records; manual review required".into())}
    let status=recovery.with_exclusive(d.root(),||recover_edit(&d,&volume,&recovery,n,false,None)).map(|_|if done{"Ready for edit cleanup".to_string()}else{"Ready for edit recovery".to_string()}).unwrap_or_else(|e|format!("Review required: {e}"));
    rows.push(RecoveryCandidate{recovery_id:n.into(),status});
    continue
   }
   let Some(rid)=name.to_str().and_then(|n|n.strip_prefix("SPARK-TXN-"))else{continue};
   if rid.len()!=64||!rid.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)){continue}
   if rows.len()>=64{return Err("Too many transaction directories; manual review required".into())}
   let result=recovery.with_stored(d.root(),rid,|_,stored|{
    if stored.completed()?{
     if stored.intent.volume_id!=volume.id||stored.intent.root!=volume.root||stored.intent.capacity!=volume.capacity{return Err("Completion belongs to another volume".into())}
     if stored.stage_cleanup_authorized()?&&fs::read_dir(&path).map_err(|e|e.to_string())?.next().is_none(){return Ok("Verified complete")}
     let stage=crate::owned_stage::OwnedStage::reopen(&d,stored)?;
     stage.check(&d)?;stage.review_entries(stored)?;
     // Historical completion remains valid after authorized package edits.
     return Ok("Verified complete")
    }
    let stage=crate::owned_stage::OwnedStage::reopen(&d,stored)?;
    review_resume(&volume,&d,stored,&stage)?;
    Ok("Ready for recovery")
   });
   rows.push(RecoveryCandidate{recovery_id:rid.into(),status:result.map(str::to_owned).unwrap_or_else(|e|format!("Review required: {e}"))});
  }
  d.check()?;Ok(rows)
 }).await.map_err(|e|e.to_string())?
}
#[tauri::command]
pub async fn review_usb_recovery(recovery:tauri::State<'_,std::sync::Arc<crate::recovery_store::AppRecovery>>,session:tauri::State<'_,std::sync::Arc<InstallSession>>,id:String,root:String,recovery_id:String)->Result<InstallReview,String>{
 let recovery=recovery.inner().clone();let session=session.inner().clone();
 tauri::async_runtime::spawn_blocking(move||{
  let volume=select_volume(&id,&root)?;let d=crate::destination::Destination::open(Path::new(&volume.root))?;
  let review=recovery.with_stored(d.root(),&recovery_id,|_,stored|{
   let stage=crate::owned_stage::OwnedStage::reopen(&d,stored)?;
   let (state,required_bytes)=review_resume(&volume,&d,stored,&stage)?;
   if stored.completed()?{return Err("Transaction already verified complete".into())}
   let now=select_volume(&id,&root)?;
   if !same_volume(&volume,&now)||now.free<required_bytes{return Err("USB changed or insufficient recovery space".into())}
   Ok(InstallReview{recovery_id:stored.id.clone(),volume:now,packages:stored.intent.entries.clone(),retirements:stored.intent.retirements.clone(),required_bytes,resume:true,warnings:vec!["Resume only the exact reviewed transaction. Already published packages are verified; unknown files are preserved.".into(),"Publisher signatures and head-unit compatibility are not independently verified.".into()]})
  })?;
  session.remember(review.clone())?;Ok(review)
 }).await.map_err(|e|e.to_string())?
}
fn execute_resume(recovery:&crate::recovery_store::AppRecovery,id:&str,root:&str,recovery_id:&str,canceled:&std::sync::atomic::AtomicBool,progress:&mut impl FnMut(crate::install_transaction::Progress))->Result<crate::install_transaction::Outcome,String>{
 use crate::{destination::Destination,owned_stage::OwnedStage,install_transaction};
 let volume=select_volume(id,root)?;let d=Destination::open(Path::new(&volume.root))?;
 recovery.with_stored(d.root(),recovery_id,|local,stored|{
  let stage=OwnedStage::reopen(&d,stored)?;
  if stored.completed()?{return Err("Transaction already completed; no recovery writes authorized".into())}
  let (_,required)=review_resume(&volume,&d,stored,&stage)?;
  let now=select_volume(id,root)?;
  if !same_volume(&volume,&now)||now.free<required{return Err("USB changed or insufficient recovery space".into())}
  let updates=d.updates().ok_or("Recovery updates directory missing")?;
  let mut guard=||{stage.check(&d)?;stage.review_entries(stored)};
  let result=if retirement_started(&d,&stage,stored)?{install_transaction::Outcome::Complete}else{install_transaction::execute_held(local,&stored.id,d.root(),stage.held(),updates,&mut guard,&usb_inventory::validate_transaction_inventory,&mut |i|stored.read_package(i),canceled,progress)?};
  if result==install_transaction::Outcome::Complete{
   finish_retirement(&d,&stage,stored)?;
   crate::recovery_store::mark_complete(local,&stored.id)?;
   let cleanup=if stored.intent.retirements.is_empty(){stage.compact_completed(&d,stored)}else{usb_inventory::retirement_inventory(&stored.intent,&stored.payload).and_then(|bytes|stage.compact_retirement(&d,stored,&bytes))};
   let cleanup=cleanup.and_then(|_|stage.remove_compacted(&d,stored));
   if let Err(e)=cleanup{eprintln!("[Warning] Completed USB stage retained: {e}");}
   if let Err(e)=crate::recovery_store::reclaim_completed(local){eprintln!("[Warning] Completed local payload retained: {e}");}
  }
  Ok(result)
 })
}
