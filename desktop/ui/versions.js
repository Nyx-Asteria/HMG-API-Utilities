"use strict";
// Independent implementation of documented HMG-API version semantics.
// Invalid/unsupported inputs return null (unknown), never a compatibility pass.
const SparkVersions=(()=>{
 function parse(value){
  if(typeof value!=="string"||value.length>256)return null;
  const m=value.trim().match(/^v?(\d+(?:\.\d+){0,2})(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$/);
  if(!m)return null;
  const n=m[1].split(".").map(Number);if(n.some(x=>!Number.isInteger(x)||x>2147483647))return null;
  while(n.length<3)n.push(0);
  return {n,tag:m[2]?m[2].split("."):[]};
 }
 function cmp(a,b){
  for(let i=0;i<3;i++)if(a.n[i]!==b.n[i])return Math.sign(a.n[i]-b.n[i]);
  if(!a.tag.length||!b.tag.length)return Math.sign(b.tag.length-a.tag.length);
  for(let i=0;i<Math.min(a.tag.length,b.tag.length);i++){
   const x=a.tag[i],y=b.tag[i];if(x===y)continue;
   const nx=/^(0|[1-9]\d*)$/.test(x),ny=/^(0|[1-9]\d*)$/.test(y);
   if(nx&&ny&&x.length!==y.length)return Math.sign(x.length-y.length);
   if(nx!==ny)return nx?-1:1;
   return x<y?-1:1;
  }
  return Math.sign(a.tag.length-b.tag.length);
 }
 function compare(a,b){const x=parse(a),y=parse(b);return x&&y?cmp(x,y):null;}
 function satisfies(value,range,core=false){
  if(range==null||typeof range==="string"&&["","*"].includes(range.trim()))return true;
  if(typeof range!=="string"||range.length>256)return null;
  let have=parse(value);if(!have)return null;
  if(core&&!range.includes("-"))have={n:have.n,tag:[]};
  const checks=[];
  for(const token of range.trim().split(/\s+/)){
   const m=token.match(/^(>=|<=|>|<|=|\^|~)?(.+)$/);if(!m)return null;
   const want=parse(m[2]);if(!want)return null;
   const c=cmp(have,want),op=m[1]||"=";
   checks.push(op===">="?c>=0:op==="<="?c<=0:op===">"?c>0:op==="<"?c<0:op==="="?c===0:op==="^"?c>=0&&have.n[0]===want.n[0]&&(want.n[0]!==0||have.n[1]===want.n[1]):c>=0&&have.n[0]===want.n[0]&&have.n[1]===want.n[1]);
  }
  return checks.every(Boolean);
 }
 return {compare,satisfies};
})();
if(typeof module!=="undefined")module.exports=SparkVersions;
