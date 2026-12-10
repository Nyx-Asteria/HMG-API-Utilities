//! Persistent package references, independent of USB and downloaded archives.
use serde::{Deserialize,Serialize};
use std::{fs,io::Write,path::{Path,PathBuf},sync::Mutex,collections::HashSet};
pub(crate) struct CollectionStore(pub Mutex<PathBuf>);
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq,Hash)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
pub(crate) struct Member{repository:String,package_id:String,#[serde(default)]tag:Option<String>}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Collection{name:String,#[serde(default)]author:String,members:Vec<Member>}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Collections{schema_version:u32,collections:Vec<Collection>}
impl Default for Collections{fn default()->Self{Self{schema_version:1,collections:vec![]}}}
fn field(s:&str,max:usize)->bool{!s.trim().is_empty()&&s==s.trim()&&s.len()<=max&&!s.chars().any(char::is_control)}
fn validate(c:&Collections)->Result<(),String>{
 if c.schema_version!=1||c.collections.len()>256{return Err("Unsupported collection schema or limit".into())}
 let mut names=HashSet::new();
 for group in &c.collections{
  if !field(&group.name,100)||!names.insert(group.name.to_lowercase())||group.members.len()>256||(!group.author.is_empty()&&!field(&group.author,100)){return Err("Invalid or duplicate collection name, or member limit exceeded".into())}
  let mut members=HashSet::new();
  for m in &group.members{
   if crate::sources::key(&format!("https://github.com/{}",m.repository))?!=m.repository||!field(&m.package_id,128)||!m.package_id.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-".contains(&b))||m.tag.as_deref().is_some_and(|t|!field(t,256))||!members.insert((&m.repository,&m.package_id)){return Err("Invalid or duplicate collection member".into())}
  }
 }Ok(())
}
fn read(path:&Path)->Result<Collections,String>{
 match fs::metadata(path){
  Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(Collections::default()),
  Err(e)=>Err(e.to_string()),
  Ok(m)=>{if !m.is_file()||m.len()>32*1024*1024{return Err("Invalid collection store".into())}
   let c=serde_json::from_slice(&fs::read(path).map_err(|e|e.to_string())?).map_err(|e|format!("Invalid collection store: {e}"))?;validate(&c)?;Ok(c)}
 }
}
fn save(path:&Path,expected:&Collections,next:&Collections)->Result<(),String>{
 validate(next)?;if &read(path)?!=expected{return Err("Collections changed; reload before editing".into())}
 let bytes=serde_json::to_vec_pretty(next).map_err(|e|e.to_string())?;
 if bytes.len()>32*1024*1024{return Err("Collection storage limit exceeded".into())}
 let dir=path.parent().ok_or("Missing collection directory")?;fs::create_dir_all(dir).map_err(|e|e.to_string())?;
 let mut tmp=tempfile::NamedTempFile::new_in(dir).map_err(|e|e.to_string())?;
 tmp.write_all(&bytes).and_then(|_|tmp.as_file().sync_all()).map_err(|e|e.to_string())?;
 tmp.persist(path).map_err(|e|e.to_string())?;Ok(())
}
#[tauri::command]
pub(crate) fn load_collections(store:tauri::State<'_,CollectionStore>)->Result<Collections,String>{read(&store.0.lock().map_err(|e|e.to_string())?)}
#[tauri::command]
pub(crate) fn save_collections(store:tauri::State<'_,CollectionStore>,expected:Collections,next:Collections)->Result<Collections,String>{save(&store.0.lock().map_err(|e|e.to_string())?,&expected,&next)?;Ok(next)}
#[cfg(test)]
mod tests{
 use super::*;
 fn fixture()->Collections{Collections{schema_version:1,collections:vec![Collection{name:"Daily".into(),author:"".into(),members:vec![Member{repository:"owner/repo".into(),package_id:"comfort".into(),tag:None}]}]}}
 #[test]fn persists_and_checks_stale_changes(){let d=tempfile::tempdir().unwrap();let p=d.path().join("collections.json");let empty=read(&p).unwrap();let c=fixture();save(&p,&empty,&c).unwrap();assert_eq!(read(&p).unwrap(),c);assert!(save(&p,&empty,&empty).is_err());}
 #[test]fn legacy_collection_and_member_pin_roundtrip(){
 let mut c:Collections=serde_json::from_str(r#"{"schema_version":1,"collections":[{"name":"Daily","members":[{"repository":"owner/repo","packageId":"comfort"}]}]}"#).unwrap();
 assert!(c.collections[0].author.is_empty());c.collections[0].author="Fizzy".into();c.collections[0].members[0].tag=Some("v2.0.0".into());
 let d=tempfile::tempdir().unwrap();let p=d.path().join("collections.json");save(&p,&Collections::default(),&c).unwrap();assert_eq!(read(&p).unwrap(),c);
 }
 #[test]fn duplicates_and_corruption_preserved(){let d=tempfile::tempdir().unwrap();let p=d.path().join("collections.json");let mut c=fixture();c.collections.push(c.collections[0].clone());assert!(validate(&c).is_err());fs::write(&p,b"bad").unwrap();assert!(save(&p,&Collections::default(),&fixture()).is_err());assert_eq!(fs::read(&p).unwrap(),b"bad");}
}
