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
 // Known package classification requires an exact export folder, never a filename prefix.
 const packageFolders={ncpu_logs:"NCPU",cpul_logs:"NCPU",nwp_logs:"NWP",wcp_logs:"NWP",stbt_logs:"STBT",comfort_logs:"Comfort"};
 const diagnosticCategories=["HMG-API Core","HMG-API Daemon","Android Logcat","HMG-API Logcat","HMG-API Diagnostics"];
 function rawExport(path){
  const parts=path.split("/"),i=parts[0]?.toLowerCase()==="hmgapi"?1:0;
  const match=parts[i]?.match(/^HMGAPI-RAW-LOGS-(\d{8})-(\d{6})$/i);
  return match?{root:parts.slice(0,i+1).join("/"),relative:parts.slice(i+1).join("/"),stamp:match[1]+"-"+match[2]}:null;
 }
 function logCategory(path){
  if(typeof path!=="string"||internal(path))return null;
  const parts=path.split("/"),name=parts.pop()||"",folders=parts.map(x=>x.toLowerCase()),lower=name.toLowerCase();
  const session=/_Session_\d+_(Short|Long)(?:\.(log|txt))?$/i.test(name),rotation=/\.log\.\d{1,6}$/i.test(name);
  const text=/\.(log|txt|json)$/i.test(name)||rotation;
  if(!text&&!session)return null;
  const known=[...new Set(folders.map(x=>Object.hasOwn(packageFolders,x)?packageFolders[x]:null).filter(Boolean))];
  if(known.length===1)return known[0];if(known.length>1)return "Unknown";
  const raw=rawExport(path),core=folders[0]==="hmgapi",legacy=core&&/^(logs|hmgapi_logs)$/.test(folders[1]||"");
  const report=/^car[_ -]?report(?:[_ -].*)?\.(txt|json|log)$/i.test(name);
  if((core&&/^(car[_ -]?reports?)$/.test(folders[1]||""))||(raw&&/^reports\//i.test(raw.relative)&&report))return "Car Report";
  if(raw&&/^mods\/wireless-carplay-aa\//i.test(raw.relative)&&(/\.log$/i.test(name)||rotation||session))return "NWP";
  const direct=raw&&!raw.relative.includes("/")||legacy&&folders.length===2;
  if(direct){
   if(/^hmgapi-log\.log(?:\.\d{1,6})?$/.test(lower))return "HMG-API Core";
   if(/^hmgapid\.log(?:\.\d{1,6})?$/.test(lower))return "HMG-API Daemon";
   if(lower==="android-logcat.txt")return "Android Logcat";
   if(lower==="hmgapi-filtered-logcat.txt")return "HMG-API Logcat";
   if(raw&&(lower==="collection.txt"||lower==="hmgapi-settings.json"))return "HMG-API Diagnostics";
  }
  if(raw&&/^mods\/[^/]+\/[^/]+\.json$/i.test(raw.relative))return "HMG-API Diagnostics";
  if(/\.log$/i.test(name)||rotation||session||folders.some(x=>/^(logs|.+_logs|car[_ -]?reports?)$/.test(x))&&/\.(log|txt)$/i.test(name)||/^(log|crash|session)(?:[_ -]|\.)/i.test(name))return "Unknown";
  return null;
 }
 function internal(path){return path.split("/").some(x=>/^\.SPARK$/i.test(x)||/^SPARK-(?:Inventory\.json|TXN-|EDIT-)/i.test(x));}
 function groupLogs(entries){
  const groups=new Map();
  for(const e of entries){
   const name=e.path.split("/").at(-1),parent=e.path.slice(0,Math.max(0,e.path.lastIndexOf("/"))),m=name.match(/^(.*?_Session_\d+)_(Short|Long)(?:\.(?:log|txt))?$/i);
   const key=JSON.stringify([parent,m?m[1].toLowerCase():name]);
   if(!groups.has(key))groups.set(key,{name:m?m[1]:name,files:[]});
   groups.get(key).files.push({...e,kind:m?m[2].toLowerCase():"log"});
  }
  // Ambiguous duplicate variants stay individually identifiable; never pick one silently.
  return [...groups.values()].sort((a,b)=>a.name.localeCompare(b.name,undefined,{numeric:true})).map(g=>{
   const counts=new Map();for(const f of g.files)counts.set(f.kind,(counts.get(f.kind)||0)+1);
   return {...g,files:g.files.sort((a,b)=>(a.kind==="short"?0:1)-(b.kind==="short"?0:1)||a.path.localeCompare(b.path)).map(f=>({...f,label:counts.get(f.kind)>1?f.path.split("/").at(-1):f.kind==="short"?"Short":f.kind==="long"?"Long":"Open"}))};
  });
 }
 function newestLogGroups(entries,category){
  const rawGroups=new Map(),ordinary=[];
  for(const e of entries){const raw=rawExport(e.path);if(!raw||(!diagnosticCategories.includes(category)&&category!=="Car Report")){ordinary.push(e);continue;}
   if(!rawGroups.has(raw.root))rawGroups.set(raw.root,{name:raw.stamp.slice(0,4)+"-"+raw.stamp.slice(4,6)+"-"+raw.stamp.slice(6,8)+" "+raw.stamp.slice(9,11)+":"+raw.stamp.slice(11,13)+":"+raw.stamp.slice(13,15),collection:true,stamp:raw.stamp,files:[]});
   rawGroups.get(raw.root).files.push({...e,kind:"log",label:raw.relative});
  }
  const groups=diagnosticCategories.includes(category)||["Car Report","Unknown"].includes(category)?ordinary.map(e=>({name:e.path.split("/").at(-1),files:[{...e,kind:"log",label:"Open"}]})):groupLogs(ordinary);
  for(const g of rawGroups.values()){g.files.sort((a,b)=>a.path.localeCompare(b.path,undefined,{numeric:true}));groups.push(g);}
  return groups.sort((a,b)=>a.stamp&&b.stamp?b.stamp.localeCompare(a.stamp):Math.max(...b.files.map(f=>f.modified||0))-Math.max(...a.files.map(f=>f.modified||0))||b.name.localeCompare(a.name,undefined,{numeric:true}));
 }
 const labels={NCPU:"CarPlay Ultra",NWP:"Wireless Projection",STBT:"Standalone Turn By Turn",Comfort:"Comfort","Car Report":"Car Report",Unknown:"Unknown"};
 for(const c of diagnosticCategories)labels[c]=c;
 function visibleCategories(entries){const present=new Set(entries.filter(e=>!e.directory&&!internal(e.path)).map(e=>logCategory(e.path)));return ["NCPU","STBT","NWP","Comfort",...diagnosticCategories,"Car Report","Unknown"].filter(c=>present.has(c));}
 function diagnosticPaths(entries){return [...new Set(entries.filter(e=>!e.directory&&!internal(e.path)&&logCategory(e.path)).map(e=>e.path))].sort();}
 function severity(line){const m=String(line).match(/^\s*\[(status|warning|error)\]/i);return m?m[1].toLowerCase():null;}
 // Temporary 1.0 artwork association; ambiguous matches use generated artwork.
 function matchLogArtwork(category,sources){
  const aliases={NCPU:["nyx carplay ultra","carplay ultra","ncpu","cpul"],NWP:["nyx wireless projection","wireless projection","wireless carplay","wireless carplay + aa","nwp","wcp"],STBT:["standalone turn by turn","standalone tbt","stbt"],Comfort:["comfort"],"Other HMG-API Official":["hmg-api","hmgapi"]};
  const normalize=x=>String(x||"").toLowerCase().replace(/[-_]+/g," ").replace(/\s+/g," ").trim();
  const names=(diagnosticCategories.includes(category)?["hmg-api","hmgapi"]:aliases[category]||[]).map(normalize);
  return sources.flatMap(s=>(s.packages||[]).filter(p=>[p.name,p.id,p.internalId].some(x=>names.includes(normalize(x)))).map(p=>({s,p})));
 }
 function logGroupSummary(groups){
  const sessions=groups.filter(g=>g.files.some(f=>f.kind==="short"||f.kind==="long")).length;
  const collections=groups.filter(g=>g.collection).length,files=groups.length-sessions-collections;
  return [collections?collections+" collection"+(collections===1?"":"s"):"",sessions?sessions+" session"+(sessions===1?"":"s"):"",files?files+" standalone file"+(files===1?"":"s"):""].filter(Boolean).join(" · ")||"0 files";
 }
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
 // A bounded tree comparison is a cache hint, not proof of archive identity.
 // Ignore unrelated logs and internal receipts; compare only the package directory.
 function packageSnapshot(tree){
  if(!tree||tree.limited||tree.unreadable?.length||!Array.isArray(tree.entries))return null;
  const rows=[];
  for(const e of tree.entries){
   const p=e.path.toLowerCase();
   if(p==="hmgapi"||p==="hmgapi/updates"){rows.push([e.path,e.directory]);continue;}
   if(!p.startsWith("hmgapi/updates/"))continue;
   if(!e.directory&&(!Number.isFinite(e.modified)||!Number.isFinite(e.bytes)))return null;
   rows.push([e.path,e.directory,e.bytes,e.modified]);
  }
  return JSON.stringify(rows.sort((a,b)=>a[0].localeCompare(b[0])));
 }
 function refreshMetadata(inventory,volume,metadata){
  const builds=new Map((metadata.manifest?.builds||[]).map(b=>[b.filename.toLowerCase(),b]));
  const entries=inventory.entries.map(row=>{
   const c=row.package,b=builds.get(row.filename.toLowerCase());
   const exact=metadata.status==="present"&&c&&b&&b.id===c.id&&b.version===c.version&&b.sha256===c.sha256;
   return {...row,association:exact?{lock_state:b.locked?"locked":"unlocked",provenance:b.provenance||null,warning:null}:{lock_state:"unknown",provenance:null,warning:c&&metadata.status==="present"?(b?"Inventory identity or hash mismatch; preserve file":"No matching inventory record"):null}};
  });
  return {...inventory,volume,metadata,entries};
 }
 function deleteKey(row){return JSON.stringify([row.filename,row.package?.sha256]);}
 function deletable(row){return !!row.package&&row.association?.lock_state==="unlocked";}
 function reconcileDeletion(rows,selected){return rows.filter(r=>deletable(r)&&selected.has(deleteKey(r)));}
 function visibleTreeRows(entries,expanded,showInternal=false){
  const byParent=new Map(),seen=new Set();
  for(const e of entries.slice(0,8192)){
   if(typeof e.path!=="string"||seen.has(e.path)||(!showInternal&&internal(e.path)))continue;
   const parts=e.path.split("/");if(parts.length>25||parts.some(p=>!p||p==="."||p===".."||p.includes("\\")))continue;
   seen.add(e.path);const parent=parts.slice(0,-1).join("/");if(!byParent.has(parent))byParent.set(parent,[]);byParent.get(parent).push(e);
  }
  for(const children of byParent.values())children.sort((a,b)=>Number(b.directory)-Number(a.directory)||a.path.localeCompare(b.path));
  const rows=[];function walk(parent,depth){for(const e of byParent.get(parent)||[]){rows.push({entry:e,depth});if(e.directory&&expanded.has(e.path))walk(e.path,depth+1);}}walk("",0);return rows;
 }
 function reconcileTreeExpansion(expanded,tree){if(!tree||tree.limited||tree.unreadable?.length)return;const dirs=new Set(tree.entries.filter(e=>e.directory).map(e=>e.path));for(const p of expanded)if(!dirs.has(p))expanded.delete(p);}
 // Bound each displayed page by characters and lines, including pathological single-line logs.
 function logPageRanges(content){
  const ranges=[];let start=0;
  while(start<content.length){let end=start,lines=0;const limit=Math.min(content.length,start+524288);
   while(end<limit&&lines<2000){const newline=content.indexOf("\n",end);if(newline<0||newline>=limit){end=limit;break;}end=newline+1;lines++;}
   if(end<content.length&&end>start&&/[\uD800-\uDBFF]/.test(content[end-1])&&/[\uDC00-\uDFFF]/.test(content[end]))end--;
   ranges.push([start,end]);start=end;
  }return ranges.length?ranges:[[0,0]];
 }
 const api={logPageRanges,visibleTreeRows,reconcileTreeExpansion,matchPackage,matchLogArtwork,logGroupSummary,logCategory,internal,groupLogs,newestLogGroups,labels,visibleCategories,diagnosticPaths,severity,updateCandidate,updateGroups,deleteKey,deletable,reconcileDeletion,packageSnapshot,refreshMetadata};
 if(typeof module!=="undefined")module.exports=api;else root.SparkUsbLibrary=api;
})(typeof globalThis!=="undefined"?globalThis:this);
