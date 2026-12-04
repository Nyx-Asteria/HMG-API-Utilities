//! Bind real reviewed packages to immutable add-only intent and inventory.
//! Produces a prepared transaction; does not authorize or execute USB writes.
use crate::{media::Volume,transfer_plan::{Incoming,Plan,Intent},sources::ResolvedTransfer,
 staging::StagedBatch,transaction_journal::{FileIntent,IntentRecord,InventoryPayload},
 usb_inventory::{self,Build,Provenance}};
use sha2::{Digest,Sha256};
use serde::Serialize;
fn digest(b:&[u8])->String{format!("{:x}",Sha256::digest(b))}
#[derive(Debug,Serialize)]
pub(crate) struct PreparedSummary{pub package_count:usize,pub inventory_sha256:String,pub inventory_bytes:usize}
pub(crate) struct Prepared{
 pub intent:IntentRecord,pub payload:InventoryPayload,
 // Map journal ordinal to original resolver index, not download order.
 indices:Vec<usize>,batch:StagedBatch,
}
impl Prepared{
 pub(crate) fn summary(&self)->PreparedSummary{PreparedSummary{package_count:self.indices.len(),inventory_sha256:self.intent.next_inventory_sha256.clone(),inventory_bytes:self.payload.next.len()}}
 pub(crate) fn read_package(&self,ordinal:usize)->Result<Vec<u8>,String>{
  let index=*self.indices.get(ordinal).ok_or("Unknown transaction package")?;
  let e=self.intent.entries.get(ordinal).ok_or("Missing transaction identity")?;
  let bytes=self.batch.read_verified(index)?;
  if bytes.len() as u64!=e.bytes||digest(&bytes)!=e.sha256{return Err("Prepared package differs from journal".into())}
  Ok(bytes)
 }
}
pub(crate) fn bind(volume:&Volume,snapshot:&str,previous:Option<Vec<u8>>,incoming:&[Incoming],resolved:&[ResolvedTransfer],plan:&Plan,batch:StagedBatch)->Result<Prepared,String>{
 if incoming.len()!=resolved.len()||incoming.len()!=plan.steps.len(){return Err("Inconsistent reviewed transfer selection".into())}
 let mut indices=Vec::new();let mut entries=Vec::new();let mut additions=Vec::new();
 for (index,((i,r),step)) in incoming.iter().zip(resolved).zip(&plan.steps).enumerate(){
  if i.id!=r.id||i.version!=r.version||i.sha256!=r.sha256||step.filename!=i.filename||step.id!=i.id||step.version!=i.version{
   return Err("Reviewed package identities differ".into())
  }
  if i.intent==Intent::Update||!step.retire_after_verified_commit.is_empty(){return Err("Prepared transactions are add-only".into())}
  match step.action.as_str(){
   "already_present"|"duplicate_request"=>continue,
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
 let intent=IntentRecord{schema_version:1,volume_id:volume.id.clone(),root:volume.root.clone(),capacity:volume.capacity,destination_snapshot:snapshot.into(),entries,
  previous_inventory_sha256:previous.as_deref().map(digest),next_inventory_sha256:digest(&next)};
 let payload=InventoryPayload{previous,next};
 usb_inventory::validate_transaction_inventory(&intent,&payload)?;
 let prepared=Prepared{intent,payload,indices,batch};
 for n in 0..prepared.indices.len(){prepared.read_package(n)?;}
 Ok(prepared)
}
