"use strict";
const assert=require("node:assert/strict"),U=require("../ui/usb-library.js");
const c={id:"dev.lemoyne.comfort",version:"2.0.0",sha256:"abc"};
const s={key:"owner/comfort",packages:[{id:"comfort",internalId:c.id,tile:"tile.png"}]};
assert.equal(U.matchPackage(c,[s]).p.tile,"tile.png");
assert.equal(U.matchPackage(c,[s,{...s,key:"other/comfort"}]),null);
assert.equal(U.matchPackage(c,[s,{...s,key:"other/comfort"}],{repository:s.key}).s.key,s.key);
assert.equal(U.matchPackage({...c,id:"unknown"},[s]),null);
assert.equal(U.logCategory("NCPU_logs/NCPU_Session_1_Short"),"NCPU");
assert.equal(U.logCategory("HMGAPI/Comfort_logs/Comfort_Session_2_Long.txt"),"Comfort");
assert.equal(U.logCategory("photos/image.png"),null);
assert.equal(U.internal("HMGAPI/SPARK-TXN-123/file"),true);
console.log("USB Library identity and log classification checks passed");

const grouped=U.groupLogs([{path:"NCPU_logs/NCPU_Session_1_Long.txt"},{path:"NCPU_logs/NCPU_Session_1_Short"},{path:"NCPU_logs/NCPU_Session_2_Short"}]);assert.equal(grouped.length,2);assert.equal(grouped[0].files[0].kind,"short");

assert.equal(U.labels.NCPU,"CarPlay Ultra");assert.equal(U.labels.NWP,"Wireless Projection");assert.deepEqual(U.visibleCategories([{path:"NCPU_logs/NCPU_Session_1_Short"},{path:"Comfort_logs/Comfort_Session_1_Short.txt"},{path:"photos/image.png"}]),["NCPU","Comfort"]);assert.deepEqual(U.visibleCategories([]),[]);assert.deepEqual(U.visibleCategories([{path:"SPARK-TXN-123/unknown.log"}]),[]);

assert.equal(U.severity("[Status] ready"),"status");assert.equal(U.severity("  [WARNING] check"),"warning");assert.equal(U.severity("[Error] failed"),"error");assert.equal(U.severity("legacy error text"),null);assert.equal(U.severity("a value [Error] in text"),null);

const compare=require("../ui/versions.js").compare;
assert.equal(U.updateCandidate({version:"2.0.0",sha256:"a"},{tag_name:"v2.1.0"},compare).state,"available");
assert.equal(U.updateCandidate({version:"2.0.0",sha256:"a"},{tag_name:"v1.9.0"},compare).state,"current");
assert.equal(U.updateCandidate({version:"2.0.0",sha256:"a"},{tag_name:"main"},compare).state,"review");
assert.equal(U.updateCandidate({version:"2.0.0",sha256:"a"},{tag_name:"v3.0.0",sha256:"a"},compare).state,"current");
assert.equal(U.updateCandidate({version:"2.0.0",sha256:"a"},{tag_name:"v2.0.0",sha256:"b"},compare).state,"review");
const updates=U.updateGroups([{repository:"a/b",packageId:"x",update:{state:"available",tag:"v2"}},{repository:"a/b",packageId:"x",update:{state:"available",tag:"v2"}}]);assert.equal(updates.length,1);assert.equal(updates[0].rows.length,2);

const deletionRows=[{filename:"one.zip",package:{sha256:"a"},association:{lock_state:"unlocked"}},{filename:"two.zip",package:{sha256:"b"},association:{lock_state:"locked"}},{filename:"three.zip",package:{sha256:"c"},association:{lock_state:"unknown"}}];const deletionSelection=new Set(deletionRows.map(U.deleteKey));assert.deepEqual(U.reconcileDeletion(deletionRows,deletionSelection).map(r=>r.filename),["one.zip"]);assert.equal(U.reconcileDeletion([{...deletionRows[0],package:{sha256:"changed"}}],deletionSelection).length,0);

assert.deepEqual(U.diagnosticPaths([{path:"NCPU_logs/NCPU_Session_1_Short.log"},{path:"NCPU_logs/NCPU_Session_1_Short.log"},{path:"SPARK-TXN-123/hidden.log"},{path:"photos/image.png"},{path:"test.log",directory:true}]),["NCPU_logs/NCPU_Session_1_Short.log"]);

// Folder identity, unrelated files, and ambiguous session variants.
assert.equal(U.logCategory("random/NCPU_Session_1_Short.log"),"Unknown");
assert.equal(U.logCategory("NCPU_backup/a.log"),"Unknown");
assert.equal(U.logCategory("hmgapi/updates/manifest.json"),null);
assert.equal(U.logCategory("HMGAPI/other/test.log"),"Unknown");
assert.equal(U.logCategory("HMGAPI/logs/core.log"),"Unknown");
assert.equal(U.logCategory("HMGAPI/CarReports/report.json"),"Car Report");
assert.equal(U.logCategory("NCPU_logs/NWP_logs/conflict.log"),"Unknown");
assert.equal(U.logCategory("nCpU_LoGs/a.log"),"NCPU");
assert.equal(U.logCategory("SPARK-EDIT-123/NCPU_logs/a.log"),null);
const duplicate=U.groupLogs([{path:"NCPU_logs/NCPU_Session_1_Short.log"},{path:"NCPU_logs/NCPU_Session_1_Short.txt"}]);
assert.equal(duplicate[0].files.length,2);assert.equal(new Set(duplicate[0].files.map(f=>f.label)).size,2);

assert.equal(U.newestLogGroups([{path:"NCPU_logs/NCPU_Session_1_Short.log",modified:1},{path:"NCPU_logs/NCPU_Session_8_Short.log",modified:8}],"NCPU")[0].name,"NCPU_Session_8");
assert.equal(U.newestLogGroups([{path:"Unknown_logs/X_Session_1_Short.log"},{path:"Unknown_logs/X_Session_1_Long.log"}],"Unknown").length,2);

const mixed=U.newestLogGroups([{path:"Comfort_logs/legacy.log"},{path:"Comfort_logs/Comfort_Session_1_Short"},{path:"Comfort_logs/Comfort_Session_1_Long"}],"Comfort");
assert.equal(U.logGroupSummary(mixed),"1 session · 1 standalone file");
assert.equal(U.logGroupSummary(U.newestLogGroups([{path:"Comfort_logs/legacy.txt"}],"Comfort")),"1 standalone file");
assert.equal(U.matchLogArtwork("Comfort",[s])[0].p.tile,"tile.png");
assert.equal(U.matchLogArtwork("STBT",[{packages:[{name:"Standalone Turn-By-Turn"}]}]).length,1);
assert.equal(U.matchLogArtwork("Unknown",[s]).length,0);
assert.equal(U.matchLogArtwork("Comfort",[s,{...s,key:"other/comfort"}]).length,2);

// Package snapshot is insensitive to logs/metadata, but never incomplete trees.
const tree={entries:[{path:"HMGAPI",directory:true},{path:"HMGAPI/updates",directory:true},{path:"HMGAPI/updates/a.zip",directory:false,bytes:10,modified:123}]};
assert.equal(U.packageSnapshot(tree),U.packageSnapshot({entries:[...tree.entries,{path:"SPARK-Inventory.json",bytes:99,modified:555},{path:"NCPU_logs/session.log",bytes:100,modified:456}]}));
assert.notEqual(U.packageSnapshot(tree),U.packageSnapshot({entries:tree.entries.map(e=>e.directory?e:{...e,modified:124})}));
assert.equal(U.packageSnapshot({...tree,limited:true}),null);
assert.equal(U.packageSnapshot({...tree,unreadable:["HMGAPI/updates"]}),null);
const inv={entries:[{filename:"a.zip",package:c,association:{lock_state:"locked"}}]};
const meta={status:"present",manifest:{builds:[{filename:"A.zip",...c,locked:false}]}};
assert.equal(U.refreshMetadata(inv,{},meta).entries[0].association.lock_state,"unlocked");
assert.equal(U.refreshMetadata(inv,{}, {status:"invalid"}).entries[0].association.lock_state,"unknown");
assert.equal(U.refreshMetadata(inv,{}, {status:"present",manifest:{builds:[{filename:"A.zip",...c,sha256:"changed",locked:false}]}}).entries[0].association.lock_state,"unknown");
console.log("Package snapshot and metadata-only reconciliation checks passed");

assert(U.internal(".SPARK/Transactions/SPARK-TXN-example/anything.log"));
assert(U.internal(".spark/Inventory.json"));
assert.equal(U.logCategory(".SPARK/Transactions/session.log"),null);
assert(!U.internal("SPARK-notes/session.log"));

{
 const entries=[{path:"a",directory:true},{path:"a/x",directory:true},{path:"a/x/file.log"},{path:"b",directory:true},{path:"b/file.txt"},{path:".SPARK",directory:true},{path:".SPARK/Inventory.json"},{path:"orphan/file"},{path:"../unsafe"}];
 const expanded=new Set(["a","a/x","b",".SPARK","gone"]);
 assert.deepEqual(U.visibleTreeRows(entries,expanded).map(r=>[r.entry.path,r.depth]),[["a",0],["a/x",1],["a/x/file.log",2],["b",0],["b/file.txt",1]]);
 assert(U.visibleTreeRows(entries,expanded,true).some(r=>r.entry.path===".SPARK/Inventory.json"));
 expanded.delete("a");assert(!U.visibleTreeRows(entries,expanded).some(r=>r.entry.path==="a/x/file.log"));assert(expanded.has("a/x"));
 U.reconcileTreeExpansion(expanded,{entries,limited:true});assert(expanded.has("gone"));
 U.reconcileTreeExpansion(expanded,{entries});assert(!expanded.has("gone"));assert(expanded.has("a/x"));
 assert.equal(U.visibleTreeRows(Array.from({length:9000},(_,i)=>({path:"f"+i})),new Set()).length,8192);
 console.log("Nested USB tree expansion, internal filtering, bounds and pruning passed");
}

{
 const a="HMGAPI-RAW-LOGS-20261119-143035/",b="HMGAPI/HMGAPI-RAW-LOGS-20261120-101112/";
 const cases={"hmgapi-log.log":"HMG-API Core","hmgapi-log.log.1":"HMG-API Core","hmgapid.log":"HMG-API Daemon","hmgapid.log.2":"HMG-API Daemon","android-logcat.txt":"Android Logcat","hmgapi-filtered-logcat.txt":"HMG-API Logcat","collection.txt":"HMG-API Diagnostics","hmgapi-settings.json":"HMG-API Diagnostics","mods/example/config.json":"HMG-API Diagnostics","reports/car-report-synthetic.json":"Car Report","mods/wireless-carplay-aa/session.log":"NWP","mods/unknown/session.log":"Unknown","random.json":null,"random.txt":null};
 for(const [name,category] of Object.entries(cases)){assert.equal(U.logCategory(a+name),category);assert.equal(U.logCategory(b+name),category);}
 assert.equal(U.logCategory("random/hmgapi-settings.json"),null);assert.equal(U.logCategory("HMGAPI/updates/manifest.json"),null);assert.equal(U.logCategory(".SPARK/"+a+"hmgapi-log.log"),null);
 const groups=U.newestLogGroups([{path:a+"hmgapi-log.log"},{path:a+"hmgapi-log.log.1"},{path:b+"hmgapi-log.log"}],"HMG-API Core");assert.equal(groups.length,2);assert.equal(groups[0].files[0].path,b+"hmgapi-log.log");assert.equal(groups[1].files.length,2);assert.equal(U.logGroupSummary(groups),"2 collections");
 assert.equal(U.matchLogArtwork("NCPU",[{packages:[{name:"Nyx CarPlay Ultra"}]}]).length,1);assert.equal(U.matchLogArtwork("NWP",[{packages:[{name:"Nyx Wireless Projection"}]}]).length,1);assert.equal(U.matchLogArtwork("HMG-API Daemon",[{packages:[{name:"HMG-API"}]}]).length,1);
 console.log("Timestamped diagnostic exports, category separation and artwork aliases passed");
}

{
 const content="[Status] synthetic line\r\n".repeat(390000)+"x".repeat(200000)+"😀"+"\n[Error] final";
 const ranges=U.logPageRanges(content);assert(ranges.length>1);assert.equal(ranges[0][0],0);assert.equal(ranges.at(-1)[1],content.length);
 for(let i=0;i<ranges.length;i++){const [a,b]=ranges[i];assert(b>a&&b-a<=524288);assert(content.slice(a,b).split("\n").length<=2001);if(i)assert.equal(a,ranges[i-1][1]);}
 assert.equal(ranges.map(([a,b])=>content.slice(a,b)).join(""),content);
 const unicode="x".repeat(524287)+"😀";assert.deepEqual(U.logPageRanges(unicode),[[0,524287],[524287,524289]]);assert.deepEqual(U.logPageRanges(""),[[0,0]]);
 console.log("Bounded multi-megabyte log pages preserve complete text and Unicode boundaries");
}

assert.deepEqual(U.logPageRanges("short\n".repeat(2000)),[[0,12000]]);
assert.deepEqual(U.logPageRanges("short\n".repeat(2001)),[[0,12000],[12000,12006]]);
assert.deepEqual(U.logPageRanges("x".repeat(524289)),[[0,524288],[524288,524289]]);
