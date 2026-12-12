"use strict";
const fs=require("node:fs"),path=require("node:path"),assert=require("node:assert/strict"),vm=require("node:vm");
const app=fs.readFileSync(path.join(__dirname,"../ui/app.js"),"utf8");
const slice=(a,b)=>app.slice(app.indexOf(a),app.indexOf(b,app.indexOf(a)));
const v={id:"a",root:"F:",capacity:100,free:50};
const key=JSON.stringify([v.id,v.root,v.capacity]);
let resolveTree,treeStarted;const treeWait=new Promise(r=>resolveTree=r),started=new Promise(r=>treeStarted=r);
const calls=[],renders=[],selected=new Set(),selection={value:"0",options:[{}],replaceChildren(){}};
const status={},controls=[{dataset:{blocked:"false"}},{dataset:{blocked:"true"}}];
const ctx=vm.createContext({usbVolumes:[v],usbDestination:v,usbDiscovered:true,usbCache:new Map([[key,{enabled:true}]]),usbBusy:false,usbLockTask:null,selectionBusy:false,usbEpoch:0,usbRefreshRunning:false,usbRefreshPending:false,usbRefreshTask:null,usbFocusedPending:false,usbPassivePending:false,sourceBusy:false,sourceReady:true,usbKey:x=>JSON.stringify([x.id,x.root,x.capacity]),selectedUSB:()=>v,refreshInstallControls(){},$:id=>id==="usb-volume"?selection:id==="usb-inventory"?{querySelectorAll:q=>q==="[data-usb-selection]"?controls:[]}:id==="usb-recovery"?{querySelectorAll:()=>[]}:status,showCachedUSB:x=>renders.push(x),renderUSBInventory:x=>renders.push(x),usbDeleteSelection:selected,SparkUsbLibrary:{...require("../ui/usb-library.js"),deleteKey:r=>r.filename+":"+r.package.sha256},invoke:async(name)=>{calls.push(name);if(name==="list_usb_volumes")return [v];if(name==="inspect_usb_tree"){treeStarted();return treeWait;}if(name==="inspect_usb_volume")return {volume:v,entries:[],metadata:{status:"valid"}};if(name==="inspect_usb_metadata")return {volume:v,metadata:{status:"present",manifest:{builds:[]}}};if(name==="list_usb_recovery")return [];throw Error(name);}});
vm.runInContext(slice("function usbControls()","function capacity(")+slice("async function cacheUSB(","$(\"usb-refresh\").onclick=")+"\nthis.refresh=refreshUSB;this.finish=finishUSBMutation;this.controls=usbControls;this.edit=applyConfirmedUSBEdit;this.scan=scanUSB;this.cache=cacheUSB;",ctx);
(async()=>{
 ctx.controls();assert.equal(controls[0].disabled,false);assert.equal(controls[1].disabled,true);
 const poll=ctx.refresh(false);await started;
 ctx.selectionBusy=true;ctx.controls();assert.equal(controls[0].disabled,true);
 let finished=false;const done=ctx.finish().then(()=>finished=true);await Promise.resolve();assert.equal(finished,false);
 resolveTree({fingerprint:"old",entries:[]});await Promise.all([poll,done]);
 assert.equal(finished,true);assert.equal(ctx.usbCache.get(key).tree,null);assert.equal(ctx.usbCache.get(key).enabled,true);
 assert.equal(controls[0].disabled,false);assert.equal(controls[1].disabled,true);
 assert.equal(calls.filter(x=>x==="inspect_usb_tree").length,1);
 assert.equal(calls.filter(x=>x==="inspect_usb_volume").length,1);
 const row={filename:"one.zip",package:{sha256:"abc"},association:{lock_state:"unlocked"}},other={filename:"two.zip",package:{sha256:"def"},association:{lock_state:"unlocked"}};
 ctx.usbCache.get(key).inventory.entries=[row,other];selected.add("one.zip:abc");selected.add("two.zip:def");
 ctx.selectionBusy=true;ctx.edit(v,[row],true);
 assert.equal(ctx.usbCache.get(key).inventory.entries[0].association.lock_state,"locked");
 assert.equal(selected.has("one.zip:abc"),false);assert.equal(selected.has("two.zip:def"),true);assert.equal(controls[0].disabled,true);
 ctx.edit(v,[other],null);assert.equal(ctx.usbCache.get(key).inventory.entries.length,1);assert.equal(selected.size,0);
 // Invalidate a passive scan while a lock transaction is pending. It must
 // not promote to a blocking full refresh or overwrite the confirmed cache.
 ctx.selectionBusy=false;ctx.usbCache.get(key).enabled=true;
 ctx.usbLockTask={};ctx.usbRefreshPending=false;ctx.usbPassivePending=false;
 const scan=ctx.scan(false,false);ctx.usbEpoch++;
 await scan;
 assert.equal(ctx.usbRefreshPending,false);assert.equal(ctx.usbPassivePending,true);assert.equal(ctx.usbBusy,false);
 ctx.usbLockTask=null;ctx.usbPassivePending=false;ctx.usbCache.get(key).tree={fingerprint:"before",entries:[]};ctx.usbCache.get(key).lastFullScan=Date.now();
 await ctx.cache(v,false,ctx.usbEpoch);
 assert.equal(calls.filter(x=>x==="inspect_usb_metadata").length,1);
 assert.equal(calls.filter(x=>x==="inspect_usb_volume").length,1);
 // A completed install that has already verified inventory/recovery does not
 // request another synchronous full scan.
 ctx.usbCache.get(key).enabled=true;ctx.selectionBusy=true;
 const count=calls.length;await ctx.finish(v);
 assert.equal(calls.length,count);assert.equal(ctx.selectionBusy,false);assert.equal(ctx.usbBusy,false);
 console.log("USB mutation refresh waits for authoritative inventory; selection controls recover; stale passive scans stay passive");
})().catch(e=>{console.error(e);process.exitCode=1;});
