"use strict";
// Classification is convenience only. Native commands still validate every URL
// and manifest before any source is added.
const SparkSourceInput=(()=>{
 function classify(value){
  const raw=String(value||"").trim();
  if(raw.length>8192||/[\x00-\x1f\x7f]/.test(raw))throw Error("Enter one repository or manifest URL.");
  let u;try{u=new URL(raw);}catch{throw Error("Enter a GitHub repository URL or a direct HTTPS JSON manifest URL.");}
  if(u.protocol!=="https:"||!u.hostname||u.username||u.password||u.port||u.hash)throw Error("Use a plain HTTPS repository or manifest URL.");
  const parts=u.pathname.split("/").filter(Boolean);
  if(u.hostname==="github.com"){
   if(parts.length===2&&!u.search&&parts.every(p=>/^[A-Za-z0-9_.-]+$/.test(p)&&p!=="."&&p!==".."))return {kind:"repository",url:u.href};
   // GitHub's normal file-view links use the same ref/path layout as raw URLs.
   if(parts.length>=5&&parts[2]==="blob"&&/\.json$/i.test(parts.at(-1))&&!u.search){
    return {kind:"manifest",url:"https://raw.githubusercontent.com/"+[...parts.slice(0,2),...parts.slice(3)].join("/")};
   }
   throw Error("Use a GitHub repository URL or a JSON manifest file link, not a releases or branch page.");
  }
  if(/\.json$/i.test(u.pathname))return {kind:"manifest",url:u.href};
  throw Error("Manifest links must point directly to a JSON file.");
 }
 return {classify};
})();
if(typeof module!=="undefined")module.exports=SparkSourceInput;
