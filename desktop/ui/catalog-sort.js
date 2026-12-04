"use strict";
const SparkCatalogSort=(()=>{
 const collator=new Intl.Collator(undefined,{numeric:true,sensitivity:"base"});
 function timestamp(value){const t=typeof value==="string"?Date.parse(value):NaN;return Number.isFinite(t)?t:-Infinity;}
 function sort(rows,mode,history){
  const decorated=rows.map(row=>{
   const latest=Math.max(-Infinity,...history(row.s,row.p).filter(r=>!r.draft).map(r=>timestamp(r.published_at)));
   const pushed=timestamp(row.s.pushed_at);
   return {row,date:mode==="updated"?Math.max(pushed,latest):latest};
  });
  decorated.sort((a,b)=>{
   if(mode==="updated"||mode==="release_date"){if(a.date!==b.date)return a.date>b.date?-1:1;}
   return collator.compare(a.row.p.name,b.row.p.name)||collator.compare(a.row.s.key,b.row.s.key)||collator.compare(a.row.p.id,b.row.p.id);
  });
  return decorated.map(x=>x.row);
 }
 return {sort};
})();
if(typeof module!=="undefined")module.exports=SparkCatalogSort;
