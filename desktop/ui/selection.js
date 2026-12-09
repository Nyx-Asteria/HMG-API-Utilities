"use strict";
const SparkSelection=(()=>{
 function key(repository,id){return repository+"/"+id;}
 function choose({history,preferred,manual}){
  if(manual!==undefined){
   const r=history.find(r=>r.tag_name===manual);
   return r?{tag:r.tag_name,manual:true}:{tag:null,manual:true,reason:"Previously selected release no longer available; choose again."};
  }
  return preferred?{tag:preferred.tag_name,manual:false}:{tag:null,manual:false,reason:"No preferred release; choose a published release explicitly."};
 }
 // Declared history establishes the preferred target, even if its inspection fails.
 // Never silently choose an older target just because the newest is not ready.
 function preferredTarget(history,preference,resolvedTag){
  if(history.length===1)return history[0];
  if(preference==="commit")return history.find(r=>r.tag_name===resolvedTag)||null;
  return history.find(r=>r.prerelease===(preference==="prerelease"))||null;
 }
 function uniqueCandidate(candidates){
  const identities=new Set(candidates.map(x=>JSON.stringify([x.candidate.id,x.candidate.version,x.candidate.sha256])));
  if(identities.size!==1)return null;
  // Same preference as native resolver: root first, then single-member wrapper, then bundle.
  return [...candidates].sort((a,b)=>rank(a)-rank(b)||cmp(a.asset,b.asset)||cmp(a.candidate.path,b.candidate.path))[0]||null;
 }
 function rank(x){return x.candidate.path==="(archive root)"?0:x.memberCount===1?1:2;}
 function cmp(a,b){return a<b?-1:a>b?1:0;}
 function buildRequests(rows){
  if(!rows.length||rows.length>256)return {requests:[],blockers:["Select between 1 and 256 packages."]};
  const requests=[],blockers=[],seen=new Set();
  for(const row of rows){
   const k=key(row.repository,row.packageId);
   if(seen.has(k)){blockers.push(k+": duplicate selection");continue;}
   seen.add(k);
   if(row.error||!row.tag||!row.candidate){blockers.push(row.name+": "+(row.error||"Choose and inspect an unambiguous release."));continue;}
   requests.push({repository:row.repository,packageId:row.packageId,tag:row.tag});
  }
  return {requests:blockers.length?[]:requests,blockers};
 }
 return {key,choose,preferredTarget,uniqueCandidate,buildRequests};
})();
if(typeof module!=="undefined")module.exports=SparkSelection;
