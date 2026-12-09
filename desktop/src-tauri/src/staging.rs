//! Local staging only. No removable-media paths or write authority.
use crate::{sources::{ResolvedTransfer,release_asset_client,download_release_asset},transfer_plan::Incoming,archive};
use serde::Serialize;
use sha2::{Digest,Sha256};
use std::{collections::BTreeMap,fs,io::{Read,Write},path::{Path,PathBuf}};
const MAX_BATCH:u64=crate::limits::BATCH;
#[derive(Debug,Serialize)]
pub(crate) struct StagedSummary{
 pub id:String,pub version:String,pub sha256:String,pub bytes:u64,
 pub publisher_digest_verified:bool,
}
pub(crate) struct StagedFile{pub index:usize,pub path:PathBuf,pub summary:StagedSummary}
pub(crate) struct StagedBatch{_directory:tempfile::TempDir,pub files:Vec<StagedFile>}
impl StagedBatch{
 // An owned batch is the only source of staged paths. Recheck bytes at handoff.
 pub(crate) fn read_verified(&self,index:usize)->Result<Vec<u8>,String>{
  let file=self.files.iter().find(|f|f.index==index).ok_or("Missing staged package")?;
  verify_file(&file.path,&file.summary.sha256,file.summary.bytes)?;
  let mut bytes=Vec::new();
  fs::File::open(&file.path).map_err(|e|e.to_string())?.take(file.summary.bytes+1).read_to_end(&mut bytes).map_err(|e|e.to_string())?;
  if bytes.len() as u64!=file.summary.bytes||digest(&bytes)!=file.summary.sha256{return Err("Staged bytes changed during handoff".into())}
  Ok(bytes)
 }
}
fn digest(b:&[u8])->String{format!("{:x}",Sha256::digest(b))}
fn check_identity(c:&archive::Candidate,i:&Incoming,r:&ResolvedTransfer)->Result<(),String>{
 if c.id!=i.id||c.version!=i.version||c.sha256!=i.sha256||c.bytes as u64!=i.bytes||
    c.id!=r.id||c.version!=r.version||c.sha256!=r.sha256||c.hmgapi!=r.hmgapi{
  return Err("Re-fetched package differs from reviewed identity, version, size or SHA-256".into())
 }
 Ok(())
}
fn verify_file(path:&Path,expected:&str,size:u64)->Result<(),String>{
 let meta=fs::symlink_metadata(path).map_err(|e|e.to_string())?;
 if !meta.is_file()||meta.file_type().is_symlink()||meta.len()!=size{return Err("Staged file type or size mismatch".into())}
 let mut f=fs::File::open(path).map_err(|e|e.to_string())?;
 let mut hash=Sha256::new();let mut buf=[0u8;65536];let mut total=0u64;
 loop{let n=f.read(&mut buf).map_err(|e|e.to_string())?;if n==0{break}total+=n as u64;if total>size{return Err("Staged file grew during verification".into())}hash.update(&buf[..n]);}
 if total!=size||format!("{:x}",hash.finalize())!=expected{return Err("Staged file SHA-256 mismatch".into())}
 Ok(())
}
fn write_exact(dir:&Path,index:usize,bytes:&[u8],expected:&str)->Result<PathBuf,String>{
 // Never derive a staging path from publisher-controlled filenames.
 let path=dir.join(format!("package-{index:03}.zip"));
 if digest(bytes)!=expected{return Err("Package SHA-256 mismatch before staging".into())}
 let mut f=fs::OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e|e.to_string())?;
 f.write_all(bytes).and_then(|_|f.sync_all()).map_err(|e|e.to_string())?;drop(f);
 verify_file(&path,expected,bytes.len() as u64)?;
 Ok(path)
}
pub(crate) async fn stage(incoming:&[Incoming],resolved:&[ResolvedTransfer],indices:&[usize])->Result<StagedBatch,String>{
 if incoming.len()!=resolved.len()||indices.len()>crate::limits::PACKAGES{return Err("Invalid staging selection".into())}
 let mut groups:BTreeMap<(String,String,String),Vec<usize>>=BTreeMap::new();
 let mut total=0u64;let mut seen=std::collections::HashSet::new();
 for &index in indices{
  if !seen.insert(index){return Err("Duplicate staging selection".into())}
  let i=incoming.get(index).ok_or("Missing incoming package")?;let r=resolved.get(index).ok_or("Missing origin")?;
  total=total.checked_add(i.bytes).ok_or("Staging size overflow")?;
  groups.entry((r.repository.clone(),r.tag.clone(),r.asset.clone())).or_default().push(index);
 }
 if total>MAX_BATCH{return Err("Selected packages exceed 2 GiB local staging limit".into())}
 let mut downloads=0u64;
 for group in groups.values(){
  let r=&resolved[group[0]];
  downloads=downloads.checked_add(r.asset_metadata.size).ok_or("Download size overflow")?;
  if group.iter().any(|&n|resolved[n].asset_sha256!=r.asset_sha256||resolved[n].asset_metadata!=r.asset_metadata){return Err("Inconsistent reviewed archive identity".into())}
 }
 if downloads>MAX_BATCH{return Err("Selected archives exceed 2 GiB download limit".into())}
 let dir=tempfile::Builder::new().prefix("spark-verify-").tempdir().map_err(|e|e.to_string())?;
 let client=release_asset_client()?;let mut files=Vec::new();
 for ((repo,tag,_),group) in groups{
  let r=&resolved[group[0]];
  let (bytes,hash,publisher_digest_verified)=download_release_asset(&client,&repo,&tag,&r.asset_metadata).await?;
  if hash!=r.asset_sha256{return Err("Release archive changed since inspection; refresh and review again".into())}
  for index in group{
   let i=&incoming[index];let r=&resolved[index];
   let (package,c)=if r.repository=="open-hmg/hmg-api"&&r.id=="hmgapi"&&r.member.is_none()&&r.asset.starts_with("hmgapi-")&&r.asset.ends_with("-update.zip"){
    let c=archive::framework_update(&bytes)?.ok_or("Not a recognized framework update")?;(bytes.clone(),c)
   }else{archive::exact_package_bytes(&bytes,r.member.as_deref())?};
   check_identity(&c,i,r)?;
   let path=write_exact(dir.path(),index,&package,&i.sha256)?;
   files.push(StagedFile{index,path,summary:StagedSummary{id:i.id.clone(),version:i.version.clone(),sha256:i.sha256.clone(),bytes:i.bytes,publisher_digest_verified}});
  }
 }
 // Verify all staged files again before handing ownership to any future writer.
 for file in &files{verify_file(&file.path,&file.summary.sha256,file.summary.bytes)?;}
 Ok(StagedBatch{_directory:dir,files})
}
#[cfg(test)]mod tests{use super::*;
 #[test]fn exact_staging(){let d=tempfile::tempdir().unwrap();let b=b"preserve exact bytes";let h=digest(b);let p=write_exact(d.path(),0,b,&h).unwrap();assert_eq!(fs::read(&p).unwrap(),b);assert!(write_exact(d.path(),0,b,&h).is_err());fs::write(&p,b"modified").unwrap();assert!(verify_file(&p,&h,b.len() as u64).is_err());}
 #[test]fn wrong_digest_no_file(){let d=tempfile::tempdir().unwrap();assert!(write_exact(d.path(),0,b"x",&"0".repeat(64)).is_err());assert_eq!(fs::read_dir(d.path()).unwrap().count(),0);}
}
