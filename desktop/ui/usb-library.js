"use strict";
(function(root){
 function matchPackage(candidate,sources,provenance){
  if(!candidate?.id)return null;
  const matches=sources.flatMap(s=>(s.packages||[]).filter(p=>(p.internalId||p.id)===candidate.id).map(p=>({s,p})));
  const exact=matches.filter(({s,p})=>Object.values(s.inspections||{}).some(cache=>(cache.result?.assets||[]).some(a=>(a.candidates||[]).some(c=>c.id===candidate.id&&c.sha256===candidate.sha256&&c.version===candidate.version))));
  if(exact.length===1)return exact[0];
  if(exact.length>1)return null;
  // Recorded origin is a presentation hint only, not proof of authenticity.
  const origin=String(provenance?.repository||"").replace(/^https:\/\/github\.com\//i,"").replace(/\/$/,"").toLowerCase();
  const scoped=matches.filter(({s})=>s.key===origin);
  if(scoped.length===1)return scoped[0];
  return matches.length===1?matches[0]:null;
 }
 function logCategory(path){
  const parts=path.split("/"),name=parts.at(-1)||"";
  if(!/\.(log|txt|json)$/i.test(name)&&!/_Session_\d+_(Short|Long)$/i.test(name))return null;
  const known=[["NCPU",/^(ncpu|cpul)(?:_|\.|$)/i],["STBT",/^stbt(?:_|\.|$)/i],["NWP",/^(nwp|wcp)(?:_|\.|$)/i],["Comfort",/^comfort(?:_|\.|$)/i],["Car Report",/^car[-_ ]?report(?:_|\.|$)/i]];
  for(const [label,re] of known)if(parts.some(x=>re.test(x)))return label;
  if(!/\.log$/i.test(name)&&!parts.some(x=>/_logs$/i.test(x))&&!/log|crash|session/i.test(name))return null;
  return parts.some(x=>/^hmgapi$/i.test(x))?"Other HMG-API Official":"Unknown";
 }
 function internal(path){return path.split("/").some(x=>/^SPARK-(?:Inventory\.json|TXN-|EDIT-)/i.test(x));}
 function groupLogs(entries){
  const groups=new Map();
  for(const e of entries){const name=e.path.split("/").at(-1),parent=e.path.slice(0,Math.max(0,e.path.lastIndexOf("/"))),m=name.match(/^(.*?_Session_\d+)_(Short|Long)(?:\.[^.]+)?$/i);
   const key=parent+"/"+(m?m[1].toLowerCase():name);
   if(!groups.has(key))groups.set(key,{name:m?m[1]:name,files:[]});
   groups.get(key).files.push({...e,kind:m?m[2].toLowerCase():"log"});
  }
  return [...groups.values()].sort((a,b)=>a.name.localeCompare(b.name,undefined,{numeric:true})).map(g=>({...g,files:g.files.sort((a,b)=>(a.kind==="short"?0:1)-(b.kind==="short"?0:1))}));
 }
 const labels={NCPU:"CarPlay Ultra",NWP:"Wireless Projection",STBT:"Standalone Turn By Turn",Comfort:"Comfort","Car Report":"Car Report","Other HMG-API Official":"HMG-API",Unknown:"Unknown"};
 function visibleCategories(entries){const present=new Set(entries.filter(e=>!e.directory&&!internal(e.path)).map(e=>logCategory(e.path)));return ["NCPU","STBT","NWP","Comfort","Car Report","Other HMG-API Official","Unknown"].filter(c=>present.has(c));}
 function diagnosticPaths(entries){return [...new Set(entries.filter(e=>!e.directory&&!internal(e.path)&&logCategory(e.path)).map(e=>e.path))].sort();}
 function severity(line){const m=String(line).match(/^\s*\[(status|warning|error)\]/i);return m?m[1].toLowerCase():null;}
 function updateCandidate(installed,preferred,compare){
  if(!installed||!preferred?.tag_name)return {state:"unavailable"};
  const version=preferred.inspectedVersion||preferred.tag_name;
  if(preferred.sha256===installed.sha256)return {state:"current"};
  const order=compare(version,installed.version);
  if(order===null)return {state:"review",tag:preferred.tag_name};
  if(order<=0)return {state:order===0&&preferred.sha256&&preferred.sha256!==installed.sha256?"review":"current"};
  return {state:"available",tag:preferred.tag_name,version,verified:!!preferred.sha256};
 }
 function updateGroups(rows){
  const groups=new Map();
  for(const r of rows){if(r.update?.state!=="available"||!r.repository||!r.packageId)continue;
   const key=JSON.stringify([r.repository,r.packageId]);
   if(!groups.has(key))groups.set(key,{repository:r.repository,packageId:r.packageId,tag:r.update.tag,rows:[]});
   groups.get(key).rows.push(r);
  }
  return [...groups.values()].filter(g=>g.rows.every(r=>r.update.tag===g.tag));
 }
 function deleteKey(row){return JSON.stringify([row.filename,row.package?.sha256]);}
 function deletable(row){return !!row.package&&row.association?.lock_state==="unlocked";}
 function reconcileDeletion(rows,selected){return rows.filter(r=>deletable(r)&&selected.has(deleteKey(r)));}
 const api={matchPackage,logCategory,internal,groupLogs,labels,visibleCategories,diagnosticPaths,severity,updateCandidate,updateGroups,deleteKey,deletable,reconcileDeletion};
 if(typeof module!=="undefined")module.exports=api;else root.SparkUsbLibrary=api;
})(typeof globalThis!=="undefined"?globalThis:this);
