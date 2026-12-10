//! Pure transfer planning. No filesystem operations or execution authority.
use serde::Serialize;
use std::collections::HashSet;

#[derive(Clone,Debug,PartialEq,Eq)]
pub(crate) enum Lock { Locked, Unlocked, Unknown }
#[derive(Clone,Debug)]
pub(crate) struct Existing {
 pub filename:String, pub id:Option<String>, pub version:Option<String>,
 pub sha256:Option<String>, pub lock:Lock,
}
#[derive(Clone,Debug,PartialEq,Eq)]
pub(crate) enum Intent { AddPreferred, AddHistorical, Update }
#[derive(Clone,Debug)]
pub(crate) struct Incoming {
 pub filename:String,pub id:String,pub version:String,pub sha256:String,pub bytes:u64,
 pub intent:Intent,
 // Only the resolver may establish which exact prior build is superseded.
 pub supersedes:Option<String>,
}
#[derive(Debug,Serialize)]
pub(crate) struct Step {
 pub filename:String,pub id:String,pub version:String,pub action:String,
 pub lock_new:bool,pub preserve:Vec<String>,pub retire_after_verified_commit:Vec<String>,
 pub reason:Option<String>,
}
#[derive(Debug,Serialize)]
pub(crate) struct Plan {
 pub steps:Vec<Step>,pub required_bytes:u64,pub free_bytes:u64,pub blockers:Vec<String>,
 pub executable:bool,
}
fn digest(s:&str)->bool{s.len()==64&&s.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))}
fn filename(s:&str)->bool{
 if s.is_empty()||s.len()>255||!s.is_ascii()||!s.to_ascii_lowercase().ends_with(".zip")||s.chars().any(|c|c.is_control()||"/\\:<>|\"?*".contains(c)){return false}
 let stem=s.split('.').next().unwrap_or("").trim_end_matches(' ').to_ascii_uppercase();
 !stem.is_empty()&&!["CON","PRN","AUX","NUL"].contains(&stem.as_str())&&!(stem.len()==4&&(stem.starts_with("COM")||stem.starts_with("LPT"))&&stem.as_bytes()[3].is_ascii_digit())
}
// Replacement must refer to an exact older build, not just a different ZIP.
pub(crate) fn verify_update_target(existing:&[Existing],incoming:&Incoming)->Result<(),String>{
 let hash=incoming.supersedes.as_deref().ok_or("Missing superseded build")?;
 let matches:Vec<_>=existing.iter().filter(|e|e.id.as_deref()==Some(incoming.id.as_str())&&e.sha256.as_deref()==Some(hash)).collect();
 if matches.len()!=1{return Err("Superseded build missing or ambiguous".into())}
 let old=matches[0].version.as_deref().ok_or("Unknown installed version")?;
 if crate::version_match::compare_versions(&incoming.version,old)!=Some(std::cmp::Ordering::Greater){return Err("Replacement is not a verified newer version".into())}
 Ok(())
}
fn valid(i:&Incoming)->bool{
 filename(&i.filename)&&!i.id.is_empty()&&i.id.len()<=128&&i.id.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-".contains(&b))&&!i.version.trim().is_empty()&&i.version.len()<=256&&!i.version.chars().any(char::is_control)&&digest(&i.sha256)&&i.bytes>0
}
pub(crate) fn plan(existing:&[Existing],incoming:&[Incoming],free:u64,complete:bool,metadata_valid:bool,coexistence_verified:bool)->Plan{
 let mut p=Plan{steps:vec![],required_bytes:0,free_bytes:free,blockers:vec![],executable:false};
 if !complete{p.blockers.push("Inventory incomplete; rescan before planning transfers".into())}
 if !metadata_valid{p.blockers.push("Inventory metadata invalid; preserve existing files".into())}
 let mut names=HashSet::new();for e in existing{if !names.insert(e.filename.to_ascii_lowercase()){p.blockers.push("Existing filenames collide by case".into());}}
 let mut targets=HashSet::new();let mut ids=HashSet::new();let mut hashes=HashSet::new();
 for i in incoming{
  let mut s=Step{filename:i.filename.clone(),id:i.id.clone(),version:i.version.clone(),action:"copy".into(),lock_new:i.intent==Intent::AddHistorical,preserve:vec![],retire_after_verified_commit:vec![],reason:None};
  let mut fail=None;
  if !valid(i){fail=Some("Invalid incoming identity, filename, digest or size");}
  else if !hashes.insert(i.sha256.clone()){s.action="duplicate_request".into();}
  else if !ids.insert(i.id.to_ascii_lowercase()){fail=Some("Multiple different incoming builds for one package require separate review");}
  else {
   let related:Vec<_>=existing.iter().filter(|e|e.id.as_deref().is_some_and(|id|id.eq_ignore_ascii_case(&i.id))).collect();
   s.preserve=related.iter().map(|e|e.filename.clone()).collect();
   if related.iter().any(|e|e.version.as_deref()==Some(i.version.as_str())&&e.sha256.as_deref()!=Some(i.sha256.as_str())){fail=Some("Same package version has different or unknown bytes");}
   else if related.iter().any(|e|e.sha256.as_deref()==Some(i.sha256.as_str())){s.action="already_present".into();if s.lock_new{s.reason=Some("Existing build requires explicit lock review; no metadata mutation planned".into());}}
   else if names.contains(&i.filename.to_ascii_lowercase())||!targets.insert(i.filename.to_ascii_lowercase()){fail=Some("Destination filename occupied; never overwrite");}
   else {
    if i.intent==Intent::Update{
     if verify_update_target(existing,i).is_err(){fail=Some("Replacement must identify an exact older build");}
     match &i.supersedes{
      Some(hash) if digest(hash)=> {
       let matching:Vec<_>=related.iter().filter(|e|e.sha256.as_ref()==Some(hash)).collect();
       if matching.len()!=1{fail=Some("Exact superseded build is missing or ambiguous");}
       else if matching[0].lock==Lock::Unlocked{
        s.retire_after_verified_commit.push(matching[0].filename.clone());
        s.preserve.retain(|n|n!=&matching[0].filename);
       }
      },
      _=>fail=Some("Update requires resolver-confirmed exact superseded build"),
     }
    }
    if !related.is_empty()&&!coexistence_verified{fail=Some("Multiple-version coexistence not verified; preserve existing builds");}
    if fail.is_none(){match p.required_bytes.checked_add(i.bytes){Some(n)=>p.required_bytes=n,None=>fail=Some("Transfer byte count overflow")}}
   }
  }
  if let Some(reason)=fail{s.action="blocked".into();s.reason=Some(reason.into());s.retire_after_verified_commit.clear();s.preserve=existing.iter().filter(|e|e.id.as_deref().is_some_and(|id|id.eq_ignore_ascii_case(&i.id))).map(|e|e.filename.clone()).collect();p.blockers.push(format!("{}: {reason}",i.filename));}
  p.steps.push(s);
 }
 // Conservative allowance for metadata, allocation overhead and staging bookkeeping.
 if p.required_bytes>0{p.required_bytes=p.required_bytes.saturating_add(2*1024*1024);}
 if p.required_bytes>free{p.blockers.push("Insufficient free space without deleting existing files".into());}
 // This preview is never permission to execute, even with no blockers.
 p
}
#[cfg(test)]
mod tests{
 use super::*;
 fn old(lock:Lock)->Existing{Existing{filename:"example-1.zip".into(),id:Some("example".into()),version:Some("1".into()),sha256:Some("a".repeat(64)),lock}}
 fn new()->Incoming{Incoming{filename:"example-2.zip".into(),id:"example".into(),version:"2".into(),sha256:"b".repeat(64),bytes:100,intent:Intent::Update,supersedes:Some("a".repeat(64))}}
 fn run(e:&[Existing],i:&[Incoming])->Plan{plan(e,i,10*1024*1024,true,true,true)}
 #[test]fn locked_and_unknown_preserved(){for lock in [Lock::Locked,Lock::Unknown]{let p=run(&[old(lock)],&[new()]);assert!(p.blockers.is_empty());assert_eq!(p.steps[0].preserve.len(),1);assert!(p.steps[0].retire_after_verified_commit.is_empty());assert!(!p.executable);}}
 #[test]fn unlocked_retirement_only_after_commit(){let p=run(&[old(Lock::Unlocked)],&[new()]);assert_eq!(p.steps[0].retire_after_verified_commit,vec!["example-1.zip"]);}
 #[test]fn exact_duplicate(){let mut i=new();i.sha256="a".repeat(64);i.version="1".into();let p=run(&[old(Lock::Locked)],&[i]);assert_eq!(p.steps[0].action,"already_present");assert_eq!(p.required_bytes,0);}
 #[test]fn filename_collision(){let mut i=new();i.filename="EXAMPLE-1.ZIP".into();assert_eq!(run(&[old(Lock::Locked)],&[i]).steps[0].action,"blocked");}
 #[test]fn same_version_different_hash(){let mut i=new();i.version="1".into();assert_eq!(run(&[old(Lock::Unlocked)],&[i]).steps[0].action,"blocked");}
 #[test]fn no_coexistence(){assert!(!plan(&[old(Lock::Unlocked)],&[new()],10_000_000,true,true,false).blockers.is_empty());}
 #[test]fn space_and_corruption(){assert!(!plan(&[],&[new()],0,false,false,false).blockers.is_empty());}
 #[test]fn refuses_downgrade_and_unknown_update(){let mut i=new();i.version="0.9".into();assert!(!run(&[old(Lock::Unlocked)],std::slice::from_ref(&i)).blockers.is_empty());i.version="main".into();assert!(!run(&[old(Lock::Unlocked)],&[i]).blockers.is_empty());}
 #[test]fn historical_locks(){let mut i=new();i.intent=Intent::AddHistorical;i.supersedes=None;assert!(run(&[],&[i]).steps[0].lock_new);}
 #[test]fn unknown_file_collision(){let e=Existing{filename:"example-2.zip".into(),id:None,version:None,sha256:None,lock:Lock::Unknown};let mut i=new();i.intent=Intent::AddPreferred;assert_eq!(run(&[e],&[i]).steps[0].action,"blocked");}
 #[test]fn unsafe_filename(){let mut i=new();i.filename="../escape.zip".into();assert_eq!(run(&[],&[i]).steps[0].action,"blocked");}
}
