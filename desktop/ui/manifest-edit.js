"use strict";
(function(root){
 function removePackage(model,id){
  if(!Array.isArray(model?.packages)||!model.packages.some(p=>p.id===id))throw Error("Unknown package");
  if(model.packages.length===1)throw Error("A manifest must contain at least one package. Remove the repository instead.");
  const distribution=model.distribution??[];
  if(!Array.isArray(distribution))throw Error("Invalid distribution list; correct the raw JSON first.");
  const next=[];
  for(const r of distribution){
   if(!r||!Array.isArray(r.packages)||r.packages.some(p=>typeof p!=="string")||(r.members!==undefined&&!Array.isArray(r.members)))throw Error("Invalid distribution rule; correct the raw JSON first.");
   if(!r.packages.includes(id)){next.push(r);continue;}
   const packages=r.packages.filter(p=>p!==id);
   if(!packages.length)continue;
   const rule={...r,packages};
   if(r.members!==undefined)rule.members=r.members.filter(m=>m?.package!==id);
   next.push(rule);
  }
  // Dependencies/conflicts describe actual runtime requirements, not catalog membership.
  // Never erase them merely because a package is removed from the catalog.
  return {...model,packages:model.packages.filter(p=>p.id!==id),distribution:next};
 }
 function screenshots(p){
  return Array.from({length:10},(_,index)=>({index,path:p?.["preview_"+index]})).filter(x=>typeof x.path==="string"&&x.path.trim()).map(x=>({...x,path:x.path.trim()}));
 }
 const api={removePackage,screenshots};
 if(typeof module!=="undefined"&&module.exports)module.exports=api;else root.SparkManifest=api;
})(typeof globalThis!=="undefined"?globalThis:this);
