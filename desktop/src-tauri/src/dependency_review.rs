//! Read-only relation review over exact inspected candidates and USB inventory.
//! The head unit's installed state is not available. USB provenance claims are not trusted.
use crate::{relations::Relation,version_match::satisfies};
use serde::Serialize;
use std::collections::{BTreeSet,HashSet};
#[derive(Clone,Debug,Serialize,PartialEq,Eq,PartialOrd,Ord)]
pub(crate) struct BundleKey{
 pub repository:String,pub tag:String,pub asset:String,pub asset_sha256:String
}
#[derive(Clone,Debug)]
pub(crate) struct Origin{pub repository:String,pub bundle:Option<BundleKey>,pub member:Option<String>}
#[derive(Clone,Debug)]
pub(crate) struct Package{
 pub id:String,pub version:String,pub sha256:String,pub origin:Option<Origin>,
 pub requires:Vec<Relation>,pub conflicts:Vec<Relation>,pub selected:bool,
}
#[derive(Debug,Serialize)]
pub(crate) struct Finding{pub owner:String,pub relation:String,pub status:String,pub message:String,pub blocking:bool}
pub(crate) fn bundled(r:&Relation)->bool{matches!(r,Relation::Object{bundled:Some(true),..})}
fn describe(r:&Relation)->String{
 let (id,v)=r.parts();let mut s=id.to_owned();if let Some(v)=v{s.push(' ');s.push_str(v);}
 if let Relation::Object{repository,bundled,..}=r{
  if let Some(repo)=repository{s.push_str(" from ");s.push_str(repo);}
  if *bundled==Some(true){s.push_str(" in the same bundle");}
 }
 s
}
fn scope(owner:&Package,target:&Package,r:&Relation)->Option<bool>{
 if let Relation::Object{repository:Some(url),..}=r{
  let repo=crate::sources::key(url).ok()?;
  if target.origin.as_ref()?.repository!=repo{return Some(false)}
 }
 if bundled(r){
  let a=owner.origin.as_ref()?;let b=target.origin.as_ref()?;
  if a.repository!=b.repository{return Some(false)}
  return Some(match (&a.bundle,&b.bundle,&a.member,&b.member){
   (Some(x),Some(y),Some(m),Some(n))=>x==y&&m!=n,_=>false
  });
 }
 Some(true)
}
fn matches(owner:&Package,target:&Package,r:&Relation)->Option<bool>{
 let (id,v)=r.parts();if id!=target.id{return Some(false)}
 let v=satisfies(&target.version,v);let s=scope(owner,target,r);
 match (v,s){(Some(false),_)|(_,Some(false))=>Some(false),(Some(true),Some(true))=>Some(true),_=>None}
}
fn finding(owner:&Package,r:&Relation,status:&str,message:&str,blocking:bool)->Finding{
 Finding{owner:format!("{} {}",owner.id,owner.version),relation:describe(r),status:status.into(),message:message.into(),blocking}
}
// Each dependency-connected component must choose one common physical bundle.
// Only exact already-inspected byte-equivalent distributions are alternatives.
pub(crate) fn bundle_choices(choices:&[Vec<Package>])->Vec<usize>{
 let n=choices.len();let mut parent:Vec<usize>=(0..n).collect();let mut involved=HashSet::new();
 fn root(parent:&[usize],mut i:usize)->usize{while parent[i]!=i{i=parent[i];}i}
 for i in 0..n{
  let Some(owner)=choices[i].first()else{continue};
  for r in owner.requires.iter().filter(|r|bundled(r)){
   let id=r.parts().0;
   let targets:Vec<_>=(0..n).filter(|&j|j!=i&&choices[j].first().is_some_and(|p|p.id==id)).collect();
   if targets.len()!=1{continue}
   let j=targets[0];let a=root(&parent,i);let b=root(&parent,j);parent[b]=a;involved.insert(i);involved.insert(j);
  }
 }
 let mut selected=vec![0;n];
 let groups:BTreeSet<_>=involved.iter().map(|&i|root(&parent,i)).collect();
 for group in groups{
  let members:Vec<_>=(0..n).filter(|&i|involved.contains(&i)&&root(&parent,i)==group).collect();
  let keys=|i:usize|->BTreeSet<BundleKey>{choices[i].iter().filter_map(|p|p.origin.as_ref()?.bundle.clone()).collect()};
  let mut common=keys(members[0]);
  for &i in &members[1..]{common=common.intersection(&keys(i)).cloned().collect();}
  // No common verified bundle: keep normal choices; dependency review will block.
  if let Some(k)=common.into_iter().next(){
   for i in members{if let Some(j)=choices[i].iter().position(|p|p.origin.as_ref().and_then(|o|o.bundle.as_ref())==Some(&k)){selected[i]=j;}}
  }
 }
 selected
}
pub(crate) fn review(selected:&[Package],usb:&[Package])->Vec<Finding>{
 let mut all=selected.to_vec();
 // USB records with the exact same inspected bytes are one build, not a second provider.
 // Different builds remain visible and cannot establish a unique dependency.
 for p in usb{if !all.iter().any(|a|a.id==p.id&&a.version==p.version&&a.sha256==p.sha256){all.push(p.clone());}}
 let mut out=Vec::new();
 for (i,owner) in all.iter().enumerate(){
  if owner.selected{
   for r in &owner.requires{
    let id=r.parts().0;
    let targets:Vec<_>=all.iter().enumerate().filter(|(j,p)|*j!=i&&p.id==id).map(|(_,p)|p).collect();
    if targets.is_empty(){out.push(finding(owner,r,"missing","Not found in the selection or recognized USB packages; head-unit installed state is unknown.",true));continue}
    if targets.len()!=1{out.push(finding(owner,r,"unresolved","Multiple distinct builds of dependency are present; review required.",true));continue}
    match matches(owner,targets[0],r){
     Some(true)=>out.push(finding(owner,r,"met","Matched exact inspected package identity, version and required scope.",false)),
     Some(false)=>out.push(finding(owner,r,"mismatch","Version or required repository/bundle does not match.",true)),
     None=>out.push(finding(owner,r,"unresolved","Version syntax or required source/bundle provenance is not verified.",true)),
    }
   }
  }
  // Check both incoming conflicts and conflicts declared by packages already on USB.
  for r in &owner.conflicts{
   for (j,target) in all.iter().enumerate(){
    if i==j||(!owner.selected&&!target.selected)||r.parts().0!=target.id{continue}
    match matches(owner,target,r){
     Some(true)=>out.push(finding(owner,r,"conflict","Conflicting inspected package is selected or on the destination USB.",true)),
     None=>out.push(finding(owner,r,"unresolved","Possible conflict: version or provenance is unknown.",true)),
     Some(false)=>{}
    }
   }
  }
 }
 // Check dependency cycles among uniquely resolved selected builds.
 let mut edges=vec![Vec::new();selected.len()];
 for (i,p) in selected.iter().enumerate(){for r in &p.requires{
  let targets:Vec<_>=selected.iter().enumerate().filter(|(j,t)|*j!=i&&matches(p,t,r)==Some(true)).map(|(j,_)|j).collect();
  if targets.len()==1{edges[i].push(targets[0]);}
 }}
 fn visit(i:usize,edges:&[Vec<usize>],marks:&mut[u8])->bool{
  if marks[i]==1{return true}if marks[i]==2{return false}marks[i]=1;
  if edges[i].iter().any(|&j|visit(j,edges,marks)){return true}marks[i]=2;false
 }
 let mut marks=vec![0;selected.len()];
 if (0..selected.len()).any(|i|visit(i,&edges,&mut marks)){out.push(Finding{owner:"Selection".into(),relation:"Dependency graph".into(),status:"cycle".into(),message:"Selected dependencies contain a cycle; review before transfer.".into(),blocking:true});}
 out
}
#[cfg(test)]mod tests{
 use super::*;
 fn p(id:&str,version:&str)->Package{Package{id:id.into(),version:version.into(),sha256:id.into(),origin:None,requires:vec![],conflicts:vec![],selected:true}}
 fn r(s:&str)->Relation{Relation::Text(s.into())}
 fn bundle(p:&mut Package,asset:&str){p.origin=Some(Origin{repository:"a/b".into(),bundle:Some(BundleKey{repository:"a/b".into(),tag:"v1".into(),asset:asset.into(),asset_sha256:"hash".into()}),member:Some(format!("{}.zip",p.id))});}
 #[test]fn requirements_and_reverse_conflicts(){let mut a=p("a","1");a.requires.push(r("b >=2"));let mut b=p("b","2");b.selected=false;assert!(!review(&[a.clone()],&[b.clone()])[0].blocking);b.conflicts.push(r("a"));assert!(review(&[a],&[b]).iter().any(|f|f.status=="conflict"));}
 #[test]fn missing_unknown_version(){let mut a=p("a","1");a.requires.push(r("b >=2"));assert_eq!(review(&[a.clone()],&[])[0].status,"missing");assert_eq!(review(&[a,p("b","unknown")],&[])[0].status,"unresolved");}
 #[test]fn physical_bundle_choice(){let mut a=p("a","1");a.requires.push(serde_json::from_str(r#"{"id":"b","bundled":true}"#).unwrap());let b=p("b","1");let mut aa=a.clone();let mut bb=b.clone();bundle(&mut aa,"suite.zip");bundle(&mut bb,"suite.zip");assert_eq!(bundle_choices(&[vec![a.clone(),aa.clone()],vec![b.clone(),bb.clone()]]),vec![1,1]);assert!(!review(&[aa,bb],&[])[0].blocking);assert!(review(&[a,b],&[])[0].blocking);}
 #[test]fn usb_claims_do_not_prove_scope(){let mut a=p("a","1");a.requires.push(serde_json::from_str(r#"{"id":"b","repository":"https://github.com/a/b"}"#).unwrap());let mut b=p("b","1");b.selected=false;assert_eq!(review(&[a],&[b])[0].status,"unresolved");}
 #[test]fn skipped_update_cannot_satisfy_dependency(){
  let mut consumer=p("consumer","1");consumer.requires.push(r("dependency >=2"));
  let mut old=p("dependency","1");old.selected=false;
  let incoming=p("dependency","2");
  assert!(review(&[consumer.clone()],&[old.clone()]).iter().any(|f|f.blocking&&f.status=="mismatch"));
  assert!(!review(&[consumer.clone(),incoming],&[]).iter().any(|f|f.blocking));
  consumer.requires=vec![r("dependency >=1")];
  assert!(!review(&[consumer],&[old]).iter().any(|f|f.blocking));
 }
 #[test]fn cycle(){let mut a=p("a","1");let mut b=p("b","1");a.requires.push(r("b"));b.requires.push(r("a"));assert!(review(&[a,b],&[]).iter().any(|x|x.status=="cycle"));}
}
