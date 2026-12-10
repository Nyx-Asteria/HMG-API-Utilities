"use strict";
const assert=require("node:assert/strict"),fs=require("node:fs"),vm=require("node:vm"),path=require("node:path");
const app=fs.readFileSync(path.join(__dirname,"../ui/app.js"),"utf8");
function extract(start,end){const a=app.indexOf(start),b=app.indexOf(end,a);assert(a>=0&&b>a);return app.slice(a,b);}
const source={key:"a/b",enabled:true,packages:[{id:"p",name:"Package"},{id:"q",name:"Second"}],history:[{tag_name:"v2-rc.1"},{tag_name:"v1"}]};
const ctx=vm.createContext({sources:[source],packageReleaseHistory:(s,p)=>s.history,preferredRelease:(s,p)=>s.history[0]});
vm.runInContext(extract("function appendCollectionMembers(","async function addToCollection(")+extract("function collectionMembers(","function collectionInstall(group,")+"this.api={appendCollectionMembers,collectionInstallReview};",ctx);
const api=ctx.api,member={repository:"a/b",packageId:"p",tag:"v1"},group={members:[]},other={members:[]};
api.appendCollectionMembers(group,[member,{...member,tag:null},{repository:"a/b",packageId:"q",tag:null}]);
api.appendCollectionMembers(other,[member]);assert.equal(group.members.length,2);assert.equal(other.members.length,1);
assert.equal(group.members[0].tag,"v1");other.members[0].tag=null;assert.equal(group.members[0].tag,"v1");
let result=api.collectionInstallReview(group);assert.equal(result.issues.length,0);assert.equal(result.requests[0].tag,"v1");assert.equal(result.requests[0].explicit,true);assert.equal(result.requests[1].explicit,false);
source.history=[{tag_name:"v3"}];result=api.collectionInstallReview(group);assert.match(result.issues[0],/pinned release v1 unavailable/);assert.equal(group.members[0].tag,"v1");
source.enabled=false;assert.equal(api.collectionInstallReview(group).issues.length,2);
source.enabled=true;source.discovery={status:"mapping_error"};assert.equal(api.collectionInstallReview(group).issues.length,2);
assert.equal(api.collectionInstallReview({members:[]}).issues.length,1);
console.log("Collection membership, pinned releases and unavailable sources passed");
