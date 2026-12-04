"use strict";
const SparkProvenance=(()=>{
 function repoKey(value){
  if(typeof value!=="string")return null;
  const m=value.trim().match(/^https:\/\/github\.com\/([a-z0-9_.-]+)\/([a-z0-9_.-]+)\/?$/i);
  if(!m||[m[1],m[2]].some(x=>x==="."||x===".."))return null;
  return (m[1]+"/"+m[2].replace(/\.git$/i,"")).toLowerCase();
 }
 // A common declared release asset is provisional evidence, not verified membership.
 // Return unknown when there is no selected/inspected physical distribution.
 function scope(owner,target,relation){
  if(relation.repository){const required=repoKey(relation.repository);if(!required)return null;if(!target.repository)return null;if(target.repository!==required)return false;}
  if(!relation.bundled)return true;
  if(owner.repository&&target.repository&&owner.repository!==target.repository)return false;
  if(owner.verifiedBundle&&target.verifiedBundle)return owner.verifiedBundle===target.verifiedBundle;
  if(owner.verifiedBundle&&target.verifiedStandalone||target.verifiedBundle&&owner.verifiedStandalone)return false;
  return null;
 }
 return {repoKey,scope};
})();
if(typeof module!=="undefined")module.exports=SparkProvenance;
