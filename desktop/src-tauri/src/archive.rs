use serde::{Deserialize,Serialize};
use std::{collections::HashSet,io::{Cursor,Read},fs::File};
use sha2::{Digest,Sha256};
use zip::ZipArchive;
use crate::relations::Relation;

const MAX_ARCHIVE:u64=crate::limits::RELEASE;
const MAX_TOTAL:u64=crate::limits::EXPANDED;
const MAX_ENTRIES:usize=32768;
const MAX_METADATA:u64=128*1024;
const MAX_MEMBERS:usize=crate::limits::PACKAGES;
#[derive(Deserialize)]
struct Metadata{id:String,name:String,version:String,hmgapi:String,#[serde(default)] authors:Vec<String>,#[serde(default)] requires:Vec<Relation>,#[serde(default)] conflicts:Vec<Relation>}
#[derive(Clone,Debug,Serialize,Deserialize)]
pub(crate) struct Candidate{pub path:String,pub id:String,pub name:String,pub version:String,pub hmgapi:String,pub sha256:String,pub bytes:usize,pub authors:Vec<String>,pub requires:Vec<Relation>,pub conflicts:Vec<Relation>}
#[derive(Debug,Serialize)]
pub struct Inspection{pub format:String,pub(crate) candidates:Vec<Candidate>,pub warnings:Vec<String>}
fn safe_path(path:&str)->bool{
    let path=path.strip_suffix('/').unwrap_or(path);
    !path.is_empty()&&path.len()<=512&&path.split('/').all(|s|!s.is_empty()&&s!="."&&s!=".."&&!s.ends_with('.')&&!s.ends_with(' ')&&!s.chars().any(|c|c.is_control()||"\\:<>\"|?*".contains(c)))
}
fn inventory(z:&mut ZipArchive<Cursor<&[u8]>>)->Result<Vec<String>,String>{
    if z.len()>MAX_ENTRIES{return Err("Archive entry count exceeds limit".into())}
    let mut names=HashSet::new();let mut files=Vec::new();let mut total=0u64;
    for i in 0..z.len(){
        let f=z.by_index(i).map_err(|e|format!("Unsupported archive entry: {e}"))?;
        let name=f.name();
        if !safe_path(name)||f.enclosed_name().is_none(){return Err(format!("Unsafe archive path: {name}"))}
        if !names.insert(name.trim_end_matches('/').to_ascii_lowercase()){return Err(format!("Duplicate or case-colliding archive path: {name}"))}
        if let Some(mode)=f.unix_mode(){let kind=mode&0o170000;if kind!=0&&kind!=0o100000&&kind!=0o040000{return Err("Archive contains a link or special file".into())}}
        total=total.checked_add(f.size()).ok_or("Archive size overflow")?;if total>MAX_TOTAL{return Err("Expanded archive exceeds inspection limit".into())}
        if !f.is_dir(){files.push(name.to_owned())}
    }
    Ok(files)
}
fn read_member(z:&mut ZipArchive<Cursor<&[u8]>>,name:&str,limit:u64)->Result<Vec<u8>,String>{
    let f=z.by_name(name).map_err(|e|e.to_string())?;
    if f.size()>limit{return Err(format!("Archive member exceeds limit: {name}"))}
    let mut b=Vec::new();f.take(limit+1).read_to_end(&mut b).map_err(|e|format!("Invalid archive member {name}: {e}"))?;
    if b.len() as u64>limit{return Err("Expanded member exceeds limit".into())}Ok(b)
}
fn standalone(bytes:&[u8],path:&str)->Result<Option<Candidate>,String>{
    let mut z=ZipArchive::new(Cursor::new(bytes)).map_err(|e|format!("Invalid ZIP: {e}"))?;
    let files=inventory(&mut z)?;
    if !files.iter().any(|n|n=="mod.json"){return Ok(None)}
    if bytes.len() as u64>crate::limits::PACKAGE{return Err("Standalone package exceeds 256 MiB limit".into())}
    let meta:Metadata=serde_json::from_slice(&read_member(&mut z,"mod.json",MAX_METADATA)?).map_err(|e|format!("Invalid mod.json: {e}"))?;
    if meta.id.trim().is_empty()||meta.name.trim().is_empty()||meta.version.trim().is_empty()||meta.hmgapi.trim().is_empty(){return Err("Incomplete mod.json identity".into())}
    if meta.requires.len()>256||meta.conflicts.len()>256||!meta.requires.iter().chain(&meta.conflicts).all(Relation::validate){return Err("Invalid mod.json dependency or conflict declaration".into())}
    // Read all members for decompression/CRC validation, with bounded total size.
    // Stream decompression/CRC checks into a bounded scratch buffer. Do
    // not allocate an entire expanded member (potentially several GiB).
    let mut remaining=MAX_TOTAL;let mut buf=[0u8;65536];
    for name in files{
        let mut member=z.by_name(&name).map_err(|e|e.to_string())?;
        let declared=member.size();let mut actual=0u64;
        loop{
            let n=member.read(&mut buf).map_err(|e|format!("Invalid archive member {name}: {e}"))?;
            if n==0{break}
            actual=actual.checked_add(n as u64).ok_or("Expanded size overflow")?;
            remaining=remaining.checked_sub(n as u64).ok_or("Expanded archive exceeds inspection limit")?;
            if actual>declared{return Err("Expanded member exceeds declared size".into())}
        }
        if actual!=declared{return Err("Expanded member size mismatch".into())}
    }
    Ok(Some(Candidate{path:path.into(),id:meta.id,name:meta.name,version:meta.version,hmgapi:meta.hmgapi,sha256:format!("{:x}",Sha256::digest(bytes)),bytes:bytes.len(),authors:meta.authors,requires:meta.requires,conflicts:meta.conflicts}))
}
// Official framework release layout (Open-HMG v1.1.0 tools/mkrelease.sh).
// Structural and manifest-file digest checks are not ECDSA authentication.
pub(crate) fn framework_update(bytes:&[u8])->Result<Option<Candidate>,String>{
    if bytes.len() as u64>MAX_ARCHIVE{return Err("ZIP exceeds inspection limit".into())}
    let mut z=ZipArchive::new(Cursor::new(bytes)).map_err(|e|e.to_string())?;
    let files=inventory(&mut z)?;
    let versions:Vec<_>=files.iter().filter(|p|p.as_str()=="VERSION"||p.split('/').count()==2&&p.ends_with("/VERSION")).collect();
    if versions.len()!=1{return Ok(None)}
    let version_path=versions[0];
    let prefix=version_path.strip_suffix("VERSION").unwrap_or("");
    let install=format!("{prefix}install.sh");let manifest=format!("{prefix}META-HMGAPI/manifest.json");let signature=format!("{prefix}META-HMGAPI/signature");
    if ![&install,&manifest,&signature].iter().all(|p|files.contains(*p)){return Ok(None)}
    if bytes.len() as u64>crate::limits::PACKAGE{return Err("Framework update exceeds package size limit".into())}
    if files.iter().any(|p|!p.starts_with(prefix)||p==&format!("{prefix}mod.json")){return Err("Mixed framework archive layout".into())}
    let version=String::from_utf8(read_member(&mut z,version_path,1024)?).map_err(|e|e.to_string())?.trim().to_owned();
    if version.is_empty()||version.len()>256||version.chars().any(char::is_control){return Err("Invalid framework VERSION".into())}
    if !prefix.is_empty()&&prefix!=format!("hmgapi-{version}/"){return Err("Framework folder differs from VERSION".into())}
    let meta:serde_json::Value=serde_json::from_slice(&read_member(&mut z,&manifest,MAX_METADATA)?).map_err(|e|e.to_string())?;
    if meta["format"].as_u64()!=Some(1)||meta["id"].as_str()!=Some("hmgapi")||meta["version"].as_str()!=Some(version.as_str())||meta["uuid"].as_str()!=Some("7c8adfcb-bf60-88ac-9389-62e9d43728e1")||meta["key"].as_str().is_none_or(str::is_empty){return Err("Unexpected framework signing metadata".into())}
    if read_member(&mut z,&signature,MAX_METADATA)?.is_empty(){return Err("Missing framework signature bytes".into())}
    let hashes=meta["files"].as_object().ok_or("Missing framework file manifest")?;
    let mut count=0;let mut remaining=MAX_TOTAL;let mut buf=[0u8;65536];
    for name in &files{
        if name==&manifest||name==&signature{continue}
        let relative=name.strip_prefix(prefix).ok_or("Unexpected framework member")?;
        let expected=hashes.get(relative).and_then(|v|v.as_str()).ok_or("Unlisted framework file")?;
        let mut member=z.by_name(name).map_err(|e|e.to_string())?;let declared=member.size();let mut actual=0u64;let mut hash=Sha256::new();
        loop{let n=member.read(&mut buf).map_err(|e|e.to_string())?;if n==0{break}actual=actual.checked_add(n as u64).ok_or("Expanded size overflow")?;remaining=remaining.checked_sub(n as u64).ok_or("Expanded framework exceeds limit")?;if actual>declared{return Err("Framework member exceeds declared size".into())}hash.update(&buf[..n]);}
        if actual!=declared||format!("{:x}",hash.finalize())!=expected{return Err("Framework file digest mismatch".into())}
        count+=1;
    }
    if count!=hashes.len(){return Err("Missing framework manifest files".into())}
    Ok(Some(Candidate{path:"(archive root)".into(),id:"hmgapi".into(),name:"HMG-API".into(),version,hmgapi:"*".into(),sha256:format!("{:x}",Sha256::digest(bytes)),bytes:bytes.len(),authors:vec!["Open-HMG".into()],requires:vec![],conflicts:vec![]}))
}
fn wrapper_path(name:&str)->bool{
    let p:Vec<_>=name.split('/').collect();
    (p.len()==3&&p[0].eq_ignore_ascii_case("HMGAPI")&&p[1].eq_ignore_ascii_case("updates")&&p[2].to_ascii_lowercase().ends_with(".zip")) || (p.len()==4&&p[0].eq_ignore_ascii_case("hmg-api")&&p[1].eq_ignore_ascii_case("app")&&p[2].eq_ignore_ascii_case("updates")&&p[3].to_ascii_lowercase().ends_with(".zip"))
}
pub(crate) fn inspect(bytes:&[u8])->Result<Inspection,String>{
    if let Some(c)=framework_update(bytes)?{return Ok(Inspection{format:"framework update candidate".into(),candidates:vec![c],warnings:vec!["Structural recognition only; publisher signature and compatibility not verified.".into()]})}
    inspect_selected(bytes,None)
}
pub(crate) fn inspect_selected(bytes:&[u8],declared:Option<&[String]>)->Result<Inspection,String>{
    if bytes.len() as u64>MAX_ARCHIVE{return Err("ZIP exceeds 512 MiB inspection limit".into())}
    if declared.is_none_or(|p|p.is_empty()){
        if let Some(c)=standalone(bytes,"(archive root)")?{return Ok(Inspection{format:"standalone candidate".into(),candidates:vec![c],warnings:vec!["Structural recognition only; publisher signature and compatibility not verified.".into()]})}
        if declared.is_some(){return Err("Declared standalone archive has no root mod.json".into())}
    }
    let mut z=ZipArchive::new(Cursor::new(bytes)).map_err(|e|e.to_string())?;
    let files=inventory(&mut z)?;
    let paths:Vec<&String>=match declared{
        Some(paths)=>{
            let mut seen=HashSet::new();
            for p in paths{
                if !safe_path(p)||!files.contains(p)||!seen.insert(p.to_ascii_lowercase()){return Err(format!("Missing, duplicate or unsafe declared archive member: {p}"))}
            }
            paths.iter().collect()
        },
        None=>files.iter().filter(|n|wrapper_path(n)).collect()
    };
    if paths.len()>MAX_MEMBERS{return Err("Too many nested candidate packages".into())}
    let mut candidates=Vec::new();let mut warnings=vec!["Structural recognition only; publisher signature and compatibility not verified.".into()];
    let mut ids=HashSet::new();
    for name in paths{let b=read_member(&mut z,name,crate::limits::PACKAGE)?;match standalone(&b,name){
        Ok(Some(c))=>{if !ids.insert(c.id.to_ascii_lowercase()){warnings.push(format!("Duplicate package identity: {}",c.id));}candidates.push(c);},
        Ok(None)=>warnings.push(format!("{name}: no root mod.json")),
        Err(e)=>warnings.push(format!("{name}: {e}"))
    }}
    let format=match candidates.len(){0=>"unrecognized",1=>"wrapper candidate",_=>"bundle candidate"};
    Ok(Inspection{format:format.into(),candidates,warnings})
}
// Extract one exact, already-reviewed member without repackaging the signed ZIP.
pub(crate) fn exact_package_bytes(bytes:&[u8],member:Option<&str>)->Result<(Vec<u8>,Candidate),String>{
    if bytes.len() as u64>MAX_ARCHIVE{return Err("ZIP exceeds 512 MiB inspection limit".into())}
    let package=if let Some(name)=member{
        let mut z=ZipArchive::new(Cursor::new(bytes)).map_err(|e|e.to_string())?;
        let files=inventory(&mut z)?;
        if !safe_path(name)||!files.iter().any(|x|x==name){return Err("Reviewed archive member missing or unsafe".into())}
        read_member(&mut z,name,crate::limits::PACKAGE)?
    }else{if bytes.len() as u64>crate::limits::PACKAGE{return Err("Standalone package exceeds 256 MiB limit".into())}bytes.to_vec()};
    let candidate=standalone(&package,"(archive root)")?.ok_or("Reviewed package no longer has root mod.json")?;
    Ok((package,candidate))
}
#[tauri::command]
pub async fn inspect_local_archive()->Result<Option<Inspection>,String>{
    tauri::async_runtime::spawn_blocking(||{
        let Some(path)=rfd::FileDialog::new().add_filter("ZIP archive",&["zip"]).pick_file()else{return Ok(None)};
        let f=File::open(path).map_err(|e|e.to_string())?;
        let mut bytes=Vec::new();f.take(MAX_ARCHIVE+1).read_to_end(&mut bytes).map_err(|e|e.to_string())?;
        inspect(&bytes).map(Some)
    }).await.map_err(|e|e.to_string())?
}
#[cfg(test)]
mod tests{
 use super::*;use std::io::Write;
 fn zip(entries:&[(&str,&[u8])])->Vec<u8>{let mut w=zip::ZipWriter::new(Cursor::new(Vec::new()));for (name,b) in entries{w.start_file(*name,zip::write::SimpleFileOptions::default()).unwrap();w.write_all(b).unwrap();}w.finish().unwrap().into_inner()}
 fn package()->Vec<u8>{zip(&[("mod.json",br#"{"id":"example","name":"Example","version":"1.0","hmgapi":">=1.0"}"#)])}
 #[test]fn framework_update_structure_and_digests(){
  let version=b"1.1.0";let install=b"installer";
  let meta=serde_json::json!({"format":1,"id":"hmgapi","version":"1.1.0","uuid":"7c8adfcb-bf60-88ac-9389-62e9d43728e1","key":"fixture-only","files":{"VERSION":format!("{:x}",Sha256::digest(version)),"install.sh":format!("{:x}",Sha256::digest(install))}});
  let m=serde_json::to_vec(&meta).unwrap();
  let make=|script:&[u8]|zip(&[("hmgapi-1.1.0/VERSION",version),("hmgapi-1.1.0/install.sh",script),("hmgapi-1.1.0/META-HMGAPI/manifest.json",&m),("hmgapi-1.1.0/META-HMGAPI/signature",b"fixture")]);
  let b=make(install);let c=framework_update(&b).unwrap().unwrap();assert_eq!(c.id,"hmgapi");assert_eq!(c.version,"1.1.0");assert_eq!(c.sha256,format!("{:x}",Sha256::digest(&b)));
  assert!(framework_update(&make(b"tampered")).is_err());assert!(framework_update(&package()).unwrap().is_none());
 }
 #[test]fn standalone_recognition(){assert_eq!(inspect(&package()).unwrap().candidates[0].id,"example");}
 #[test]fn nested_preserves_digest(){let p=package();let w=zip(&[("HMGAPI/updates/example.zip",&p)]);let i=inspect(&w).unwrap();assert_eq!(i.candidates[0].sha256,format!("{:x}",Sha256::digest(&p)));}
 #[test]fn declared_member(){
  let p=package();let w=zip(&[("custom/example.zip",&p),("unrelated.zip",b"not a zip")]);
  assert!(inspect(&w).unwrap().candidates.is_empty());
  let i=inspect_selected(&w,Some(&["custom/example.zip".into()])).unwrap();
  assert_eq!(i.candidates[0].sha256,format!("{:x}",Sha256::digest(&p)));
  assert!(inspect_selected(&w,Some(&["missing.zip".into()])).is_err());
  assert!(inspect_selected(&w,Some(&[])).is_err());
 }
 #[test]fn exact_extraction(){
  let p=package();let w=zip(&[("custom/example.zip",&p),("other.zip",b"unrelated")]);
  let (bytes,c)=exact_package_bytes(&w,Some("custom/example.zip")).unwrap();
  assert_eq!(bytes,p);assert_eq!(c.id,"example");
  assert_eq!(exact_package_bytes(&p,None).unwrap().0,p);
  assert!(exact_package_bytes(&w,Some("other.zip")).is_err());
  assert!(exact_package_bytes(&w,Some("../example.zip")).is_err());
  assert!(exact_package_bytes(&w,None).is_err());
 }
 #[test]fn legacy_wrapper(){let p=package();let w=zip(&[("hmg-api/app/updates/example.zip",&p)]);assert_eq!(inspect(&w).unwrap().candidates[0].sha256,format!("{:x}",Sha256::digest(&p)));}
 #[test]fn rejects_unsafe(){assert!(!safe_path("../x"));assert!(!safe_path("a\\x"));assert!(inspect(&zip(&[("../x",b"x")])).is_err());}
 #[test]fn unknown_zip(){assert!(inspect(&zip(&[("README.txt",b"hi")])).unwrap().candidates.is_empty());}
}
