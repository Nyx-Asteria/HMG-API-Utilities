//! Add-only transaction state model, deliberately not exposed to Tauri.
//! A journal is evidence of intent, never authorization to overwrite/delete.
//! Observation must be supplied by a future validated volume/file-handle adapter.
use std::collections::HashSet;

#[derive(Clone,Debug,PartialEq,Eq)]
pub(crate) struct Entry {
 pub filename:String,pub sha256:String,pub bytes:u64,
}
#[derive(Clone,Debug,PartialEq,Eq)]
pub(crate) struct Journal {
 pub volume_id:String,pub root:String,pub capacity:u64,pub entries:Vec<Entry>,
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum Observed { Missing, Exact, Different, Unreadable }
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum Next {
 // A partial file remains outside HMGAPI/updates; it is never an installable ZIP.
 Stage, Publish, VerifyPublished, PreserveAndReview,
}
#[derive(Clone,Debug,PartialEq,Eq)]
pub(crate) enum Recovery {
 WrongDestination, InvalidJournal, ReviewRequired, Pending(Vec<Next>),
 PackagesVerifiedMetadataPending, Complete,
}
fn valid_name(s:&str)->bool{
 if s.is_empty()||s.len()>255||!s.is_ascii()||!s.to_ascii_lowercase().ends_with(".zip")||
  s.chars().any(|c|c.is_control()||"/\\:<>|\"?*".contains(c)){return false}
 let stem=s.split('.').next().unwrap_or("").trim_end_matches(' ').to_ascii_uppercase();
 !stem.is_empty()&&!["CON","PRN","AUX","NUL"].contains(&stem.as_str())&&
 !(stem.len()==4&&(stem.starts_with("COM")||stem.starts_with("LPT"))&&stem.as_bytes()[3].is_ascii_digit())
}
impl Journal{
 pub(crate) fn validate(&self)->bool{
  let mut names=HashSet::new();let mut total=0u64;
  if self.volume_id.is_empty()||self.root.is_empty()||self.capacity==0||self.entries.is_empty()||self.entries.len()>crate::limits::PACKAGES{return false}
  for e in &self.entries{
   if !valid_name(&e.filename)||!names.insert(e.filename.to_ascii_lowercase())||e.bytes==0||e.bytes>crate::limits::PACKAGE||
    e.sha256.len()!=64||!e.sha256.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)){return false}
   total=match total.checked_add(e.bytes){Some(n)=>n,None=>return false};
  }
  total<=crate::limits::BATCH
 }
}
pub(crate) fn recover(j:&Journal,volume_id:&str,root:&str,capacity:u64,
 observed:&[(Observed,Observed)],metadata:Observed)->Recovery{
 if !j.validate()||observed.len()!=j.entries.len(){return Recovery::InvalidJournal}
 if j.volume_id!=volume_id||j.root!=root||j.capacity!=capacity{return Recovery::WrongDestination}
 // The caller must prove these observations refer to the original journal's files.
 // An exact final file does not grant authority to erase a similarly named partial.
 let mut next=Vec::new();
 for &(staged,final_file) in observed{
  let action=match (staged,final_file){
   (Observed::Different|Observed::Unreadable,_)|(_,Observed::Different|Observed::Unreadable)=>Next::PreserveAndReview,
   (_,Observed::Exact)=>Next::VerifyPublished,
   (Observed::Exact,Observed::Missing)=>Next::Publish,
   (Observed::Missing,Observed::Missing)=>Next::Stage,
  };
  next.push(action);
 }
 if next.contains(&Next::PreserveAndReview)||matches!(metadata,Observed::Different|Observed::Unreadable){return Recovery::ReviewRequired}
 let all_final=next.iter().all(|x|*x==Next::VerifyPublished);
 if all_final{return if metadata==Observed::Exact{Recovery::Complete}else{Recovery::PackagesVerifiedMetadataPending}}
 // Metadata must not claim completion while a package is missing.
 if metadata==Observed::Exact{return Recovery::ReviewRequired}
 Recovery::Pending(next)
}

#[cfg(test)]
mod tests{
 use super::*;
 use std::{fs,io::Write,path::{Path,PathBuf},sync::atomic::{AtomicU64,Ordering}};
 static COUNTER:AtomicU64=AtomicU64::new(0);
 // Tests only: generated private temp directory, never a user-selected drive.
 struct Fixture(PathBuf);
 impl Fixture{
  fn new()->Self{let p=std::env::temp_dir().join(format!("spark-transaction-test-{}-{}",std::process::id(),COUNTER.fetch_add(1,Ordering::Relaxed)));fs::create_dir(&p).unwrap();fs::create_dir(p.join("stage")).unwrap();fs::create_dir(p.join("updates")).unwrap();Self(p)}
  fn p(&self,relative:&str)->PathBuf{self.0.join(relative)}
 }
 impl Drop for Fixture{fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
 fn create(p:&Path,b:&[u8])->std::io::Result<()>{let mut f=fs::OpenOptions::new().create_new(true).write(true).open(p)?;f.write_all(b)?;f.sync_all()}
 fn observe(p:&Path,b:&[u8])->Observed{
  match fs::symlink_metadata(p){
   Ok(m) if m.is_file()&&!m.file_type().is_symlink()=>match fs::read(p){Ok(x) if x==b=>Observed::Exact,Ok(_)=>Observed::Different,Err(_)=>Observed::Unreadable},
   Ok(_)=>Observed::Different,Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Observed::Missing,Err(_)=>Observed::Unreadable
  }
 }
 fn journal()->Journal{Journal{volume_id:"fixture".into(),root:"fixture-root".into(),capacity:1_000_000,entries:vec![Entry{filename:"package.zip".into(),sha256:"a".repeat(64),bytes:7}]}}
 fn state(j:&Journal,f:&Fixture)->Recovery{recover(j,"fixture","fixture-root",1_000_000,&[(observe(&f.p("stage/package.part"),b"package"),observe(&f.p("updates/package.zip"),b"package"))],observe(&f.p("inventory"),b"inventory"))}
 #[test]fn interrupted_lifecycle(){
  let f=Fixture::new();let j=journal();
  create(&f.p("updates/user.txt"),b"preserve").unwrap();
  assert_eq!(state(&j,&f),Recovery::Pending(vec![Next::Stage]));
  create(&f.p("stage/package.part"),b"package").unwrap();
  assert_eq!(state(&j,&f),Recovery::Pending(vec![Next::Publish]));
  // Fixture publication uses create-new, not a production exFAT atomic publish primitive.
  create(&f.p("updates/package.zip"),b"package").unwrap();
  assert_eq!(state(&j,&f),Recovery::PackagesVerifiedMetadataPending);
  create(&f.p("inventory"),b"inventory").unwrap();
  assert_eq!(state(&j,&f),Recovery::Complete);
  assert_eq!(fs::read(f.p("updates/user.txt")).unwrap(),b"preserve");
 }
 #[test]fn collision_never_overwrites(){
  let f=Fixture::new();let j=journal();create(&f.p("updates/package.zip"),b"unknown").unwrap();
  assert!(create(&f.p("updates/package.zip"),b"package").is_err());
  assert_eq!(state(&j,&f),Recovery::ReviewRequired);
  assert_eq!(fs::read(f.p("updates/package.zip")).unwrap(),b"unknown");
 }
 #[test]fn partial_and_wrong_drive(){
  let f=Fixture::new();let j=journal();create(&f.p("stage/package.part"),b"pack").unwrap();
  assert_eq!(state(&j,&f),Recovery::ReviewRequired);
  assert_eq!(recover(&j,"other","fixture-root",1_000_000,&[(Observed::Exact,Observed::Missing)],Observed::Missing),Recovery::WrongDestination);
 }
 #[test]fn journal_and_metadata_validation(){
  let mut j=journal();assert_eq!(recover(&j,"fixture","fixture-root",1_000_000,&[(Observed::Missing,Observed::Missing)],Observed::Exact),Recovery::ReviewRequired);
  j.entries.push(Entry{filename:"PACKAGE.ZIP".into(),sha256:"b".repeat(64),bytes:1});assert!(!j.validate());j.entries.pop();j.entries[0].filename="../escape.zip".into();assert!(!j.validate());
 }
}
