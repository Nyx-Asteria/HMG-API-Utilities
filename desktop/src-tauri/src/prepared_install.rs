//! Bind real reviewed packages to immutable add-only intent and inventory.
//! Produces a prepared transaction; does not authorize or execute USB writes.
use crate::{media::Volume,transfer_plan::{Incoming,Plan,Intent},sources::ResolvedTransfer,
 staging::StagedBatch,transaction_journal::{FileIntent,IntentRecord,InventoryPayload},
 usb_inventory::{self,Build,Provenance}};
use sha2::{Digest,Sha256};
use serde::Serialize;
fn digest(b:&[u8])->String{format!("{:x}",Sha256::digest(b))}
#[derive(Debug,Serialize)]
pub(crate) struct PreparedSummary{pub package_count:usize,pub inventory_sha256:String,pub inventory_bytes:usize,pub local_rehearsal_verified:bool}
pub(crate) struct Prepared{
 pub intent:IntentRecord,pub payload:InventoryPayload,
 // Map journal ordinal to original resolver index, not download order.
 indices:Vec<usize>,batch:StagedBatch,
}
impl Prepared{
 pub(crate) fn summary(&self)->PreparedSummary{PreparedSummary{package_count:self.indices.len(),inventory_sha256:self.intent.next_inventory_sha256.clone(),inventory_bytes:self.payload.next.len(),local_rehearsal_verified:false}}
 pub(crate) fn read_package(&self,ordinal:usize)->Result<Vec<u8>,String>{
  let index=*self.indices.get(ordinal).ok_or("Unknown transaction package")?;
  let e=self.intent.entries.get(ordinal).ok_or("Missing transaction identity")?;
  let bytes=self.batch.read_verified(index)?;
  if bytes.len() as u64!=e.bytes||digest(&bytes)!=e.sha256{return Err("Prepared package differs from journal".into())}
  Ok(bytes)
 }
}
// Exercise the same publication engine against a fresh private local tree.
// No destination path from the selected USB or UI is passed to the writer.
// The actual reviewed intent remains unchanged; only the rehearsal copy has
// a synthetic destination identity and root.
fn rehearse_local(intent:&IntentRecord,payload:&InventoryPayload,reader:&mut impl FnMut(usize)->Result<Vec<u8>,String>,old_reader:&mut impl FnMut(&FileIntent)->Result<Vec<u8>,String>)->Result<(),String>{
 use std::{fs,io::Write,sync::atomic::AtomicBool};
 use crate::{install_transaction::{self,Outcome},transaction_journal};
 usb_inventory::validate_transaction_inventory(intent,payload)?;
 let sandbox=tempfile::Builder::new().prefix("spark-rehearsal-").tempdir().map_err(|e|e.to_string())?;
 let local=sandbox.path().join("journal");
 let root=sandbox.path().join("destination");
 let updates=root.join("HMGAPI").join("updates");
 for dir in [&local,&updates]{fs::create_dir_all(dir).map_err(|e|e.to_string())?;}
 if let Some(previous)=&payload.previous{
  let mut file=fs::OpenOptions::new().create_new(true).write(true).open(root.join(usb_inventory::FILENAME)).map_err(|e|e.to_string())?;
  file.write_all(previous).and_then(|_|file.sync_all()).map_err(|e|e.to_string())?;
 }
 // Copy only reviewed retirement targets; never modify the original USB.
 for old in &intent.retirements{
  let bytes=old_reader(old)?;
  if bytes.len() as u64!=old.bytes||digest(&bytes)!=old.sha256{return Err("Retirement source changed during rehearsal".into())}
  fs::OpenOptions::new().write(true).create_new(true).open(updates.join(&old.filename)).and_then(|mut f|{f.write_all(&bytes)?;f.sync_all()}).map_err(|e|e.to_string())?;
 }
 let mut r=intent.clone();
 r.volume_id="local-rehearsal".into();r.root=root.to_string_lossy().into_owned();
 r.destination_snapshot=digest(b"local-rehearsal");
 let stored=crate::recovery_store::persist(&local,&r,payload,reader)?;
 let destination=crate::destination::Destination::open(&root)?;
 let stage=crate::owned_stage::OwnedStage::create(&destination,&stored)?;
 stage.review_entries(&stored)?;
 let mut guard=||{stage.check(&destination)?;stage.review_entries(&stored)};
 let held_updates=destination.updates().ok_or("Missing rehearsal updates directory")?;
 let result=install_transaction::execute_held(&local,&stored.id,destination.root(),stage.held(),held_updates,&mut guard,&usb_inventory::validate_transaction_inventory,&mut |i|stored.read_package(i),&AtomicBool::new(false),&mut |_|{})?;
 if result!=Outcome::Complete||usb_inventory::read_exact(&root)?.as_deref()!=Some(payload.next.as_slice()){return Err("Local transaction rehearsal incomplete".into())}
 if !r.retirements.is_empty(){
  crate::media::retirement_phase(&destination,&stage,&stored,false)?;
  crate::media::retirement_phase(&destination,&stage,&stored,true)?;
  // Reopen the completed publication checkpoint before local completion.
  crate::media::retirement_phase(&destination,&stage,&stored,false)?;
  let final_bytes=usb_inventory::retirement_inventory(&r,payload)?;
  if usb_inventory::read_exact(&root)?.as_deref()!=Some(final_bytes.as_slice()){return Err("Replacement rehearsal inventory mismatch".into())}
  crate::recovery_store::mark_complete(&local,&stored.id)?;
  stage.compact_retirement(&destination,&stored,&final_bytes)?;
  for old in &r.retirements{if updates.join(&old.filename).exists(){return Err("Rehearsal retained old package in updates".into())}}
 }
 Ok(())
}
impl Prepared{
 pub(crate) fn persist_local(&self,dir:&std::path::Path)->Result<crate::recovery_store::StoredTransaction,String>{
  usb_inventory::validate_transaction_inventory(&self.intent,&self.payload)?;
  crate::recovery_store::persist(dir,&self.intent,&self.payload,&mut |i|self.read_package(i))
 }
 pub(crate) fn rehearse(&self,source:&crate::destination::Destination)->Result<PreparedSummary,String>{
  // Exercise durable recovery storage as part of the existing local-only
  // preview. Do not accumulate persistent transactions from previews.
  let local=tempfile::Builder::new().prefix("spark-recovery-test-").tempdir().map_err(|e|e.to_string())?;
  let stored=self.persist_local(local.path())?;let id=stored.id.clone();drop(stored);
  let reopened=crate::recovery_store::load(local.path(),&id)?;
  rehearse_local(&reopened.intent,&reopened.payload,&mut |i|reopened.read_package(i),&mut |old|{
   use std::io::Read;
   source.check()?;let updates=source.updates().ok_or("Missing retirement source directory")?;
   crate::publication::relative_verify(updates,&old.filename,&old.sha256,old.bytes)?;
   let mut bytes=Vec::new();std::fs::File::open(updates.path().join(&old.filename)).map_err(|e|e.to_string())?.take(old.bytes+1).read_to_end(&mut bytes).map_err(|e|e.to_string())?;
   source.check()?;Ok(bytes)
  })?;
  let mut summary=self.summary();summary.local_rehearsal_verified=true;Ok(summary)
 }
}
pub(crate) fn bind(volume:&Volume,snapshot:&str,previous:Option<Vec<u8>>,incoming:&[Incoming],resolved:&[ResolvedTransfer],plan:&Plan,batch:StagedBatch,retirements:Vec<FileIntent>)->Result<Prepared,String>{
 if incoming.len()!=resolved.len()||incoming.len()!=plan.steps.len(){return Err("Inconsistent reviewed transfer selection".into())}
 let mut indices=Vec::new();let mut entries=Vec::new();let mut additions=Vec::new();
 for (index,((i,r),step)) in incoming.iter().zip(resolved).zip(&plan.steps).enumerate(){
  if i.id!=r.id||i.version!=r.version||i.sha256!=r.sha256||step.filename!=i.filename||step.id!=i.id||step.version!=i.version{
   return Err("Reviewed package identities differ".into())
  }
  if i.intent==Intent::Update{return Err("Unexpected direct update intent".into())}
  let expected:Vec<_>=retirements.iter().filter(|e|e.package_id==i.id).map(|e|e.filename.clone()).collect();
  if expected!=step.retire_after_verified_commit{return Err("Retirement targets differ from reviewed plan".into())}
  match step.action.as_str(){
   "already_present"|"duplicate_request"|"skipped_locked"=>continue,
   "copy"=>{},
   _=>return Err("Cannot prepare a blocked transfer".into()),
  }
  if step.lock_new!=(i.intent==Intent::AddHistorical){return Err("Historical build protection differs".into())}
  let staged=batch.files.iter().find(|f|f.index==index).ok_or("Reviewed package missing from local stage")?;
  if staged.summary.id!=i.id||staged.summary.version!=i.version||staged.summary.sha256!=i.sha256||staged.summary.bytes!=i.bytes{return Err("Staged metadata differs from reviewed package".into())}
  let provenance=Provenance{repository:format!("https://github.com/{}",r.repository),release_tag:r.tag.clone(),asset:r.asset.clone(),asset_sha256:r.asset_sha256.clone(),member:r.member.clone(),bundle:r.bundle.is_some()};
  additions.push(Build{filename:i.filename.clone(),id:i.id.clone(),version:i.version.clone(),sha256:i.sha256.clone(),locked:step.lock_new,provenance:Some(provenance)});
  entries.push(FileIntent{filename:i.filename.clone(),package_id:i.id.clone(),version:i.version.clone(),sha256:i.sha256.clone(),bytes:i.bytes,locked:step.lock_new});
  indices.push(index);
 }
 if indices.is_empty()||indices.len()!=batch.files.len(){return Err("Staged package count differs from copy plan".into())}
 let next=usb_inventory::append_verified(previous.as_deref(),&additions)?;
 let intent=IntentRecord{retirements,schema_version:1,volume_id:volume.id.clone(),root:volume.root.clone(),capacity:volume.capacity,destination_snapshot:snapshot.into(),entries,
  previous_inventory_sha256:previous.as_deref().map(digest),next_inventory_sha256:digest(&next)};
 let payload=InventoryPayload{previous,next};
 usb_inventory::validate_transaction_inventory(&intent,&payload)?;
 let prepared=Prepared{intent,payload,indices,batch};
 for n in 0..prepared.indices.len(){prepared.read_package(n)?;}
 Ok(prepared)
}

#[cfg(test)]
mod tests{
 use super::*;
 fn fixture(with_prior:bool)->(IntentRecord,InventoryPayload,Vec<u8>){
  use std::io::{Cursor,Write};
  let mut w=zip::ZipWriter::new(Cursor::new(Vec::new()));
  w.start_file("mod.json",zip::write::SimpleFileOptions::default()).unwrap();
  w.write_all(br#"{"id":"example","name":"Example","version":"1.0","hmgapi":"*"}"#).unwrap();
  let bytes=w.finish().unwrap().into_inner();
  let (_,c)=crate::archive::exact_package_bytes(&bytes,None).unwrap();
  let previous=if with_prior{Some(serde_json::to_vec(&usb_inventory::Manifest{schema_version:1,builds:vec![Build{filename:"old.zip".into(),id:"old".into(),version:"0.9".into(),sha256:"a".repeat(64),locked:true,provenance:None}]}).unwrap())}else{None};
  let next=usb_inventory::append_verified(previous.as_deref(),&[Build{filename:"example.zip".into(),id:c.id.clone(),version:c.version.clone(),sha256:c.sha256.clone(),locked:true,provenance:Some(Provenance{repository:"https://github.com/example/project".into(),release_tag:"v1.0".into(),asset:"example.zip".into(),asset_sha256:c.sha256.clone(),member:None,bundle:false})}]).unwrap();
  let intent=IntentRecord{retirements:vec![],schema_version:1,volume_id:"not-a-real-volume".into(),root:"not-a-real-path".into(),capacity:1_000_000_000,destination_snapshot:digest(b"scan"),entries:vec![FileIntent{filename:"example.zip".into(),package_id:c.id,version:c.version,sha256:c.sha256,bytes:bytes.len() as u64,locked:true}],previous_inventory_sha256:previous.as_deref().map(digest),next_inventory_sha256:digest(&next)};
  (intent,InventoryPayload{previous,next},bytes)
 }
 #[test]fn real_zip_and_inventory_rehearsal(){
  for prior in [false,true]{let (r,p,b)=fixture(prior);rehearse_local(&r,&p,&mut |_|Ok(b.clone()),&mut |_|Err("Unexpected retirement".into())).unwrap();assert_eq!(r.root,"not-a-real-path");}
 }
 #[test]fn replacement_rehearsal_with_exact_old_bytes(){
  let (mut r,mut p,b)=fixture(false);
  r.entries[0].locked=false;
  let old=b"reviewed older archive".to_vec();
  let target=FileIntent{filename:"example-old.zip".into(),package_id:r.entries[0].package_id.clone(),version:"0.9".into(),sha256:digest(&old),bytes:old.len() as u64,locked:false};
  let prior=usb_inventory::Manifest{schema_version:1,builds:vec![Build{filename:target.filename.clone(),id:target.package_id.clone(),version:target.version.clone(),sha256:target.sha256.clone(),locked:false,provenance:None},Build{filename:"locked.zip".into(),id:target.package_id.clone(),version:"0.8".into(),sha256:"c".repeat(64),locked:true,provenance:None}]};
  let mut additions=usb_inventory::parse(&p.next).unwrap().builds;additions[0].locked=false;
  p.previous=Some(serde_json::to_vec(&prior).unwrap());p.next=usb_inventory::append_verified(p.previous.as_deref(),&additions).unwrap();
  r.previous_inventory_sha256=p.previous.as_deref().map(digest);r.next_inventory_sha256=digest(&p.next);r.retirements=vec![target];
  rehearse_local(&r,&p,&mut |_|Ok(b.clone()),&mut |_|Ok(old.clone())).unwrap();
  assert!(rehearse_local(&r,&p,&mut |_|Ok(b.clone()),&mut |_|Ok(b"wrong".to_vec())).is_err());
  let final_inventory=usb_inventory::parse(&usb_inventory::retirement_inventory(&r,&p).unwrap()).unwrap();
  assert!(final_inventory.builds.iter().any(|x|x.filename=="locked.zip"&&x.locked));
 }

 #[test]fn replacement_interruption_checkpoints_preserve_locked_and_unrelated_files(){
  use std::{fs,sync::atomic::AtomicBool};
  use crate::{destination::Destination,owned_stage::OwnedStage,publication as pubn,install_transaction::{self,Outcome}};
  for checkpoint in 0..5{
   let (mut r,mut p,b)=fixture(false);
   r.entries[0].locked=false;
   let second={use std::io::{Cursor,Write};let mut w=zip::ZipWriter::new(Cursor::new(Vec::new()));w.start_file("mod.json",zip::write::SimpleFileOptions::default()).unwrap();w.write_all(br#"{"id":"beta","name":"Beta","version":"2.0","hmgapi":"*"}"#).unwrap();w.finish().unwrap().into_inner()};
   let old_bytes=[b"old alpha".to_vec(),b"old beta".to_vec()];
   let locked=b"locked historical bytes";
   let second_entry=FileIntent{filename:"beta-new.zip".into(),package_id:"beta".into(),version:"2.0".into(),sha256:digest(&second),bytes:second.len() as u64,locked:false};
   r.entries.push(second_entry.clone());
   r.retirements=(0..2).map(|i|FileIntent{filename:format!("old-{i}.zip"),package_id:r.entries[i].package_id.clone(),version:"0.8".into(),sha256:digest(&old_bytes[i]),bytes:old_bytes[i].len() as u64,locked:false}).collect();
   let build=|e:&FileIntent|Build{filename:e.filename.clone(),id:e.package_id.clone(),version:e.version.clone(),sha256:e.sha256.clone(),locked:e.locked,provenance:None};
   let mut prior:Vec<_>=r.retirements.iter().map(build).collect();
   prior.push(Build{filename:"locked.zip".into(),id:r.entries[0].package_id.clone(),version:"0.7".into(),sha256:digest(locked),locked:true,provenance:None});
   p.previous=Some(serde_json::to_vec(&usb_inventory::Manifest{schema_version:1,builds:prior}).unwrap());
   p.next=usb_inventory::append_verified(p.previous.as_deref(),&r.entries.iter().map(build).collect::<Vec<_>>()).unwrap();
   r.previous_inventory_sha256=p.previous.as_deref().map(digest);r.next_inventory_sha256=digest(&p.next);
   let sandbox=tempfile::tempdir().unwrap();let root=sandbox.path().join("usb");let local=sandbox.path().join("local");let updates=root.join("HMGAPI/updates");
   fs::create_dir_all(&updates).unwrap();fs::create_dir(&local).unwrap();
   fs::write(root.join(usb_inventory::FILENAME),p.previous.as_ref().unwrap()).unwrap();
   for (i,e) in r.retirements.iter().enumerate(){fs::write(updates.join(&e.filename),&old_bytes[i]).unwrap();}
   fs::write(updates.join("locked.zip"),locked).unwrap();fs::write(updates.join("keep.txt"),b"unrelated").unwrap();
   let stored=crate::recovery_store::persist(&local,&r,&p,&mut |i|Ok(if i==0{b.clone()}else{second.clone()})).unwrap();
   let d=Destination::open(&root).unwrap();let stage=OwnedStage::create(&d,&stored).unwrap();let u=d.updates().unwrap();
   let mut guard=||{stage.check(&d)?;stage.review_entries(&stored)};
   let outcome=install_transaction::execute_held(&local,&stored.id,d.root(),stage.held(),u,&mut guard,&usb_inventory::validate_transaction_inventory,&mut |i|stored.read_package(i),&AtomicBool::new(false),&mut |_|{}).unwrap();
   assert_eq!(outcome,Outcome::Complete);
   let final_bytes=usb_inventory::retirement_inventory(&r,&p).unwrap();let final_hash=digest(&final_bytes);
   // Materialize exact crash checkpoints using the same no-clobber primitives.
   if checkpoint>=1{pubn::relative_create(stage.held(),"retirement.inventory.part",&final_bytes,&final_hash,&mut guard).unwrap();}
   if checkpoint>=2{let e=&r.retirements[0];pubn::relative_publish(u,&e.filename,stage.held(),"retired-000.package",&e.sha256,e.bytes,&mut guard).unwrap();}
   if checkpoint>=3{let e=&r.retirements[1];pubn::relative_publish(u,&e.filename,stage.held(),"retired-001.package",&e.sha256,e.bytes,&mut guard).unwrap();pubn::relative_publish(d.root(),usb_inventory::FILENAME,stage.held(),"retirement.inventory.previous",&r.next_inventory_sha256,p.next.len() as u64,&mut guard).unwrap();}
   if checkpoint>=4{pubn::relative_publish(stage.held(),"retirement.inventory.part",d.root(),usb_inventory::FILENAME,&final_hash,final_bytes.len() as u64,&mut guard).unwrap();}
   drop(guard);drop(stage);
   let stage=OwnedStage::reopen(&d,&stored).unwrap();
   crate::media::retirement_phase(&d,&stage,&stored,false).unwrap();
   crate::media::retirement_phase(&d,&stage,&stored,true).unwrap();
   assert_eq!(usb_inventory::read_exact(&root).unwrap(),Some(final_bytes.clone()));
   for e in &r.retirements{assert!(!updates.join(&e.filename).exists());}
   assert_eq!(fs::read(updates.join("locked.zip")).unwrap(),locked);
   assert_eq!(fs::read(updates.join("keep.txt")).unwrap(),b"unrelated");
   for (i,e) in r.entries.iter().enumerate(){assert_eq!(fs::read(updates.join(&e.filename)).unwrap(),if i==0{b.clone()}else{second.clone()});}
   crate::recovery_store::mark_complete(&local,&stored.id).unwrap();
   stage.compact_retirement(&d,&stored,&final_bytes).unwrap();
   stage.compact_retirement(&d,&stored,&final_bytes).unwrap();
  }
 }
 #[test]fn rejects_changed_package(){
  let (r,p,_)=fixture(true);assert!(rehearse_local(&r,&p,&mut |_|Ok(b"tampered".to_vec()),&mut |_|Err("Unexpected retirement".into())).is_err());
 }
 #[test]fn rejects_changed_old_lock_even_with_matching_digest(){
  let (mut r,mut p,b)=fixture(true);let mut m=usb_inventory::parse(&p.next).unwrap();m.builds[0].locked=false;
  p.next=serde_json::to_vec(&m).unwrap();r.next_inventory_sha256=digest(&p.next);
  assert!(rehearse_local(&r,&p,&mut |_|Ok(b.clone()),&mut |_|Err("Unexpected retirement".into())).is_err());
 }
}
