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
assert.equal(U.logCategory("HMGAPI/logs/core.log"),"Other HMG-API Official");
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
