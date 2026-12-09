"use strict";
const assert=require("node:assert/strict");
const S=require("../ui/selection.js");
const history=[{tag_name:"v2"},{tag_name:"v1"}];
assert.equal(S.choose({history,preferred:history[0]}).tag,"v2");
assert.equal(S.choose({history,preferred:history[0],manual:"v1"}).tag,"v1");
assert.equal(S.choose({history,preferred:history[0],manual:"missing"}).tag,null);
assert.equal(S.choose({history,preferred:null}).tag,null);
const c={id:"example",version:"1",sha256:"a".repeat(64)};
const root={asset:"direct.zip",candidate:{...c,path:"(archive root)"},memberCount:1},wrap={asset:"wrapper.zip",candidate:{...c,path:"HMGAPI/updates/direct.zip"},memberCount:1};
assert.equal(S.uniqueCandidate([wrap,root]).asset,"direct.zip");
assert.equal(S.uniqueCandidate([root,{...wrap,candidate:{...wrap.candidate,sha256:"b".repeat(64)}}]),null);
assert.equal(S.uniqueCandidate([]),null);
const row={repository:"owner/repo",packageId:"example",name:"Example",tag:"v1",candidate:root};
assert.deepEqual(S.buildRequests([row]).requests,[{repository:"owner/repo",packageId:"example",tag:"v1"}]);
assert.equal(S.buildRequests([row,{...row,packageId:"other",candidate:null}]).requests.length,0);
assert.equal(S.buildRequests([row,row]).requests.length,0);
assert.equal(S.buildRequests([{...row,error:"stale"}]).requests.length,0);
console.log("Selection and exact-candidate review tests passed");

const channelHistory=[{tag_name:"v3-rc",prerelease:true},{tag_name:"v2",prerelease:false},{tag_name:"v1",prerelease:false}];
assert.equal(S.preferredTarget(channelHistory,"stable").tag_name,"v2");
assert.equal(S.preferredTarget(channelHistory,"prerelease").tag_name,"v3-rc");
assert.equal(S.preferredTarget(channelHistory,"commit","missing"),null);
for(const preference of ["stable","prerelease","commit"]){
 assert.equal(S.preferredTarget(channelHistory.slice(0,1),preference).tag_name,"v3-rc");
 assert.equal(S.preferredTarget([{tag_name:"v1",prerelease:false}],preference).tag_name,"v1");
 assert.equal(S.preferredTarget([],preference),null);
}
assert.equal(S.buildRequests([{...row,tag:"v2",candidate:null,error:"Inspection failed"}]).requests.length,0);
