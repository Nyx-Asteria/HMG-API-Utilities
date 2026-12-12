"use strict";
const fs=require("node:fs"),path=require("node:path"),assert=require("node:assert/strict"),vm=require("node:vm");
const app=fs.readFileSync(path.join(__dirname,"../ui/app.js"),"utf8"),html=fs.readFileSync(path.join(__dirname,"../ui/index.html"),"utf8");
const ids=[...html.matchAll(/\bid="([^"]+)"/g)].map(x=>x[1]);
assert.equal(new Set(ids).size,ids.length,"duplicate HTML IDs");
for(const m of app.matchAll(/\$\("([^"]+)"\)/g))assert(ids.includes(m[1]),"Missing static element "+m[1]);
const start=app.indexOf("function setInstallAvailability("),end=app.indexOf("function refreshInstallControls(",start);
const ctx=vm.createContext({usbVolumes:[{}],usbBusy:false,usbLockTask:null});
vm.runInContext(app.slice(start,end)+"\nthis.apply=setInstallAvailability;",ctx);
const wrap={classList:{contains:()=>true},setAttribute(k,v){this[k]=v;}},button={dataset:{blockReason:"Pinned release unavailable"},parentElement:wrap};
ctx.apply(button,true);assert.equal(button.disabled,true);assert.equal(wrap.title,"Pinned release unavailable");
ctx.apply(button,false);assert.equal(button.disabled,false);assert.equal(wrap.title,"");
ctx.usbVolumes=[];ctx.apply(button,false);assert.equal(button.disabled,true);assert.equal(wrap.title,"Insert a USB to install");
const collect={};for(const missing of [false,true])for(const blocked of [false,true])for(const usbBusy of [false,true])for(const lock of [false,true])for(const collectionBlocked of [false,true]){ctx.usbVolumes=missing?[]:[{}];ctx.usbBusy=usbBusy;ctx.usbLockTask=lock?{}:null;ctx.apply(button,blocked,collect,collectionBlocked);assert.equal(button.disabled,missing||blocked||usbBusy||lock);assert.equal(collect.disabled,blocked||usbBusy||lock||collectionBlocked);}
console.log("Static UI contract and shared install availability passed (32 paired states)");

assert(!app.includes("usb_install_enabled"),"Normal installation must not depend on a launch gate");
assert(app.includes('invoke("prepare_usb_recovery"'),"Normal installation prepares a durable transaction");
const media=fs.readFileSync(path.join(__dirname,"../src-tauri/src/media.rs"),"utf8");
assert(!media.includes("SPARK_EXPERIMENTAL_USB_WRITE"),"Native writes must not require launch environment variable");
assert(media.includes("Explicit installation confirmation required"),"Explicit confirmation remains required");

const normal=app.slice(app.indexOf("async function prepareInstall("),app.indexOf("async function syncLibrary("));
assert(!normal.includes("confirmUsbInstall(review)"),"Normal explicit install must not prompt twice");
assert(normal.includes("review_usb_install")&&normal.includes("usbKey(review.volume)!==usbKey(v)"),"Native review and exact destination validation remain");
assert(!normal.includes('installResult("Installation complete"'),"Success belongs in footer");
const deletion=app.slice(app.indexOf("async function deleteUSBSelection("),app.indexOf("// Static SVG geometry"));
assert(!deletion.includes("confirmAction("),"Explicit package deletion must not prompt twice");
assert(deletion.includes("reconcileDeletion")&&deletion.includes("confirmed:true"),"Deletion rechecks selection and retains native authority");
assert(app.includes("confirmUsbInstall(resumed)"),"Interrupted installation still requires recovery review");
console.log("Explicit operation authorization and nonmodal success checks passed");

assert(html.includes('id="locked-version-policy"'));
assert(normal.includes("locked_review_token")&&normal.includes("lockedOverride"),"Ask answer must bind to native review");
assert(normal.includes("skipped_locked")&&normal.includes("skipNotice"),"Skipped updates remain visible");

assert(normal.includes('const completedRequests=requests.filter')&&normal.includes('for(const r of completedRequests)'),"Skipped requests must stay selected for retry");

// Actual collection eligibility helper: unreleased, stale pin, disabled source and mapping failures.
{
 const from=app.indexOf("function collectionAdditionReason("),to=app.indexOf("function updateSelectionToolbar(",from);
 const pkg={id:"mod",name:"Mod"},source={key:"owner/repo",enabled:true,packages:[pkg],history:[]};
 const ctx=vm.createContext({sources:[source],packageReleaseHistory:s=>s.history});
 vm.runInContext(app.slice(from,to)+"\\nthis.reason=collectionAdditionReason;this.issue=collectionAdditionIssue;".replace("\\n","\n"),ctx);
 const member={repository:source.key,packageId:pkg.id,tag:null};
 assert.match(ctx.issue([member]),/No installable published release/);
 source.history=[{tag_name:"v1",prerelease:true}];assert.equal(ctx.issue([member]),"");
 assert.match(ctx.issue([member,{...member,tag:"v0"}]),/Selected release unavailable/);
 source.discovery={status:"mapping_error"};assert.match(ctx.issue([member]),/Refresh or correct/);
 source.discovery=null;source.enabled=false;assert.match(ctx.issue([member]),/unavailable/);
 source.enabled=true;assert.equal(ctx.issue([member]),"");
 assert.match(ctx.issue([{...member,packageId:"missing"}]),/unavailable/);
 console.log("Collection addition release eligibility checks passed");
}

{
 const start=app.indexOf("function drawCollections()"),end=app.indexOf("async function loadCollections()",start),pages=app.slice(start,end);
 assert(pages.includes("makeDialog(name)")&&pages.includes("d.showModal()"),"Collection detail uses shared page stack");
 assert(!pages.includes("All collections")&&!pages.includes('el("button","Add packages")'),"No redundant internal navigation or picker");
 assert(pages.includes("d.refreshCollectionDetails=draw")&&app.includes("entry.node.refreshCollectionDetails?.()"),"Open collection refreshes in place");
 assert(pages.includes("m.tag")&&pages.includes("Unavailable"),"Unavailable pins stay explicit");
 console.log("Dedicated collection page structural checks passed");
}

// Exercise real shared navigation functions with minimal DOM doubles.
{
 const from=app.indexOf("function basePage()"),to=app.indexOf("async function controlWindow",from);
 const hub={id:"hub",hidden:false,querySelectorAll:()=>[replacement],querySelector:()=>null};
 const usb={id:"usb",hidden:true},chrome={"window-back":{},"window-page-title":{}};
 const oldFocus={isConnected:true,focus(){this.focused=true;}},replacement={isConnected:true,dataset:{collectionName:"Renamed"},focus(){this.focused=true;}};
 const doc={activeElement:oldFocus};
 const main={scrollTop:142,append(n){n.isConnected=true;}};
 const page={dataset:{pageTitle:"Original"},collectionName:"Renamed",isConnected:false,focus(){doc.activeElement=this;},remove(){this.isConnected=false;}};
 const ctx=vm.createContext({document:doc,main,window:{matchMedia:()=>({matches:true})},pageStack:[],pageScroll:new Map(),activePage:"hub",$:id=>({hub,usb,...chrome})[id]});
 vm.runInContext(app.slice(from,to)+"\nthis.push=pushPage;this.pop=popPage;",ctx);
 ctx.push(page);assert.equal(main.scrollTop,0);assert.equal(hub.hidden,true);assert.equal(chrome["window-page-title"].textContent,"Original");
 main.scrollTop=77;oldFocus.isConnected=false;ctx.pop(page);assert.equal(main.scrollTop,142);assert.equal(hub.hidden,false);assert.equal(replacement.focused,true);assert.equal(chrome["window-back"].hidden,true);
 console.log("Shared collection navigation and replacement focus regression passed");
}

{
 const from=app.indexOf("function renderUSBInventory("),to=app.indexOf("let logTab=",from),usb=app.slice(from,to);
 assert(usb.includes("usb-package-toolbar")&&usb.includes("usb-delete-actions"),"Separate update and deletion toolbar groups");
 assert(usb.includes("controls.append(lock,del,pick)")&&usb.includes("card.append(updateSlot,controls)"),"Fixed trailing controls regardless of update availability");
 assert(!usb.includes("lockLabel")&&usb.includes('lock.setAttribute("aria-pressed"')&&usb.includes('lock.setAttribute("aria-busy"'),"Icon-only lock retains accessible state");
 assert(usb.includes("queueUSBLock")&&usb.includes("reconcileDeletion"),"Existing native mutation paths retained");
 console.log("USB package layout and accessible lock state contracts passed");
}

{
 const from=app.indexOf('$("link-community").onclick='),to=app.indexOf("async function sourceAction",from),link=app.slice(from,to);
 assert(link.includes("community-link-list")&&link.includes("community-link-footer"),"Community review has separate list and footer");
 assert(link.includes("row.identical&&!row.local_override"),"Only unchanged unmodified rows preselected");
 assert(link.includes("rows.filter(r=>selected.has(r.key)).map(({key,expected,proposed})"),"Exact selected review payload preserved");
 assert(link.includes("confirmed:true")&&link.includes("if(!accepted)return"),"Explicit selected acceptance required");
 assert(app.includes('usbTab="packages";selectUSBTab("packages")'),"Reentry must not overwrite remembered contents scroll");
 console.log("Community manifest review and USB reentry contracts passed");
}

{
 const from=app.indexOf("let logTab="),to=app.indexOf("function logArtwork",from),nav=app.slice(from,to);
 assert(nav.includes("usbLogPage={node,category,volume:usbKey(v),scroll:main.scrollTop"),"USB detail has separate volume-bound navigation state");
 assert(nav.includes('main.append(node);main.scrollTop=0')&&nav.includes("main.scrollTop=page.scroll"),"Open at top and restore library scroll");
 assert(app.includes('if(activePage==="usb"){closeUSBLogPage();return;}'),"Window back closes USB detail first");
 assert(app.includes("if(group.files.length>1){for(const e of group.files)"),"No redundant single-file tab");
 console.log("Dedicated USB log page navigation contracts passed");
}

{
 const from=app.indexOf("function embeddedLogViewer("),to=app.indexOf("function renderLogLibrary(",from),viewer=app.slice(from,to);
 assert(viewer.includes("SparkUsbLibrary.logPageRanges(content)")&&viewer.includes("content.slice(start,end)"),"Both raw and severity views bounded");
 assert(viewer.includes('invoke("copy_log_text",{text:content})')&&viewer.includes('invoke("export_usb_log",{id:v.id,root:v.root,relative:e.path})'),"Copy/export use full source not displayed page");
 const navFrom=app.indexOf("let logTab="),navTo=app.indexOf("function logArtwork",navFrom);
 const usb={hidden:false},focus={isConnected:true,focus(){this.restored=true;}},doc={activeElement:focus};
 const main={scrollTop:123,append(n){n.isConnected=true;}},volume={id:"v"};
 const ctx=vm.createContext({activePage:"usb",usbTab:"logs",main,document:doc,selectedUSB:()=>volume,usbKey:v=>v.id,$:id=>usb,el:()=>({dataset:{},remove(){this.isConnected=false;},focus(){}}),SparkUsbLibrary:{labels:{NCPU:"CarPlay Ultra"}},updatePageChrome(){},animatePage(){},renderUSBExtras(){}});
 vm.runInContext(app.slice(navFrom,navTo)+"\nthis.open=openLogCategory;this.close=closeUSBLogPage;this.current=()=>usbLogPage;",ctx);
 ctx.open(volume,"NCPU","a.log");assert.equal(usb.hidden,true);assert.equal(main.scrollTop,0);assert.equal(ctx.current().volume,"v");ctx.close();assert.equal(usb.hidden,false);assert.equal(main.scrollTop,123);assert.equal(focus.restored,true);assert.equal(ctx.current(),null);
 ctx.open({id:"different"},"NCPU");assert.equal(ctx.current(),null);
 console.log("Bounded viewer and actual USB log navigation checks passed");
}
