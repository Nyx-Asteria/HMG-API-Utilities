"use strict";
const assert=require("node:assert/strict");
const V=require("../ui/versions.js");
for(const [a,b,c] of [["1.1.0-rc.9","1.1.0-rc.10",-1],["1.1.0-rc.99","1.1.0",-1],["1.1","v1.1.0+build",0],["1.1.0-rc.01","1.1.0-rc.2",1],["1.1.0-rc","1.1.0-rc.1",-1],["1.1.0-rc.1","1.1.0-rc.a",-1]])assert.equal(V.compare(a,b),c);
for(const [v,r,w] of [["2.1.0",">=2.0",true],["3.0.0","^2.0",false],["2.1.5","~2.1",true],["3.0.0",">=2.1 <3",false],["2.0.0-rc.10",">=2.0.0-rc.9",true],["2.0.0-rc.1",">=2.0.0",false],["0.2.4","^0.2.1",true],["0.3.0","^0.2.1",false],["0.0.2","^0.0.1",true],["1.1.0-beta.2",">=1.1.0-rc.1",false],["1.1.0","1.1",true],["release-main",">=1",null],["1.0","1.x",null],["1.0",">=2 nonsense",null]])assert.equal(V.satisfies(v,r),w,`${v} ${r}`);
assert.equal(V.satisfies("1.1.0-rc.1",">=1.1.0",true),true);
assert.equal(V.satisfies("1.1.0-beta.1",">=1.1.0-rc.1",true),false);
assert.equal(V.satisfies(undefined,"*"),true);
console.log("Version semantics checks passed");
