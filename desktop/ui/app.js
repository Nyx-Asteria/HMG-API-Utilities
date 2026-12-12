"use strict";
const $ = id => document.getElementById(id);
const invoke = window.__TAURI__?.core?.invoke;
let state = {schema_version:1,theme:"kia",display_mode:"icons",catalog_sort:"alphabetical",locked_version_policy:"ask"};
let busy = false, ready = false;
function render(){
  document.documentElement.dataset.theme=state.theme;
  $("theme").value=state.theme; $("view").value=state.display_mode; $("locked-version-policy").value=state.locked_version_policy||"ask";
  $("hub-sort").value=state.catalog_sort||"alphabetical"; $("hub-view").value=state.display_mode; $("catalog").dataset.mode=state.display_mode;
  for(const id of ["theme","view","hub-view","hub-sort","locked-version-policy"]) $(id).disabled=busy||!ready;
 const collections=$("collections").getAttribute("aria-pressed")==="true";$("hub-sort").disabled=$("hub-view").disabled=busy||!ready||collections;
}
const main=document.querySelector("main"), pageStack=[], pageScroll=new Map();
let activePage="hub",mainReturn=null,usbTab="packages";
let usbTreeVolume=null,usbTreeScroll=0,usbTreeRenderKey=null;const usbExpanded=new Set();
function basePage(){return $(activePage);}
function visiblePage(){return activePage==="usb"?usbLogPage?.node||basePage():pageStack.at(-1)?.node||basePage();}
function updatePageChrome(){
 const entry=activePage==="usb"?usbLogPage:pageStack.at(-1);
 $("window-back").hidden=!entry;
 $("window-page-title").hidden=!entry;
 $("window-page-title").textContent=entry?.node.dataset.pageTitle||"";
}
function animatePage(node,back=false){
 if(window.matchMedia("(prefers-reduced-motion: reduce)").matches)return;
 node.getAnimations?.().forEach(a=>a.cancel());
 node.animate?.([{opacity:.25,transform:"translateX("+(back?-9:9)+"px)"},{opacity:1,transform:"translateX(0)"}],{duration:160,easing:"ease-out"});
}
$("window-back").onclick=()=>{if(activePage==="usb"){closeUSBLogPage();return;}const top=pageStack.at(-1);if(top)popPage(top.node);};
function navigate(page){
  if(page==="usb"){enterUSB();return;}
  if(activePage==="usb"){leaveUSB(page);return;}
  if(!document.querySelector('nav button[data-page="'+page+'"]'))return;
  if(!pageStack.length)pageScroll.set(activePage,main.scrollTop);
  while(pageStack.length)pageStack.pop().node.remove();
  activePage=page;
  document.querySelectorAll("nav button").forEach(b=>{if(b.dataset.page===page)b.setAttribute("aria-current","page");else b.removeAttribute("aria-current");});
  for(const s of main.children)s.hidden=s.id!==page;
  main.scrollTop=pageScroll.get(page)||0;
  updatePageChrome();animatePage(basePage());
  if(page==="usb"&&!usbDiscovered&&!usbBusy&&!selectionBusy)refreshUSB();
}
function pushPage(node){
  const origin=visiblePage();
  if(node.isConnected)return;
  if(!pageStack.length)pageScroll.set(activePage,main.scrollTop);
  pageStack.push({node,origin,scroll:main.scrollTop,focus:document.activeElement});
  origin.hidden=true;main.append(node);main.scrollTop=0;
  updatePageChrome();animatePage(node);
  node.tabIndex=-1;node.focus({preventScroll:true});
}
function popPage(node){
  const entry=pageStack.at(-1);if(!entry||entry.node!==node)return;
  pageStack.pop();node.remove();entry.origin.hidden=false;main.scrollTop=entry.scroll;
  updatePageChrome();animatePage(entry.origin,true);
  const fallback=node.collectionName?Array.from(entry.origin.querySelectorAll("[data-collection-name]")).find(b=>b.dataset.collectionName===node.collectionName)||entry.origin.querySelector("[data-collection-create]"):null;
  const focus=entry.focus?.isConnected?entry.focus:fallback;
  if(focus?.isConnected)focus.focus({preventScroll:true});
}
async function controlWindow(action){
  try{await invoke("window_control",{action});}catch(e){$("status").textContent="Window control failed: "+String(e);}
}
$("window-minimize").onclick=()=>controlWindow("minimize");
$("window-close").onclick=()=>controlWindow("close");
$("window-chrome").addEventListener("pointerdown",e=>{if(e.button===0&&!e.target.closest("button"))controlWindow("drag");});
async function change(key,value){
  if(!ready||busy)return;
  busy=true; const next={...state,[key]:value}; render();
  try{await invoke("save_settings",{settings:next});state=next;$("status").textContent="Settings saved";drawCatalog();}
  catch(e){$("status").textContent="Settings not saved: "+String(e);}
  finally{busy=false;render();}
}
document.querySelectorAll("#main-nav button").forEach(b=>b.addEventListener("click",()=>navigate(b.dataset.page)));
function enterUSB(){
 if(activePage==="usb")return;
 mainReturn={page:activePage,node:visiblePage(),scroll:main.scrollTop,focus:document.activeElement};
 mainReturn.node.hidden=true;activePage="usb";$("usb").hidden=false;main.scrollTop=0;
 $("navigation-shell").classList.add("usb-open");$("main-nav").inert=true;$("usb-nav").inert=false;
 $("window-back").hidden=true;$("window-page-title").hidden=true;
 usbTab="packages";selectUSBTab("packages");showCachedUSB(selectedUSB());animateUSBPage(false);
 if(!usbDiscovered&&!usbBusy&&!selectionBusy)refreshUSB();
}
function leaveUSB(target){
 if(activePage!=="usb")return;
 if(usbTab==="contents")usbTreeScroll=main.scrollTop;
 closeUSBLogPage(false);
 $("usb").hidden=true;$("navigation-shell").classList.remove("usb-open");$("main-nav").inert=false;$("usb-nav").inert=true;
 const old=mainReturn;mainReturn=null;activePage=old?.page||"hub";if(old){old.node.hidden=false;main.scrollTop=old.scroll;}else $(activePage).hidden=false;
 updatePageChrome();animateUSBPage(true);
 if(old?.focus?.isConnected)old.focus.focus({preventScroll:true});else if(old?.node?.classList.contains("detail-page"))old.node.focus({preventScroll:true});
 if(target&&target!==activePage)navigate(target);
}
function animateUSBPage(back){if(!window.matchMedia("(prefers-reduced-motion: reduce)").matches)visiblePage().animate?.([{transform:"translateX("+(back?-16:16)+"px)"},{transform:"translateX(0)"}],{duration:500,easing:"cubic-bezier(.22,1,.36,1)"});}
function selectUSBTab(tab){closeUSBLogPage(false);const previous=usbTab;if(previous==="contents")usbTreeScroll=main.scrollTop;usbTab=tab;for(const b of $("usb-nav").querySelectorAll("[data-usb-tab]")){if(b.dataset.usbTab===tab)b.setAttribute("aria-current","page");else b.removeAttribute("aria-current");}for(const t of ["packages","logs","contents"])$("usb-"+t+"-pane").hidden=t!==tab;$("usb-title").textContent={packages:"Packages",logs:"Logs",contents:"Contents"}[tab];renderUSBExtras();main.scrollTop=tab==="contents"?usbTreeScroll:0;}
$("usb-back").onclick=()=>leaveUSB();
for(const b of $("usb-nav").querySelectorAll("[data-usb-tab]"))b.onclick=()=>selectUSBTab(b.dataset.usbTab);
$("open-repos").addEventListener("click",()=>navigate("repos"));
function hubTab(collections){$("packages").setAttribute("aria-pressed",String(!collections));$("collections").setAttribute("aria-pressed",String(collections));$("package-empty").hidden=collections;$("collection-empty").hidden=!collections; drawCatalog();}
$("packages").addEventListener("click",()=>hubTab(false));
$("collections").addEventListener("click",()=>hubTab(true));
for(const [id,key] of [["theme","theme"],["view","display_mode"],["hub-view","display_mode"],["hub-sort","catalog_sort"],["locked-version-policy","locked_version_policy"]]) $(id).addEventListener("change",e=>change(key,e.target.value));
(async()=>{render();try{if(!invoke)throw Error("Desktop runtime required");state=await invoke("load_settings");ready=true;$("status").textContent="Ready";}catch(e){$("status").textContent="Settings unavailable: "+String(e);}render();queueMicrotask(drawCatalog);})();

let sources=[], sourceBusy=false, sourceReady=false;
let refreshingSource=null;
function sourceWarning(s){return ["Repository reachable; imported metadata preserved","Linked manifest refreshed; publisher release verification remains independent","Local manifest overrides applied"].includes(s.warning)?null:s.warning;}
function sourceProgress(done,total){const bar=$("source-progress");bar.hidden=false;if(total){bar.max=total;bar.value=done;}else bar.removeAttribute("value");}
function clearSourceProgress(){$("source-progress").hidden=true;refreshingSource=null;}
const selected=new Set(), selectedReleases=new Map();
let collectionState={schema_version:1,collections:[]},collectionsReady=false,collectionBusy=false;
let selectionBusy=false;
function el(tag,text){const e=document.createElement(tag);if(text!==undefined)e.textContent=text;return e;}
const artworkRequests=new Map(),artworkErrors=new Map();
// Keep in-flight requests separate from the bounded completed image cache.
const artworkInFlight=new Map(),artworkSerial=new Map();
let artworkEpoch=0;
function invalidateArtwork(repositories){
 artworkEpoch++;artworkRequests.clear();artworkInFlight.clear();artworkRevalidations.clear();artworkWarmed.clear();artworkErrors.clear();
 for(const repository of repositories)refreshArtwork.add(repository);
}
function requestArtwork(k,args){
 const previous=artworkSerial.get(k);
 const run=()=>queueArtwork(()=>invoke("load_artwork",args));
 const request=previous?previous.then(run,run):run();
 artworkSerial.set(k,request);
 const finish=()=>{if(artworkSerial.get(k)===request)artworkSerial.delete(k);};
 request.then(finish,finish);return request;
}
let activeArtwork=0;const artworkQueue=[];
function queueArtwork(task){return new Promise((resolve,reject)=>{artworkQueue.push({task,resolve,reject});pumpArtwork();});}
function pumpArtwork(){while(activeArtwork<3&&artworkQueue.length){const {task,resolve,reject}=artworkQueue.shift();activeArtwork++;Promise.resolve().then(task).then(resolve,reject).finally(()=>{activeArtwork--;pumpArtwork();});}}
const refreshArtwork=new Set(),artworkRevalidations=new Map();
const artworkWarmed=new Set();
function warmArtwork(){
 for(const s of sources)for(const p of s.packages)for(const kind of ["icon","tile"]){
  const path=p[kind]?.trim();if(!path)continue;
  const k=[s.key,p.id,kind,path].join("\n");if(artworkWarmed.has(k))continue;artworkWarmed.add(k);
  const epoch=artworkEpoch;
  fetchArtwork(s.key,path,p.id,kind).then(result=>{if(epoch!==artworkEpoch)return;if(result.warning)artworkErrors.set(k,result.warning);else artworkErrors.delete(k);updateArtworkIndicators(s.key);}).catch(e=>{if(epoch!==artworkEpoch)return;artworkWarmed.delete(k);artworkErrors.set(k,String(e));updateArtworkIndicators(s.key);});
 }
}
function fetchArtwork(repository,path,packageId,kind){
 const k=[repository,packageId,kind,path].join("\n");
 if(artworkRequests.has(k))return artworkRequests.get(k);
 if(artworkInFlight.has(k))return artworkInFlight.get(k);
 const refresh=refreshArtwork.has(repository);
 const request=requestArtwork(k,{repository,path,packageId,kind,refresh});
 artworkInFlight.set(k,request);
 request.then(result=>{
  if(artworkInFlight.get(k)!==request)return;
  artworkInFlight.delete(k);rememberArtwork(k,result);
 },()=>{if(artworkInFlight.get(k)===request)artworkInFlight.delete(k);});
 return request;
}
function rememberArtwork(k,result){
 artworkRequests.delete(k);
 while(artworkRequests.size>=48)artworkRequests.delete(artworkRequests.keys().next().value);
 artworkRequests.set(k,Promise.resolve(result));
}
function revalidateArtwork(repository,path,packageId,kind){
 const k=[repository,packageId,kind,path].join("\n");
 if(!artworkRevalidations.has(k)){
  if(artworkRevalidations.size>=256)artworkRevalidations.delete(artworkRevalidations.keys().next().value);
  const request=requestArtwork(k,{repository,path,packageId,kind,refresh:true}).then(result=>{if(artworkRevalidations.get(k)===request){rememberArtwork(k,result);artworkRevalidations.set(k,null);}return result;},err=>{if(artworkRevalidations.get(k)===request)artworkRevalidations.delete(k);throw err;});
  artworkRevalidations.set(k,request);
 }
 return artworkRevalidations.get(k)||fetchArtwork(repository,path,packageId,kind);
}
function artwork(p,kind,repository=null,previewIndex=0){
 const box=el("div");box.className="artwork art-"+kind;
 if(kind==="icon"){box.append(el("span",Array.from((p.name||"").trim())[0]?.toUpperCase()||"?"));}
 else {const heading=el("strong",p.name||"Unnamed package");box.append(heading);if(kind==="preview"){const letter=artwork(p,"icon");box.prepend(letter);box.append(el("span",p.description||"No description provided."));}}
 const path=kind==="preview"?SparkManifest.screenshots(p)[previewIndex]?.path:p[kind];
 if(repository&&path?.trim()){
  const failureKey=repository+"\n"+p.id+"\n"+kind+"\n"+path.trim();
  const epoch=artworkEpoch;
  function report(message){if(epoch!==artworkEpoch)return;if(message)artworkErrors.set(failureKey,message);else artworkErrors.delete(failureKey);box.title=message||"";updateArtworkIndicators(repository);}
  let generation=0;
  function display(result){
   if(!box.isConnected||epoch!==artworkEpoch)return;
   const current=++generation,img=el("img");img.alt=p.name+" "+kind;img.className="publisher-art";
   img.onload=()=>{if(box.isConnected&&epoch===artworkEpoch&&current===generation){box.replaceChildren(img);report(result.warning);}};
   img.onerror=()=>{if(current===generation)report("Artwork could not be displayed");};img.src=result.data;
  }
  fetchArtwork(repository,path.trim(),p.id,kind).then(display).catch(e=>{if(box.isConnected)report("Artwork unavailable: "+String(e));}).finally(()=>{
   // Show the cached image first, then revalidate silently once per session.
   // Explicit refresh already requests fresh bytes and clears both request maps.
   if(epoch!==artworkEpoch||refreshArtwork.has(repository)||!box.isConnected)return;
   revalidateArtwork(repository,path.trim(),p.id,kind).then(display).catch(e=>{if(box.isConnected)report("Artwork refresh unavailable: "+String(e));});
  });
 }
 return box;
}
function artworkWarnings(repository){return [...artworkErrors.entries()].filter(([k])=>k.startsWith(repository+"\n")).map(([k,v])=>k.split("\n").slice(1,3).join(" · ")+": "+v);}
function updateArtworkIndicators(repository){
 for(const row of document.querySelectorAll(".source-card")){
  if(row.dataset.repository!==repository)continue;
  const errors=artworkWarnings(repository),indicator=row.querySelector(".artwork-failure-indicator"),details=row.querySelector(".artwork-failure-details");
  if(indicator){indicator.hidden=!errors.length;indicator.title=errors.join("; ");}if(details)details.replaceChildren(...errors.map(x=>el("p","⚠ "+x)));
 }
}
function collectionAdditionReason(source,p,tag=null){
 if(!source?.enabled||!p)return "Repository or package unavailable.";
 if(["release_error","mapping_error"].includes(source.discovery?.status))return "Refresh or correct repository metadata.";
 const history=packageReleaseHistory(source,p);
 if(!history.length)return "No installable published release available.";
 if(tag&&!history.some(r=>r.tag_name===tag))return "Selected release unavailable.";
 return "";
}
function collectionAdditionIssue(members){
 for(const m of members){const s=sources.find(x=>x.key===m.repository),p=s?.packages.find(x=>x.id===m.packageId);const reason=collectionAdditionReason(s,p,m.tag);if(reason)return (p?.name||m.packageId)+": "+reason;}
 return "";
}
function updateSelectionToolbar(){
 const collections=$("collections").getAttribute("aria-pressed")==="true";
 $("selection-toolbar").hidden=collections||!selected.size;
 $("selection-count").textContent=selected.size+" selected";
 $("selection-clear").disabled=selectionBusy;
 const rows=selectionRows(),issue=collectionAdditionIssue(rows.map(r=>({repository:r.repository,packageId:r.packageId,tag:r.manual?r.tag:null})));
 $("selection-collect").disabled=selectionBusy||sourceBusy||usbBusy||!!usbLockTask||collectionBusy||!collectionsReady||!selected.size||rows.length!==selected.size||!!issue;
 $("selection-collect").title=issue;
 setInstallAvailability($("selection-review"),selectionBusy||sourceBusy||selected.size>256);
 $("selection-review").textContent="Install "+selected.size+" selected";
}
$("selection-clear").onclick=()=>{selected.clear();selectedReleases.clear();drawCatalog();};
$("selection-review").onclick=()=>prepareInstall(selectionRows().map(r=>({repository:r.repository,packageId:r.packageId,tag:r.manual?r.tag:null,explicit:r.manual})));
$("selection-collect").onclick=()=>addToCollection(selectionRows().map(r=>({repository:r.repository,packageId:r.packageId,tag:r.manual?r.tag:null})));
async function saveCollectionChange(edit){
 if(!collectionsReady||collectionBusy)return false;
 const expected=collectionState,next=JSON.parse(JSON.stringify(expected));
 collectionBusy=true;refreshInstallControls();
 try{edit(next.collections);collectionState=await invoke("save_collections",{expected,next});$("status").textContent="Collections saved";return true;}
 catch(e){$("status").textContent=String(e);await installResult("Collection could not be saved",String(e));return false;}
 finally{collectionBusy=false;drawCatalog();refreshInstallControls();}
}
function collectionIdentity(title,current={}){
 return new Promise(resolve=>{
  const d=el("dialog");d.className="spark-confirm collection-identity-dialog";
  const name=el("input"),author=el("input"),nl=el("label","Collection name"),al=el("label","Author (optional)");name.value=current.name||"";author.value=current.author||"";name.maxLength=author.maxLength=100;name.placeholder="Collection name";author.placeholder="Your name";nl.append(name);al.append(author);
  const actions=el("div");actions.className="actions confirm-actions";const cancel=el("button","Cancel"),ok=el("button","Save");ok.className="primary-action";ok.disabled=!name.value.trim();name.oninput=()=>{ok.disabled=!name.value.trim();};cancel.onclick=()=>d.close("cancel");ok.onclick=()=>{if(name.value.trim())d.close("save");};
  name.onkeydown=author.onkeydown=e=>{if(e.key==="Enter"){e.preventDefault();ok.click();}};
  actions.append(cancel,ok);d.append(el("h2",title),nl,al,actions);document.body.append(d);
  d.addEventListener("close",()=>{const value=d.returnValue==="save"?{name:name.value.trim(),author:author.value.trim()}:null;d.remove();resolve(value);},{once:true});d.showModal();name.focus();
 });
}
function requireUniqueCollection(groups,name,except=null){if(groups.some(c=>c.name!==except&&c.name.toLowerCase()===name.toLowerCase()))throw Error("A collection with that name already exists.");}
function appendCollectionMembers(group,members){for(const m of members){if(!group.members.some(x=>x.repository===m.repository&&x.packageId===m.packageId))group.members.push({...m,tag:m.tag||null});}}
async function addToCollection(members){
 if(!members.length||!collectionsReady||collectionBusy||sourceBusy||selectionBusy||usbBusy||usbLockTask)return;
 const issue=collectionAdditionIssue(members);if(issue){$("status").textContent=issue;return;}
 const choice=await chooseModal("Add to collection","Choose a collection or create a new one.",[{label:"New collection",value:{create:true}},...collectionState.collections.map(c=>({label:c.name,value:{name:c.name}}))],"Add");
 if(!choice)return;
 const identity=choice.create?await collectionIdentity("New collection"):null;if(choice.create&&!identity)return;
 if(sourceBusy||selectionBusy||usbBusy||usbLockTask)return;
 await saveCollectionChange(groups=>{const issue=collectionAdditionIssue(members);if(issue)throw Error(issue);let group;if(identity){requireUniqueCollection(groups,identity.name);group={...identity,members:[]};groups.push(group);}else{group=groups.find(c=>c.name===choice.name);if(!group)throw Error("Collection no longer exists.");}appendCollectionMembers(group,members);});
}
function collectionMembers(group){return group.members.map(m=>{const s=sources.find(x=>x.key===m.repository&&x.enabled),p=s?.packages.find(x=>x.id===m.packageId);return {m,s,p};});}
function collectionInstallReview(group){
 const requests=[],issues=[];
 if(!group.members.length)issues.push("Collection is empty.");
 for(const {m,s,p} of collectionMembers(group)){
  const name=p?.name||m.packageId;
  if(!p){issues.push(name+": repository or package unavailable.");continue;}
  if(["release_error","mapping_error"].includes(s.discovery?.status)){issues.push(name+": refresh or correct repository metadata.");continue;}
  const history=packageReleaseHistory(s,p),tag=m.tag||preferredRelease(s,p)?.tag_name;
  if(!tag||!history.some(r=>r.tag_name===tag)){issues.push(name+": "+(m.tag?"pinned release "+m.tag+" unavailable.":"no published release available."));continue;}
  requests.push({repository:m.repository,packageId:m.packageId,tag:m.tag||null,explicit:!!m.tag});
 }
 return {requests,issues};
}
function collectionInstall(group,label="Install"){
 const button=el("button",label);button.className="primary-action";button.dataset.usbInstall="true";
 const review=collectionInstallReview(group),blocked=review.issues.length>0;
 button.dataset.installBlocked=String(blocked);button.dataset.collectionInstall="true";button.onclick=e=>{e.stopPropagation();const current=collectionState.collections.find(c=>c.name===group.name);if(!current||collectionBusy)return;const live=collectionInstallReview(current);if(live.issues.length){void installResult("Collection needs attention",live.issues.join("\n"));return;}prepareInstall(live.requests);};
 if(blocked)button.dataset.blockReason=review.issues.join("\n");
 const wrap=installTooltip(button);setInstallAvailability(button,blocked||collectionBusy||selectionBusy||sourceBusy);return wrap;
}
function drawCollections(){
 const root=$("collection-empty");root.replaceChildren();root.classList.add("collection-library");
 const head=el("div");head.className="actions";root.append(head);
 if(!collectionsReady){root.append(el("p","Collections unavailable or loading."));return;}
 const groups=collectionState.collections;
 const create=el("button","New collection");create.disabled=collectionBusy;create.dataset.collectionEdit="true";create.dataset.collectionCreate="true";create.onclick=async()=>{const identity=await collectionIdentity("New collection");if(identity&&await saveCollectionChange(gs=>{requireUniqueCollection(gs,identity.name);gs.push({...identity,members:[]});})){if(activePage==="hub"&&visiblePage()===basePage()&&$("collections").getAttribute("aria-pressed")==="true")openCollectionDetails(identity.name);}};head.append(create);
 if(!groups.length){root.append(el("h2","No collections"),el("p","Create a collection or select packages to add."));return;}
 for(const c of groups){
  const row=el("article"),identity=el("button"),right=el("div");row.className="collection-list-row";identity.className="collection-identity";identity.type="button";identity.dataset.collectionName=c.name;identity.append(el("strong",c.name),el("span",c.author||"Local collection"));
  const open=()=>{identity.focus({preventScroll:true});openCollectionDetails(c.name);};identity.onclick=open;row.onclick=e=>{if(!e.target.closest("button,.install-tooltip"))open();};right.className="collection-list-actions";right.append(el("span",c.members.length+" package"+(c.members.length===1?"":"s")),collectionInstall(c));row.append(identity,right);root.append(row);
 }
}
function openCollectionDetails(name){
 if(!collectionState.collections.some(c=>c.name===name))return;
 const d=makeDialog(name);d.classList.add("collection-page");
 let lastGroup=null,lastSources=null,lastReady=null;
 function draw(){
  const group=collectionState.collections.find(c=>c.name===name);
  if(lastGroup===group&&lastSources===sources&&lastReady===collectionsReady)return;
  lastGroup=group;lastSources=sources;lastReady=collectionsReady;
  const focused=d.contains(document.activeElement)?document.activeElement.dataset.collectionFocus:null;
  const scroll=d.isConnected&&visiblePage()===d?main.scrollTop:null;
  d.replaceChildren();
  if(!group){d.append(el("h1","Collection unavailable"),el("p","This collection no longer exists."));return;}
  d.dataset.pageTitle=group.name;
  const top=el("div");top.className="collection-page-header";
  const heading=el("div");heading.className="collection-heading";heading.append(el("h1",group.name),el("p",(group.author||"Local collection")+" · "+group.members.length+" package"+(group.members.length===1?"":"s")));
  const head=el("div");head.className="actions collection-page-actions";
  const edit=packageActionIcon("edit","Edit collection"),remove=packageActionIcon("trash","Delete collection "+group.name);
  edit.disabled=remove.disabled=collectionBusy;edit.dataset.collectionEdit=remove.dataset.collectionEdit="true";edit.dataset.collectionFocus="edit";remove.dataset.collectionFocus="delete";
  edit.onclick=async()=>{const identity=await collectionIdentity("Edit collection",group);if(identity&&await saveCollectionChange(gs=>{requireUniqueCollection(gs,identity.name,group.name);const current=gs.find(c=>c.name===group.name);if(!current)throw Error("Collection no longer exists.");Object.assign(current,identity);})){name=identity.name;d.collectionName=name;if(d.isConnected){draw();if(activePage!=="usb")updatePageChrome();}}};
  remove.onclick=async()=>{if(collectionBusy)return;if(await saveCollectionChange(gs=>{const index=gs.findIndex(c=>c.name===group.name);if(index<0)throw Error("Collection no longer exists.");gs.splice(index,1);})){if(d.isConnected&&activePage!=="usb")d.close();}};
  head.append(collectionInstall(group,"Install collection"),edit,remove);top.append(heading,head);d.append(top);
  const root=el("div");root.className="collection-members";d.append(root);
  if(!group.members.length)root.append(el("p","No packages in this collection. Select packages in the Hub to add them."));
 for(const {m,s,p} of collectionMembers(group)){
  const row=el("article");row.className="usb-package-card collection-member";row.append(p?artwork(p,"tile",s.key):artwork({name:m.packageId},"tile"));const info=el("div");info.className="collection-member-info";info.append(el("strong",p?.name||m.packageId),el("p",p?(p.forkBy||p.author||m.repository):"Repository or package unavailable"));
  const controls=el("div"),version=el("select"),del=packageActionIcon("trash","Remove "+(p?.name||m.packageId)+" from collection");controls.className="collection-member-controls";version.setAttribute("aria-label","Version for "+(p?.name||m.packageId));
  const preferred=p?preferredRelease(s,p):null,mode="Latest Release";
  const automatic=el("option",p?mode+(preferred?" · "+preferred.tag_name:""):"Latest Release");automatic.value="";version.append(automatic);
  const history=p?packageReleaseHistory(s,p):[];for(const release of history){const opt=el("option",release.tag_name+(release.prerelease?" · Prerelease":""));opt.value=release.tag_name;version.append(opt);}
  if(m.tag&&!history.some(r=>r.tag_name===m.tag)){const missing=el("option",m.tag+" · Unavailable");missing.value=m.tag;version.append(missing);}
  version.value=m.tag||"";version.disabled=!p||collectionBusy;version.dataset.collectionEdit="true";version.dataset.collectionFocus=JSON.stringify([m.repository,m.packageId,"version"]);version.dataset.collectionBlocked=String(!p);version.onchange=()=>saveCollectionChange(gs=>{const member=gs.find(c=>c.name===group.name)?.members.find(x=>x.repository===m.repository&&x.packageId===m.packageId);if(!member)throw Error("Collection member no longer exists.");member.tag=version.value||null;});
  del.disabled=collectionBusy;del.dataset.collectionEdit="true";del.dataset.collectionFocus=JSON.stringify([m.repository,m.packageId,"remove"]);del.title="Remove from collection only";del.onclick=()=>saveCollectionChange(gs=>{const c=gs.find(x=>x.name===group.name);if(!c)throw Error("Collection no longer exists.");c.members=c.members.filter(x=>x.repository!==m.repository||x.packageId!==m.packageId);});
  controls.append(version,del);row.append(info,controls);root.append(row);
 }
 if(scroll!==null){main.scrollTop=scroll;if(focused){const target=Array.from(d.querySelectorAll("[data-collection-focus]")).find(b=>b.dataset.collectionFocus===focused);if(target&&!target.disabled)target.focus({preventScroll:true});else d.focus({preventScroll:true});}}
 }
 d.collectionName=name;d.refreshCollectionDetails=draw;draw();d.showModal();
}
async function loadCollections(){try{collectionState=await invoke("load_collections");collectionsReady=true;}catch(e){$("status").textContent="Collections unavailable: "+String(e);}drawCatalog();}

function drawCatalog(){
 const root=$("catalog");root.replaceChildren();
 const collection=$("collections").getAttribute("aria-pressed")==="true";
 const mode=state.display_mode;
 root.hidden=collection;root.dataset.mode=mode;
 const packages=SparkCatalogSort.sort(sources.filter(s=>s.enabled).flatMap(s=>s.packages.map(p=>({s,p}))),state.catalog_sort,packageReleaseHistory);
 $("hub-sort").disabled=$("hub-view").disabled=busy||!ready||collection;
 $("hub-sort").parentElement.hidden=$("hub-view").parentElement.hidden=collection;
 const eligible=new Set(packages.map(({s,p})=>s.key+"/"+p.id));
 for(const k of selected)if(!eligible.has(k)){selected.delete(k);selectedReleases.delete(k);}
 updateSelectionToolbar();
 $("source-summary").textContent=sourceReady?sources.filter(s=>s.enabled).length+" enabled / "+sources.length+" sources · "+packages.length+" packages"+(selected.size?" · "+selected.size+" selected":""):"Sources unavailable or loading";
 $("package-empty").hidden=collection||packages.length>0;
 $("package-empty").querySelector("h2").textContent=sources.length?"No packages from enabled sources":"No repositories added";
 $("package-empty").querySelector("p").textContent=sources.length?"Enable or refresh a repository to discover its packages.":"Add a source to discover packages. SPARK starts with no configured sources.";
 warmArtwork();
 for(const entry of pageStack)entry.node.refreshCollectionDetails?.();
 if(collection){drawCollections();return;}
 for(const {s,p} of packages){
  const k=s.key+"/"+p.id,card=el("article"),title=el("button",p.name),check=el("input");
  card.className="package-card";card.dataset.packageKey=k;check.type="checkbox";check.checked=selected.has(k);check.setAttribute("aria-label","Select "+p.name);
  card.classList.toggle("is-selected",check.checked);
  check.onclick=e=>e.stopPropagation();
  check.onchange=()=>{if(check.checked)selected.add(k);else {selected.delete(k);selectedReleases.delete(k);}card.classList.toggle("is-selected",check.checked);updateSelectionToolbar();$("source-summary").textContent=sources.filter(s=>s.enabled).length+" enabled / "+sources.length+" sources · "+packages.length+" packages"+(selected.size?" · "+selected.size+" selected":"");};
  card.onclick=()=>openPackageDetails(s,p);
  title.type="button";title.className="package-title";title.setAttribute("aria-label","Open "+p.name+" details");
  const visuals=el("div");visuals.className="package-art";visuals.append(artwork(p,mode==="list"?"tile":"icon",s.key));
  const info=el("div");info.className="package-info";info.append(title);
  if(mode==="list"){const description=el("p",p.description||"No description supplied.");description.className="package-description";info.append(description);}
  if(mode!=="icons"){
   const status=el("p",preferredStatus(s,p));status.className="package-version";info.append(status);
  }
  card.append(visuals,info,check);root.append(card);
 }
}
const expandedSources=new Set();
function diagnosticIcon(type,label){
 const node=el("span",type==="error"?"🛑":type==="warning"?"⚠":"ⓘ");
 node.className="diagnostic-icon diagnostic-"+type;node.title=label;node.setAttribute("role","img");node.setAttribute("aria-label",label);return node;
}
function drawSources(){
 const root=$("source-list");root.replaceChildren();
 const keys=new Set(sources.map(s=>s.key));for(const k of expandedSources)if(!keys.has(k))expandedSources.delete(k);
 if(!sources.length)root.append(el("p","No sources configured."));
 for(const s of sources){
  const row=el("article");row.className="source-card";row.classList.toggle("source-disabled",!s.enabled);row.dataset.repository=s.key;
  const header=el("div");header.className="source-header";
  const toggle=el("button");toggle.className="source-toggle";toggle.type="button";
  const arrow=el("span","▸");arrow.className="source-arrow";arrow.setAttribute("aria-hidden","true");
  const identity=el("span");identity.className="source-identity";
  identity.append(el("strong",s.name),el("small",s.key+" · "+s.packages.length+" packages · "+(s.manifest_origin?"Linked manifest":s.imported_snapshot?"Local/imported manifest":s.publisher_manifest?"Publisher manifest":"Generated metadata")+(s.enabled?"":" · Disabled")));
  const icons=el("span");icons.className="source-indicators";
  const warnings=s.discovery?.warnings||[];
  const warning=sourceWarning(s);
  if(warnings.length||warning)icons.append(diagnosticIcon("warning","Warnings: "+[...warnings,...(warning?[warning]:[])].join("; ")));
  if(s.discovery&&["format_unknown","mapping_error","no_assets","release_error"].includes(s.discovery.status))icons.append(diagnosticIcon("error",s.discovery.message));
  if(refreshingSource===s.key){const progress=el("progress");progress.className="repository-progress";progress.setAttribute("aria-label","Refreshing "+s.name);icons.append(progress);}
  const artIndicator=diagnosticIcon("warning","Artwork retrieval warnings");artIndicator.classList.add("artwork-failure-indicator");artIndicator.hidden=true;icons.append(artIndicator);toggle.append(arrow,identity,icons);
  const edit=packageActionIcon("edit","Edit repository "+s.key),remove=packageActionIcon("trash","Remove repository "+s.key);edit.disabled=remove.disabled=sourceBusy||selectionBusy;edit.onclick=()=>{if(!sourceBusy&&!selectionBusy)return openBuilder(s.key);};remove.onclick=()=>{if(!sourceBusy)return sourceAction("change_source",{key:s.key,action:"remove"});};
  header.append(toggle,edit,remove);row.append(header);
  const body=el("div");body.className="source-diagnostics";
  const bodyId="source-diagnostics-"+Array.from(s.key).map(c=>c.codePointAt(0).toString(16)).join("-");body.id=bodyId;toggle.setAttribute("aria-controls",bodyId);
  function setExpanded(open){body.hidden=!open;toggle.setAttribute("aria-expanded",String(open));arrow.textContent=open?"▾":"▸";if(open)expandedSources.add(s.key);else expandedSources.delete(s.key);}
  toggle.onclick=()=>setExpanded(body.hidden);
  if(warning){const line=el("p");line.append(diagnosticIcon("warning","Source warning"),document.createTextNode(" "+warning));body.append(line);}
  if(s.discovery){
   for(const warning of warnings){const line=el("p");line.append(diagnosticIcon("warning","Artwork warning"),document.createTextNode(" "+warning));body.append(line);}
   if(s.discovery.status!=="mapping_pending"){const line=el("p");line.textContent=s.discovery.message;body.append(line);}else body.append(el("p","Published packages available."));
  }else body.append(el("p","Release discovery pending — refresh this source."));
  const buttons=el("div");buttons.className="actions";
  for(const [label,command,params] of [["Refresh","refresh_source",{key:s.key}],[s.enabled?"Disable":"Enable","change_source",{key:s.key,action:s.enabled?"disable":"enable"}]]){
   const b=el("button",label);b.disabled=sourceBusy;b.onclick=()=>sourceAction(command,params);buttons.append(b);
  }
  if(s.manifest_origin){const linked=el("button","Refresh manifest");linked.disabled=sourceBusy;linked.onclick=()=>sourceAction("refresh_linked_manifest",{key:s.key});buttons.append(linked);body.append(el("p","Manifest origin: "+s.manifest_origin));}
  const exportBtn=el("button","Export manifest");exportBtn.disabled=sourceBusy;exportBtn.onclick=()=>openBuilder(s.key);buttons.append(exportBtn);const inspectBtn=el("button","Inspect local ZIP");inspectBtn.disabled=sourceBusy;inspectBtn.onclick=inspectArchive;buttons.append(inspectBtn);
  const artDetails=el("div");artDetails.className="artwork-failure-details";const folder=el("button","Open repository folder");folder.disabled=sourceBusy;folder.onclick=async()=>{try{await invoke("sync_repository_manifest",{repository:s.key});await invoke("open_repository_folder",{repository:s.key});}catch(e){$("source-status").textContent=String(e);}};buttons.append(folder);body.append(artDetails,buttons);row.append(body);setExpanded(expandedSources.has(s.key));root.append(row);updateArtworkIndicators(s.key);
 }
 queueMicrotask(()=>{const v=selectedUSB(),cached=v&&usbCache.get(usbKey(v));if(cached?.inventory)renderUSBInventory(cached.inventory);if(activePage==="usb"&&usbTab==="logs")renderUSBExtras();for(const entry of pageStack)entry.node.refreshPackageDetails?.();refreshInstallControls();});
 $("add-source").disabled=sourceBusy||!sourceReady;$("paste-source").disabled=sourceBusy||!sourceReady;$("refresh-all").disabled=sourceBusy||!sourceReady||!sources.some(s=>s.enabled);$("link-community").disabled=sourceBusy||!sourceReady||!sources.some(s=>s.imported_snapshot&&!s.manifest_origin);drawCatalog();
}
$("link-community").onclick=async()=>{
 if(sourceBusy||selectionBusy||!sourceReady)return;sourceBusy=true;drawSources();
 try{
  const rows=await invoke("preview_community_migration");
  if(!rows.length){await installResult("No matching imports","No unlinked repositories match the community catalog.");return;}
  const d=el("dialog");d.className="spark-confirm community-link-dialog";
  const title=el("h2","Link community manifests"),intro=el("p","Link imported repositories to the community catalog. Existing enable states and package references are preserved.");
  title.id="community-link-title";d.setAttribute("aria-labelledby",title.id);
  const list=el("div");list.className="community-link-list";list.tabIndex=0;list.setAttribute("role","group");list.setAttribute("aria-label","Repositories to link");
  const selected=new Set(),actions=el("div"),count=el("span");actions.className="community-link-footer";count.className="community-link-count";count.setAttribute("role","status");
  const buttons=el("div");buttons.className="actions";const cancel=el("button","Cancel"),apply=el("button","Link selected");apply.className="primary-action";
  function update(){apply.disabled=!selected.size;count.textContent=selected.size+" of "+rows.length+" selected";apply.textContent="Link "+selected.size+" selected";}
  for(const row of rows){
   const label=el("label"),check=el("input"),info=el("div"),heading=el("div"),state=el("span");
   label.className="community-link-row";info.className="community-link-info";heading.className="community-link-heading";state.className="community-link-state";
   check.type="checkbox";check.checked=row.identical&&!row.local_override;if(check.checked)selected.add(row.key);
   check.onchange=()=>{if(check.checked)selected.add(row.key);else selected.delete(row.key);update();};
   state.textContent=row.local_override?"Local edits":row.identical?"Identical":"Changes available";state.dataset.review=String(!row.identical||row.local_override);
   heading.append(el("strong",row.name),state);const repo=el("small",row.key);
   const explanation=el("p",row.local_override?"Local edits detected. Review before replacing.":row.identical?"Link only — metadata unchanged.":"Community metadata differs. Select only to accept replacement.");
   info.append(heading,repo,explanation);
   if(row.changes?.length){const changes=el("ul");changes.className="community-link-changes";for(const change of row.changes)changes.append(el("li",change));info.append(changes);}
   label.append(check,info);list.append(label);
  }
  update();cancel.onclick=()=>d.close("cancel");apply.onclick=()=>{if(selected.size)d.close("apply");};buttons.append(cancel,apply);actions.append(count,buttons);
  d.append(title,intro,list,actions);document.body.append(d);d.showModal();
  const accepted=await new Promise(resolve=>d.addEventListener("close",()=>{resolve(d.returnValue==="apply");d.remove();},{once:true}));if(!accepted)return;
  const choices=rows.filter(r=>selected.has(r.key)).map(({key,expected,proposed})=>({key,expected,proposed}));
  sources=await invoke("apply_community_migration",{choices,confirmed:true});invalidateArtwork(choices.map(c=>c.key));await syncLibrary();$("source-status").textContent=choices.length+" repositories linked";$("status").textContent=choices.length+" repositories linked";
 }catch(e){await installResult("Manifest migration needs review",String(e));}
 finally{sourceBusy=false;drawSources();}
};
async function sourceAction(command,params){
 if(sourceBusy||selectionBusy||!sourceReady)return;sourceBusy=true;const refreshing=["refresh_source","refresh_linked_manifest"].includes(command);if(refreshing){refreshingSource=params.key;sourceProgress(0,0);}drawSources();$("source-status").textContent=refreshing?"Refreshing repository…":"Working…";
 try{sources=await invoke(command,params);if(command==="refresh_source"||command==="refresh_linked_manifest"){invalidateArtwork([params.key]);}if(command==="add_source"||command==="refresh_source"||command==="refresh_linked_manifest")await syncLibrary();$("source-status").textContent="Sources updated";if(command==="add_source")$("source-url").value="";}
 catch(e){$("source-status").textContent=String(e);}
 finally{clearSourceProgress();sourceBusy=false;drawSources();}
}
async function pasteURL(field,button,message){
 button.disabled=true;
 try{
  const text=await invoke("paste_url_text");
  if(!field.isConnected)return;
  field.value=text;field.focus();message.textContent="URL pasted. Review before continuing.";
 }catch(e){if(field.isConnected)message.textContent=String(e);}
 finally{button.disabled=false;}
}
$("paste-source").onclick=()=>pasteURL($("source-url"),$("paste-source"),$("source-status"));
$("source-form").addEventListener("submit",async e=>{
 e.preventDefault();
 if(sourceBusy||selectionBusy||!sourceReady)return;
 const field=$("source-url"),status=$("source-status");
 let target;
 try{target=SparkSourceInput.classify(field.value);}catch(e){status.textContent=e.message;return;}
 if(target.kind==="repository"){await sourceAction("add_source",{url:target.url});return;}
 sourceBusy=true;drawSources();status.textContent="Checking manifest…";
 try{
  const data=await invoke("fetch_manifest_url",{url:target.url});
  const incoming=await invoke("preview_manifest",{data});
  const added=incoming.filter(s=>!sources.some(x=>x.key===s.key));
  if(!added.length){status.textContent="All repositories in this manifest are already configured.";return;}
  const accepted=await reviewImport(incoming);
  if(!accepted){status.textContent="Add canceled";return;}
  sources=await invoke("import_manifest",{data,origin:target.url});await syncLibrary();
  // Preserve existing import trust policy: import never implicitly enables a source.
  // Metadata discovery is deliberately separate from enabling or downloading packages.
  field.value="";status.textContent=added.length+" "+(added.length===1?"repository":"repositories")+" added disabled. Enable and refresh to use.";
 }catch(e){status.textContent=String(e);}
 finally{sourceBusy=false;drawSources();}
});
$("refresh-all").onclick=async()=>{
 if(sourceBusy||selectionBusy||!sourceReady)return;
 const jobs=sources.filter(s=>s.enabled);if(!jobs.length)return;
 sourceBusy=true;const failures=[];let done=0;
 sourceProgress(done,jobs.length);
 try{
  for(const job of jobs){
   refreshingSource=job.key;drawSources();
   $("source-status").textContent="Refreshing "+job.name+" · "+done+" / "+jobs.length;
   try{sources=await invoke("refresh_source",{key:job.key,metadataOnly:true});const current=sources.find(s=>s.key===job.key);if(current?.discovery?.status==="release_error"||sourceWarning(current||{}))failures.push(job.name);}
   catch(e){failures.push(job.name+": "+String(e));}
   sourceProgress(++done,jobs.length);
  }
  invalidateArtwork(jobs.map(job=>job.key));
  await syncLibrary();
  $("source-status").textContent=failures.length?"Refresh finished · "+failures.length+" need attention: "+failures.join("; "):"Refreshed "+done+" repositories";
 }catch(e){$("source-status").textContent=String(e);}
 finally{clearSourceProgress();sourceBusy=false;drawSources();}
};
(async()=>{drawSources();try{sources=await invoke("list_sources");sourceReady=true;await syncLibrary();}catch(e){$("source-status").textContent="Sources unavailable: "+String(e);}drawSources();})();

function confirmAction(title,message,action){
 return new Promise(resolve=>{
  const d=el("dialog");d.className="spark-confirm";d.append(el("h2",title),el("p",message));
  const buttons=el("div");buttons.className="actions confirm-actions";
  const cancel=el("button","Cancel"),ok=el("button",action);cancel.type=ok.type="button";ok.className="confirm-danger";
  buttons.append(cancel,ok);d.append(buttons);document.body.append(d);
  cancel.onclick=()=>d.close("cancel");ok.onclick=()=>d.close("accept");
  d.addEventListener("close",()=>{const accepted=d.returnValue==="accept";d.remove();resolve(accepted);},{once:true});
  d.showModal();cancel.focus();
 });
}
function makeDialog(title){
 const d=el("section");d.className="manifest-dialog detail-page";
 d.dataset.pageTitle=title;
 const heading=el("h1",title);heading.className="detail-page-heading";d.append(heading);
 d.showModal=()=>pushPage(d);d.close=()=>popPage(d);
 return d;
}
function labelField(title,value,onChange){
 const label=el("label",title),field=el("input");field.value=value||"";field.autocomplete="off";field.addEventListener("input",()=>onChange(field.value));label.append(field);return label;
}
async function openBuilder(key){
 try{
 const data=await invoke("export_manifest_data",{key:key??null});
 let model=JSON.parse(data);const d=makeDialog(key?"Manifest builder":"Export all manifests"),msg=el("p"),editor=el("textarea");
 editor.rows=12;editor.value=JSON.stringify(model,null,2);editor.setAttribute("aria-label","Manifest JSON");
 const fields=el("div");fields.className="builder-fields";
 function sync(){editor.value=JSON.stringify(model,null,2);}
 if(key){
  d.append(el("p","Host artwork in your repository (assets/icon.png, assets/tile.png, assets/preview_0.png). Missing images use themed fallbacks."));
  for(const p of model.packages){
   const panel=el("div");panel.className="builder-package";const previews=el("div");previews.className="builder-art";
   let artTimer;function draw(){previews.replaceChildren(...["icon","tile","preview"].map(k=>artwork(p,k,key)));sync();}function delayedDraw(){sync();clearTimeout(artTimer);artTimer=setTimeout(()=>{if(panel.isConnected)draw();},500);}
   const header=el("div");header.className="builder-package-header";
   const remove=packageActionIcon("trash","Remove package from manifest");
   remove.onclick=async()=>{
    if(model.packages.length===1){msg.textContent="A manifest needs at least one package. To remove the last package, remove the repository instead.";return;}
    if(!await confirmAction("Remove package","Remove "+p.name+" from this local manifest? This does not uninstall it or modify the publisher repository.","Remove"))return;
    try{
     model=SparkManifest.removePackage(model,p.id);clearTimeout(artTimer);panel.remove();sync();
     msg.textContent="Package removed from draft. Distribution references updated. Save or Apply locally to keep the change.";
    }catch(e){msg.textContent=String(e);}
   };
   header.append(el("h3",p.id),remove);
   panel.append(header,labelField("Package name",p.name,v=>{p.name=v;draw();}),labelField("Short description",p.description,v=>{p.description=v||null;draw();}),labelField("Long description (optional Markdown)",p.longDescription,v=>{p.longDescription=v||null;sync();}),labelField("Preferred artwork (tile or preview)",p.preferredArtwork,v=>{p.preferredArtwork=v||null;sync();}),labelField("Author",p.author,v=>{p.author=v||null;sync();}),labelField("Fork by",p.forkBy,v=>{p.forkBy=v||null;sync();}),labelField("Upstream repository",p.upstreamRepository,v=>{p.upstreamRepository=v||null;sync();}),labelField("Internal package ID",p.internalId,v=>{p.internalId=v||null;sync();}),labelField("Icon URL or path",p.icon,v=>{p.icon=v||null;delayedDraw();}),labelField("Tile URL or path",p.tile,v=>{p.tile=v||null;delayedDraw();}),...Array.from({length:10},(_,i)=>labelField("Screenshot "+i+" (optional URL or path)",p["preview_"+i],v=>{const k="preview_"+i;if(v.trim())p[k]=v.trim();else delete p[k];delayedDraw();})),previews);
   fields.append(panel);draw();
  }
 }
 const advanced=el("details");advanced.append(el("summary","Manifest JSON (editable)"),editor);d.append(fields,advanced,msg);
 const actions=el("div");actions.className="actions";const close=el("button","Close"),save=el("button","Save JSON…");close.onclick=()=>d.close();
 save.onclick=async()=>{save.disabled=true;try{const saved=await invoke("save_manifest_file",{data:editor.value});msg.textContent=saved?"Manifest saved":"Export canceled";}catch(e){msg.textContent=String(e);}finally{save.disabled=false;}};
 editor.addEventListener("input",()=>{if(key){fields.hidden=true;msg.textContent="Editing raw JSON; form hidden to preserve your edits.";}});
 actions.append(close,save);if(key){const apply=el("button","Apply locally");apply.onclick=async()=>{apply.disabled=true;try{sources=await invoke("apply_manifest_metadata",{key,data:editor.value});await syncLibrary();drawSources();msg.textContent="Local metadata applied; Package Hub updated.";}catch(e){msg.textContent=String(e);}finally{apply.disabled=false;}};actions.append(apply);}d.append(actions);d.showModal();
 }catch(e){$("source-status").textContent=String(e);}
}
function reviewImport(incoming){
 return new Promise(resolve=>{
  const d=el("dialog");d.className="spark-confirm source-import-review";
  d.append(el("h2","Add manifest sources"),el("p","Review the original package publishers. New sources are added disabled; existing sources are unchanged."));
  const list=el("div");list.className="manifest-import-list";
  for(const s of incoming){const row=el("p",s.key+" · "+s.packages.length+" "+(s.packages.length===1?"package":"packages")+(sources.some(x=>x.key===s.key)?" · Already added":""));list.append(row);}
  const actions=el("div");actions.className="actions confirm-actions";
  const cancel=el("button","Cancel"),add=el("button","Add sources");add.className="primary-action";
  cancel.onclick=()=>d.close("cancel");add.onclick=()=>d.close("accept");actions.append(cancel,add);
  d.append(list,actions);document.body.append(d);
  d.addEventListener("close",()=>{const accepted=d.returnValue==="accept";d.remove();resolve(accepted);},{once:true});d.showModal();
 });
}

function orderedReleases(s){return [...(s.discovery?.releases||[])].filter(r=>!r.draft).sort((a,b)=>(b.published_at||"").localeCompare(a.published_at||"")||a.tag_name.localeCompare(b.tag_name));}
function inspectedCandidates(s,p,tag){
 const cache=s.inspections?.[tag],result=cache?.result;if(!result||result.warnings?.length)return [];
 const release=(s.discovery?.releases||[]).find(r=>r.tag_name===tag);
 if(!release||JSON.stringify(cache.assets)!==JSON.stringify(release.assets))return [];
 const expectedScope=s.publisher_manifest||s.imported_snapshot?(s.discovery?.mappings||[]).filter(m=>m.tag===tag).sort((a,b)=>a.asset.localeCompare(b.asset)||a.package.localeCompare(b.package)||(a.member||"").localeCompare(b.member||"")):null;
 const actualScope=cache.scope?[...cache.scope].sort((a,b)=>a.asset.localeCompare(b.asset)||a.package.localeCompare(b.package)||(a.member||"").localeCompare(b.member||"")):null;
 if(JSON.stringify(expectedScope)!==JSON.stringify(actualScope))return [];
 const mappings=(s.discovery?.mappings||[]).filter(m=>m.package===p.id&&m.tag===tag);
 const id=p.internalId||p.id;
 return (result.assets||[]).flatMap(a=>(a.candidates||[]).filter(c=>c.id===id&&(s.publisher_manifest||s.imported_snapshot?mappings.some(m=>m.asset===a.asset&&(m.member?m.member===c.path:c.path==="(archive root)")):true)).map(c=>({asset:a.asset,candidate:c,assetHash:a.asset_sha256,memberCount:(a.candidates||[]).length}))).filter(x=>(result.preferred||[]).some(y=>y.id===x.candidate.id&&y.version===x.candidate.version&&y.sha256===x.candidate.sha256));
}
function mappedReleases(s,p){return orderedReleases(s).filter(r=>s.inspections?.[r.tag_name]?inspectedCandidates(s,p,r.tag_name).length>0:(s.discovery?.mappings||[]).some(m=>m.package===p.id&&m.tag===r.tag_name));}
// History includes declared mappings even if a previous inspection failed.
function packageReleaseHistory(s,p){
 return orderedReleases(s).filter(r=>{
  const mapped=(s.discovery?.mappings||[]).some(m=>m.package===p.id&&m.tag===r.tag_name);
  return mapped||(!(s.publisher_manifest||s.imported_snapshot)&&inspectedCandidates(s,p,r.tag_name).length>0);
 });
}
function preferredStatus(s,p){
 if(s.discovery?.status==="release_error")return "Cached releases · Refresh required";
 if(s.discovery?.status==="mapping_error")return "Review distribution mappings";
 const chosen=preferredRelease(s,p);
 if(!chosen)return "Not yet released";
 const inspected=SparkSelection.uniqueCandidate(inspectedCandidates(s,p,chosen.tag_name));
 return chosen.tag_name+(chosen.prerelease?" · Prerelease":"")+(inspected?"":s.inspections?.[chosen.tag_name]?" · Inspection needs review":" · Not inspected");
}
function inspectedVersion(s,p,tag=chosenRelease(s,p).tag){return tag?SparkSelection.uniqueCandidate(inspectedCandidates(s,p,tag))?.candidate.version||null:null;}
function preferredRelease(s,p){return SparkSelection.preferredTarget(packageReleaseHistory(s,p));}
function chosenRelease(s,p){
 return SparkSelection.choose({history:packageReleaseHistory(s,p),preferred:preferredRelease(s,p),manual:selectedReleases.get(SparkSelection.key(s.key,p.id))});
}
function selectionRows(){
 return sources.filter(s=>s.enabled).flatMap(s=>s.packages.filter(p=>selected.has(SparkSelection.key(s.key,p.id))).map(p=>{
  const chosen=chosenRelease(s,p),candidate=chosen.tag?SparkSelection.uniqueCandidate(inspectedCandidates(s,p,chosen.tag)):null;
  const error=["release_error","mapping_error"].includes(s.discovery?.status)?"Refresh or correct repository metadata":chosen.reason||(!candidate?"Inspect an unambiguous release":null);
  return {s,p,repository:s.key,packageId:p.id,name:p.name,tag:chosen.tag,manual:chosen.manual,candidate,error};
 }));
}
function openSelectionReview(){
 if(selectionBusy||sourceBusy)return;
 const d=makeDialog("Review selected packages"),status=el("p"),body=el("div"),actions=el("div");
 const inspect=el("button","Inspect selected releases"),plan=el("button","Preview USB transfer"),clear=el("button","Clear selection");
 actions.className="actions selection-review-actions";actions.append(inspect,plan,clear);
 const notice=el("p","Select a release for each package. Manually chosen older builds will be protected as historical builds. No files are written to USB.");
 d.append(notice,body,status,actions);d.showModal();
 function redraw(){
  if(!d.isConnected)return;
  const rows=selectionRows();body.replaceChildren();
  for(const r of rows){
   const card=el("article");card.className="selection-row";
   const art=artwork(r.p,"icon",r.repository),info=el("div");info.className="selection-info";
   const controls=el("div");controls.className="selection-controls";
   const title=el("strong",r.name),origin=el("p",r.repository),picker=el("select");
   picker.setAttribute("aria-label","Release for "+r.name);
   const preferred=preferredRelease(r.s,r.p);
   const defaultOpt=el("option",preferred?"Latest Release · "+preferred.tag_name:"Latest Release · unavailable");defaultOpt.value="";picker.append(defaultOpt);
   for(const release of packageReleaseHistory(r.s,r.p)){const o=el("option",release.tag_name+(release.prerelease?" · Prerelease":" · Stable"));o.value=release.tag_name;picker.append(o);}
   if(r.manual&&r.tag===null){const o=el("option","Previously selected release unavailable");o.value=selectedReleases.get(SparkSelection.key(r.repository,r.packageId));picker.append(o);}
   picker.value=r.manual?(selectedReleases.get(SparkSelection.key(r.repository,r.packageId))||""):"";
   picker.disabled=selectionBusy;
   picker.onchange=()=>{const k=SparkSelection.key(r.repository,r.packageId);if(picker.value)selectedReleases.set(k,picker.value);else selectedReleases.delete(k);redraw();};
   const remove=packageActionIcon("trash","Remove package from selection");remove.disabled=selectionBusy;remove.onclick=()=>{const k=SparkSelection.key(r.repository,r.packageId);selected.delete(k);selectedReleases.delete(k);drawCatalog();redraw();};
   const stateLine=el("p",r.error||("Inspected · "+r.candidate.candidate.version+" · "+r.candidate.asset));stateLine.className="selection-state";
   info.append(title,origin,picker,stateLine);
   if(r.candidate){const details=el("details");details.append(el("summary","Exact inspected artifact"),el("p","Member: "+r.candidate.candidate.path),el("p","Package SHA-256: "+r.candidate.candidate.sha256),el("p","Asset SHA-256: "+r.candidate.assetHash));info.append(details);}
   const warnings=selectionWarnings(r.s,r.p);if(warnings.length){const panel=el("details");panel.append(el("summary","Dependency and conflict review ("+warnings.length+")"),...warnings.map(w=>el("p",w)));info.append(panel);}
   controls.append(remove);card.append(art,info,controls);body.append(card);
  }
  if(!rows.length)body.append(el("p","No packages selected."));
  const result=SparkSelection.buildRequests(rows);
  plan.disabled=selectionBusy||sourceBusy||!result.requests.length;
  inspect.disabled=selectionBusy||sourceBusy||!rows.some(r=>r.tag&&!r.candidate&&!["release_error","mapping_error"].includes(r.s.discovery?.status));
  clear.disabled=selectionBusy||!rows.length;
  updateSelectionToolbar();
 }
 clear.onclick=()=>{selected.clear();selectedReleases.clear();drawCatalog();redraw();};
 inspect.onclick=async()=>{
  if(selectionBusy||sourceBusy)return;
  const jobs=new Map();for(const r of selectionRows())if(r.tag&&!r.candidate&&!["release_error","mapping_error"].includes(r.s.discovery?.status))jobs.set(JSON.stringify([r.repository,r.tag]),r);
  selectionBusy=true;redraw();
  const errors=[];let done=0;
  try{
   for(const r of jobs.values()){
    if(!d.isConnected)break;
    status.textContent="Inspecting "+(++done)+" / "+jobs.size+" · "+r.name+" · "+r.tag;
    try{await invoke("inspect_release_assets",{key:r.repository,tag:r.tag});}catch(e){errors.push(r.name+": "+String(e));}
    try{sources=await invoke("list_sources");drawSources();}catch(e){errors.push(String(e));break;}
   }
   status.textContent=errors.length?errors.join(" · "):"Inspection complete. Review any remaining warnings.";
  }finally{selectionBusy=false;drawCatalog();redraw();}
 };
 plan.onclick=()=>{const result=SparkSelection.buildRequests(selectionRows());if(result.blockers.length){status.textContent=result.blockers.join(" · ");redraw();return;}previewUSB(result.requests);};
 redraw();
}
function releaseDate(value){
 const date=new Date(value||"");
 return Number.isNaN(date.getTime())?"":date.toLocaleDateString(undefined,{year:"numeric",month:"long",day:"numeric"});
}
function detailArtwork(p,s){
 const hero=artwork(p,"tile",s.key);hero.classList.add("store-hero");return hero;
}
function screenshotCarousel(p,s){
 const paths=SparkManifest.screenshots(p).map(x=>x.path);
 if(!paths.length)return null;
 const section=el("section");section.className="screenshot-section";
 const viewport=el("div");viewport.className="screenshot-viewport";
 const track=el("div");track.className="screenshot-track";viewport.append(track);
 const controls=el("div");controls.className="screenshot-controls";
 const prev=el("button","‹"),next=el("button","›"),dots=el("div");dots.className="screenshot-dots";
 prev.type=next.type="button";prev.setAttribute("aria-label","Previous screenshot");next.setAttribute("aria-label","Next screenshot");
 let active=0;
 const slides=paths.map((path,i)=>{
  const slide=el("div");slide.className="screenshot-slide";
  const img=el("img");img.alt=p.name+" screenshot "+(i+1);img.draggable=false;
  const status=el("span","Loading screenshot…");slide.append(status);
  fetchArtwork(s.key,path.trim(),p.id,"preview").then(result=>{img.onload=()=>{slide.replaceChildren(img);};img.onerror=()=>{status.textContent="Screenshot unavailable";};img.src=result.data;}).catch(()=>{status.textContent="Screenshot unavailable";});
  track.append(slide);return slide;
 });
 const buttons=paths.map((_,i)=>{const b=el("button");b.type="button";b.className="screenshot-dot";b.setAttribute("aria-label","Screenshot "+(i+1));b.onclick=()=>show(i);dots.append(b);return b;});
 function show(i){active=Math.max(0,Math.min(i,paths.length-1));track.style.transform="translateX(-"+active*100+"%)";buttons.forEach((b,j)=>b.setAttribute("aria-current",String(j===active)));slides.forEach((slide,j)=>slide.setAttribute("aria-hidden",String(j!==active)));prev.disabled=active===0;next.disabled=active===paths.length-1;}
 prev.onclick=()=>show(active-1);next.onclick=()=>show(active+1);prev.hidden=next.hidden=paths.length===1;
 controls.append(prev,dots,next);section.append(el("h2","Screenshots"),viewport,controls);show(0);return section;
}
function relationName(raw){
 const r=relationParts(raw);
 const matches=sources.flatMap(s=>s.packages.filter(p=>(p.internalId||p.id)===r.id).map(p=>({s,p})));
 const scoped=r.repository?matches.filter(x=>x.s.key===SparkProvenance.repoKey(r.repository)):matches;
 return (scoped.length===1?scoped[0].p.name:r.id)+(r.version?" "+r.version:"")+(r.bundled?" (same bundle)":"");
}
function openPackageDetails(s,p){
 const d=makeDialog(p.name);d.classList.add("store-page");
 const heading=d.querySelector(".detail-page-heading");if(heading)heading.remove();
 const hero=detailArtwork(p,s);if(hero)d.append(hero);
 const top=el("div");top.className="store-product";
 const identity=el("div");identity.className="store-identity";
 const icon=artwork(p,"icon",s.key),names=el("div");names.className="store-names";
 names.append(el("h1",p.name),el("p",p.forkBy?(p.forkBy+" · Fork of "+(p.author||"upstream project")):(p.author||s.name)));
 identity.append(icon,names);
 const controls=el("div");controls.className="store-controls";
 const install=el("button","Install"),versions=el("select"),msg=el("p");
 install.className="primary-action";install.dataset.usbInstall="true";versions.setAttribute("aria-label","Published version");
 const collect=el("button","Add to collection");collect.onclick=()=>{refreshActions();if(!collect.disabled)return addToCollection([{repository:s.key,packageId:p.id,tag:explicit?tag:null}]);};const pair=el("div");pair.className="store-action-pair";pair.append(installTooltip(install),collect);controls.append(pair,versions);top.append(identity,controls);d.append(top);
 const description=el("div");description.className="store-description";
 if(p.longDescription?.trim()){const rendered=SparkMarkdown.render(document,p.longDescription);rendered.className="store-long-description";description.append(rendered);}
 else description.append(el("p",p.description||"No description supplied."));
 d.append(description);
 const screenshots=screenshotCarousel(p,s);if(screenshots)d.append(screenshots);
 const relations=el("div");relations.className="store-relations";
 const changelog=el("details");changelog.className="store-section";
 const credits=el("details");credits.className="store-section";
 credits.append(el("summary","Credits and sources"),el("p","Source: https://github.com/"+s.key));
 if(p.upstreamRepository)credits.append(el("p","Upstream source: "+p.upstreamRepository));
 if(p.author)credits.append(el("p","Author: "+p.author));if(p.forkBy)credits.append(el("p","Fork by: "+p.forkBy));
 msg.className="store-status";msg.setAttribute("role","status");
 d.append(relations,changelog,credits,msg);
 let current=s,tag=chosenRelease(s,p).tag,explicit=selectedReleases.has(SparkSelection.key(s.key,p.id));
 function live(){return sources.find(x=>x.key===s.key&&x.enabled&&x.packages.some(x=>x.id===p.id))||null;}
 function populate(){
  current=live();const history=current?packageReleaseHistory(current,p):[];const preferred=current?preferredRelease(current,p):null;
  versions.replaceChildren();const placeholder=el("option",history.length?"Latest Release · "+(preferred?.tag_name||"Unavailable"):"Not yet released");placeholder.value="";versions.append(placeholder);
  for(const r of history){const o=el("option",r.tag_name+(r.prerelease?" · Prerelease":"")+(r.tag_name===preferred?.tag_name?" · Latest Release":""));o.value=r.tag_name;versions.append(o);}
  if(!explicit)tag=preferred?.tag_name||null;
  if(explicit&&tag&&!history.some(r=>r.tag_name===tag)){const missing=el("option",tag+" · Unavailable");missing.value=tag;versions.append(missing);}
  versions.value=explicit?tag||"":"";versions.disabled=!history.length||selectionBusy;
  show();
 }
 function refreshActions(){
  const blocked=selectionBusy||sourceBusy||!sourceReady||install.dataset.installBlocked==="true";
  const collectionReason=collectionAdditionReason(current,p,explicit?tag:null);
  setInstallAvailability(install,blocked,collect,!collectionsReady||collectionBusy||!!collectionReason);collect.title=collectionReason;
  versions.disabled=!current||!packageReleaseHistory(current,p).length||selectionBusy||sourceBusy;
 }
 function show(){
  const r=current?packageReleaseHistory(current,p).find(x=>x.tag_name===tag):null;
  const actual=r?inspectedVersion(current,p,r.tag_name):null;
  const version=actual?("v"+actual.replace(/^v/,"")):r?.tag_name;
  install.textContent=r?"Install "+version:"Install";
  const reason=!current?"Repository or package unavailable.":explicit&&!r?"Selected release unavailable. Choose another version explicitly.":["release_error","mapping_error"].includes(current.discovery?.status)?"Refresh or correct repository metadata.":!r?(current.discovery?.status==="catalog_only"?"Use the publisher’s installation instructions for this framework.":"No installable published package available."):"";
  install.dataset.installBlocked=String(!!reason);install.dataset.blockReason=reason;refreshActions();
  msg.textContent=reason;
  relations.replaceChildren();
  const candidate=r?SparkSelection.uniqueCandidate(inspectedCandidates(current,p,r.tag_name)):null;
  for(const [key,title] of [["requires","Depends on"],["conflicts","Conflicts with"]]){
   const list=[...new Set([...(p[key]||[]),...(candidate?.candidate[key]||[])].map(relationName))];
   const part=el("div");part.append(el("h3",title),el("p",list.length?list.join(", "):"None declared"));relations.append(part);
  }
  const wasOpen=changelog.open;changelog.replaceChildren(el("summary",r?"What's new in "+version:"Changelog"));
  if(r){const date=releaseDate(r.published_at);if(date)changelog.append(el("p",date+(r.prerelease?" · Prerelease":"")));changelog.append(SparkMarkdown.render(document,r.body));}
  else changelog.append(el("p","Choose a published version to see its changelog."));
  changelog.open=wasOpen;
 }
 versions.onchange=()=>{explicit=!!versions.value;tag=versions.value||(current?preferredRelease(current,p)?.tag_name:null)||null;show();};
 install.onclick=async()=>{await prepareInstall([{repository:s.key,packageId:p.id,tag,explicit}]);if(d.isConnected)populate();};
 d.refreshPackageDetails=populate;d.refreshPackageActions=refreshActions;populate();d.showModal();refreshActions();

}
function chooseModal(title,message,options,action="Continue"){
 return new Promise(resolve=>{
  const d=el("dialog");d.className="spark-confirm choice-dialog";
  const picker=el("select"),placeholder=el("option","Choose…");placeholder.value="";picker.append(placeholder);
  picker.setAttribute("aria-label",title);
  options.forEach((option,i)=>{const o=el("option",option.label);o.value=String(i);picker.append(o);});
  const actions=el("div");actions.className="actions confirm-actions";
  const cancel=el("button","Cancel"),ok=el("button",action);ok.className="primary-action";ok.disabled=true;
  picker.onchange=()=>ok.disabled=picker.value==="";cancel.onclick=()=>d.close("cancel");ok.onclick=()=>d.close("accept");
  actions.append(cancel,ok);d.append(el("h2",title),el("p",message),picker,actions);document.body.append(d);
  d.addEventListener("close",()=>{const value=d.returnValue==="accept"&&picker.value!==""?options[Number(picker.value)]?.value:null;d.remove();resolve(value??null);},{once:true});d.showModal();
 });
}
function installResult(title,message,details=[]){
 return new Promise(resolve=>{
  const d=el("dialog");d.className="spark-confirm install-result";d.append(el("h2",title),el("p",message));
  if(details.length){const advanced=el("details");advanced.append(el("summary","Technical details"),...details.map(x=>el("p",x)));d.append(advanced);}
  const actions=el("div");actions.className="actions confirm-actions";const ok=el("button","Close");ok.className="primary-action";ok.onclick=()=>d.close();actions.append(ok);d.append(actions);document.body.append(d);d.addEventListener("close",()=>{d.remove();resolve();},{once:true});d.showModal();
 });
}
function showInstallProgress(phase,completed=null,total=null){
 const root=$("install-progress"),bar=$("install-progress-bar");
 root.hidden=false;$("install-phase").textContent=phase;
 const known=Number.isInteger(completed)&&Number.isInteger(total)&&total>0;
 if(known){bar.max=total;bar.value=Math.min(completed,total);$("install-progress-count").textContent=completed+" / "+total;}
 else{bar.removeAttribute("value");bar.max=1;$("install-progress-count").textContent="";}
}
function hideInstallProgress(){$("install-progress").hidden=true;}
function chooseInstallVersions(rows){
 return new Promise(resolve=>{
  const d=el("dialog");d.className="spark-confirm source-import-review";
  d.append(el("h2","Choose package versions"),el("p","Review the selected versions before continuing."));
  const list=el("div");list.className="manifest-import-list";
  const pickers=rows.map(row=>{
   const label=el("label",row.name),picker=el("select");
   picker.setAttribute("aria-label","Version for "+row.name);
   const empty=el("option","Choose a version…");empty.value="";picker.append(empty);
   for(const r of row.history){const o=el("option",r.tag_name+(r.tag_name===row.preferred?" · Latest Release":r.prerelease?" · Prerelease":""));o.value=r.tag_name;picker.append(o);}
   picker.value=row.tag||"";label.append(picker);list.append(label);return picker;
  });
  const actions=el("div");actions.className="actions confirm-actions";
  const cancel=el("button","Cancel"),ok=el("button","Continue");ok.className="primary-action";
  const validate=()=>{ok.disabled=pickers.some(p=>!p.value);};
  for(const picker of pickers)picker.onchange=validate;
  validate();cancel.onclick=()=>d.close("cancel");ok.onclick=()=>d.close("accept");
  actions.append(cancel,ok);d.append(list,actions);document.body.append(d);
  d.addEventListener("close",()=>{const value=d.returnValue==="accept"&&!pickers.some(p=>!p.value)?rows.map((r,i)=>({repository:r.repository,packageId:r.packageId,tag:pickers[i].value})):null;d.remove();resolve(value);},{once:true});d.showModal();
 });
}
async function prepareInstall(items,updateContext=null){
 if(selectionBusy||sourceBusy||usbBusy||usbLockTask||!usbVolumes.length||!items.length||items.length>256)return;
 selectionBusy=true;updateSelectionToolbar();usbControls();
 const report=text=>{$("status").textContent=text;};
 let requests=[];const rows=[],inspected=new Set();
 let writeStarted=false,completedVolume=null;
 showInstallProgress("Resolving selected releases",0,items.length);
 try{
  for(const item of items){
   let source=sources.find(x=>x.key===item.repository&&x.enabled),pkg=source?.packages.find(p=>p.id===item.packageId);
   if(!source||!pkg)throw Error("A selected package is no longer enabled.");
   if(["release_error","mapping_error"].includes(source.discovery?.status))throw Error(pkg.name+": refresh or correct repository metadata.");
   const history=packageReleaseHistory(source,pkg);
   let tag=item.explicit?item.tag:preferredRelease(source,pkg)?.tag_name;
   if(!history.length)throw Error(pkg.name+": no published package release available.");
   if(!history.some(r=>r.tag_name===tag)){if(item.explicit)throw Error(pkg.name+": selected release "+(tag||"(none)")+" is no longer available. Select another version explicitly.");tag=null;}
   rows.push({repository:source.key,packageId:pkg.id,name:pkg.name,tag,history,preferred:preferredRelease(source,pkg)?.tag_name});
   showInstallProgress("Resolving selected releases",rows.length,items.length);
  }
  if(rows.some(r=>!r.tag)){
   hideInstallProgress();
   requests=await chooseInstallVersions(rows);
   if(!requests){report("Installation canceled");return;}
  }else requests=rows.map(({repository,packageId,tag})=>({repository,packageId,tag}));
  let checked=0;showInstallProgress("Checking release archives",checked,requests.length);
  for(const request of requests){
   const source=sources.find(x=>x.key===request.repository),pkg=source?.packages.find(p=>p.id===request.packageId);
   if(!source||!pkg)throw Error("Selected package changed.");
   if(SparkSelection.uniqueCandidate(inspectedCandidates(source,pkg,request.tag))){showInstallProgress("Checking release archives",++checked,requests.length);continue;}
   const key=JSON.stringify([request.repository,request.tag]);
   if(!inspected.has(key)){
    inspected.add(key);report("Checking "+pkg.name+" · "+request.tag+"…");
    await invoke("inspect_release_assets",{key:request.repository,tag:request.tag});sources=await invoke("list_sources");drawSources();
   }
   const current=sources.find(x=>x.key===request.repository);
   if(!current||!SparkSelection.uniqueCandidate(inspectedCandidates(current,pkg,request.tag))){
    const warnings=current?.inspections?.[request.tag]?.result?.warnings||[];
    hideInstallProgress();await installResult("Package needs attention",pkg.name+" "+request.tag+" could not be resolved to one verified inspected artifact. No files were written.",warnings);report("Installation blocked");return;
   }
   showInstallProgress("Checking release archives",++checked,requests.length);
  }
  showInstallProgress("Checking USB destination");report("Checking USB destination…");
  const volumes=await invoke("list_usb_volumes");
  if(!volumes.length){hideInstallProgress();await installResult("Connect a USB drive","Connect a mounted exFAT USB drive and try again.");report("No eligible USB drive");return;}
  const requestedVolume=updateContext?.volume||usbDestination;
  let v=volumes.find(x=>requestedVolume&&usbKey(x)===usbKey(requestedVolume));
  if(updateContext&&!v)throw Error("Original USB was disconnected; reconnect it before updating.");
  if(!v){v=await chooseModal("Choose USB destination","Select the drive for the selected packages.",volumes.map(x=>({label:(x.label||"USB")+" · "+x.root,value:x})));}
  if(!v){report("Installation canceled");return;}
  usbDestination={id:v.id,root:v.root,capacity:v.capacity};
  showInstallProgress("Checking dependencies, downloading and rehearsing installation");
  report("Checking dependencies and verifying package bytes…");
  
  const args={id:v.id,root:v.root,requests,updateTargets:updateContext?.targets||[]};
  let plan=await invoke("prepare_usb_recovery",args);
  if(plan.locked_decisions?.length){
   hideInstallProgress();
   const detail=plan.locked_decisions.map(d=>d.id+" → "+d.version+"\n"+d.locked_files.join(", ")).join("\n\n");
   const policy=await chooseModal("Locked older versions",detail+"\n\nKeeping both preserves locked files. Head-unit handling of multiple versions is not verified.",[{label:"Keep both versions",value:"keep_both"},{label:"Skip affected updates",value:"skip"}],"Continue");
   if(!policy){report("Installation canceled · No USB files written");return;}
   showInstallProgress("Revalidating locked-version decision");
   plan=await invoke("prepare_usb_recovery",{...args,lockedOverride:{policy,token:plan.locked_review_token}});
   if(plan.locked_decisions?.length)throw Error("Locked-version decision changed; retry.");
  }
  const skipped=plan.steps?.filter(s=>s.action==="skipped_locked").length||0;
  const completedRequests=requests.filter((_,i)=>plan.steps?.[i]?.action!=="skipped_locked");
  const skipNotice=skipped?" · "+skipped+" locked update"+(skipped===1?"":"s")+" skipped":"";
  if(plan.recovery_id){
   const review=await invoke("review_usb_install",{id:v.id,root:v.root,recoveryId:plan.recovery_id});
   hideInstallProgress();
   // The explicit Install action authorizes the normal reviewed transaction.
   // Native review still binds the exact destination, artifacts and recovery ID.
   if(!review||review.recovery_id!==plan.recovery_id||usbKey(review.volume)!==usbKey(v)||review.resume)throw Error("Prepared installation review changed; no USB files written.");
   writeStarted=true;
   const result=await runUsbInstall(v,review.recovery_id);
   hideInstallProgress();
   if(result==="complete"){completedVolume=await publishUSBCompletion(v)?v:null;for(const r of completedRequests){const k=SparkSelection.key(r.repository,r.packageId);selected.delete(k);selectedReleases.delete(k);}report("USB installation verified · "+(v.label||v.root)+skipNotice);}
   else{
    report("Installation paused");
    await installResult("Installation paused","Some packages may already be on the USB. Resume from USB Library.");
    if(await confirmAction("Resume installation?","Review the interrupted transaction before continuing. Existing verified packages will not be overwritten.","Review recovery")){
     const resumed=await invoke("review_usb_recovery",{id:v.id,root:v.root,recoveryId:review.recovery_id});
     if(await confirmUsbInstall(resumed)){
      const outcome=await runUsbInstall(v,resumed.recovery_id);
      hideInstallProgress();if(outcome==="complete"){completedVolume=await publishUSBCompletion(v)?v:null;for(const r of completedRequests){const k=SparkSelection.key(r.repository,r.packageId);selected.delete(k);selectedReleases.delete(k);}}report(outcome==="complete"?"USB installation verified"+skipNotice:"Installation paused");
      if(outcome!=="complete")await installResult("Installation paused","Resume from USB Library when ready.");
     }
    }
   }
   return;
  }
  {
   hideInstallProgress();
   const blockers=plan.blockers||[];
   const alreadyPresent=!blockers.length&&plan.steps?.length>0&&plan.steps.every(x=>["already_present","duplicate_request","skipped_locked"].includes(x.action));
   report(alreadyPresent?"Packages already on USB":"Installation blocked · No USB files written");
   if(alreadyPresent){for(const r of completedRequests){const k=SparkSelection.key(r.repository,r.packageId);selected.delete(k);selectedReleases.delete(k);}report(skipped?"No files written"+skipNotice:"Selected packages already on USB · No changes needed");}
   else await installResult("Installation blocked",blockers.length?blockers.join("\n\n"):"No packages were copied to USB. Installation preparation did not return a usable transaction.");
   return;
  }
 }catch(e){hideInstallProgress();report(writeStarted?"Installation needs review":"Installation blocked");await installResult("Installation could not continue",String(e)+(writeStarted?" USB contents may have changed. Preserve transaction files for recovery.":" No USB files were written."));}
 finally{hideInstallProgress();await finishUSBMutation(completedVolume);drawSources();}
}

async function syncLibrary(){for(const s of sources){try{await invoke("sync_repository_manifest",{repository:s.key});}catch(e){artworkErrors.set(s.key+"\nLibrary\nManifest","Library write failed: "+String(e));}}}

async function inspectArchive(){
 try{const result=await invoke("inspect_local_archive");if(!result)return;const d=makeDialog("Read-only ZIP inspection");d.append(el("p","Detected structure: "+result.format));
 for(const p of result.candidates){d.append(el("h3",p.name+" · "+p.version),el("p","Package: "+p.id),el("p","Member: "+p.path),el("p","Declared requirement: "+p.hmgapi),el("p","Bytes: "+p.bytes.toLocaleString()),el("p","SHA-256: "+p.sha256),el("p","Authors: "+(p.authors||[]).join(", ")),...relationDetails(p));}
 for(const w of result.warnings)d.append(el("p","⚠ "+w));const close=el("button","Close");close.onclick=()=>d.close();d.append(close);d.showModal();
 }catch(e){$("source-status").textContent="Archive inspection failed: "+String(e);}
}

function attribution(p){const lines=[];if(p.forkBy)lines.push(el("p","Fork by: "+p.forkBy));lines.push(el("p","Author: "+(p.author||"Unknown")));if(p.upstreamRepository)lines.push(el("p","Upstream: "+p.upstreamRepository));return lines;}
function relationParts(r){if(typeof r==="string"){const m=r.trim().match(/^(\S+)(?:\s+(.+))?$/);return {id:m?.[1]||"",version:m?.[2]||""};}return r||{};}
function relationDetails(p){const out=[];for(const [key,label] of [["requires","Requires"],["conflicts","Conflicts"]]){for(const raw of p[key]||[]){const r=relationParts(raw);out.push(el("p",label+": "+r.id+(r.version?" "+r.version:"")+(r.repository?" · From "+r.repository:"")+(r.bundled?" · Same bundle required":"")+(r.reason?" — "+r.reason:"")));}}for(const id of p.replaces||[])out.push(el("p","Replaces: "+id+" (informational; not a dependency alias)"));return out;}
function selectionWarnings(s,p){
 const out=[],all=sources.filter(x=>x.enabled).flatMap(x=>x.packages.map(q=>({s:x,p:q}))),k=s.key+"/"+p.id,chosen=all.filter(x=>selected.has(x.s.key+"/"+x.p.id)),identity=x=>x.p.internalId||x.p.id;
 const same=all.filter(x=>x.s.key+"/"+x.p.id!==k&&identity(x).toLowerCase()===(p.internalId||p.id).toLowerCase());
 if(same.length)out.push("Potential package ID collision: "+same.map(x=>x.s.key).join(", "));
 if(!selected.has(k))return out;
 function evaluate(x,range){const tag=chosenRelease(x.s,x.p).tag;return SparkVersions.satisfies(inspectedVersion(x.s,x.p,tag)||tag,range);}
 function scoped(owner,target,r){return SparkProvenance.scope({repository:owner.s.key},{repository:target.s.key},r);}
 function describe(r){return r.id+(r.version?" "+r.version:"")+(r.repository?" from "+r.repository:"")+(r.bundled?" in the same bundle":"");}
 for(const raw of effectiveRelations(s,p,"requires")){
  const r=relationParts(raw),matches=chosen.filter(x=>identity(x)===r.id);
  if(!matches.length){out.push("Required package not selected: "+r.id+(r.version?" "+r.version:"")+" (USB not checked)");continue;}
  const eligible=matches.filter(x=>scoped({s,p},x,r)!==false);
  if(!eligible.length){out.push("Selected dependency has wrong provenance: "+describe(r));continue;}
  const outcomes=eligible.map(x=>{const v=evaluate(x,r.version),scope=scoped({s,p},x,r);return v===false?false:scope===null?null:v;});
  if(outcomes.includes(true))out.push("Requirement provisionally met: "+describe(r)+" (mod.json not verified)");
  else if(outcomes.includes(null))out.push("Requirement unresolved: "+describe(r)+" (bundle or version not verified)");
  else out.push("Selected release tags do not meet requirement: "+describe(r)+" (provisional)");
 }
 function conflict(owner,other,raw){const r=relationParts(raw);if(r.id!==identity(other))return;const scope=scoped(owner,other,r),version=evaluate(other,r.version);if(scope===false||version===false)return;const result=scope===null||version===null?null:true;out.push((result===null?"Possible version-specific conflict: ":"Declared conflict: ")+owner.p.name+" / "+other.p.name+(r.version?" ("+r.version+"; release tag provisional)":""));}
 for(const other of chosen){if(other.s.key+"/"+other.p.id===k)continue;for(const raw of effectiveRelations(s,p,"conflicts"))conflict({s,p},other,raw);for(const raw of effectiveRelations(other.s,other.p,"conflicts"))conflict(other,{s,p},raw);}
 // Only selected, uniquely identified dependencies create graph edges.
 const byId=new Map();for(const x of chosen){const id=identity(x);if(!byId.has(id))byId.set(id,[]);byId.get(id).push(x);}
 const visiting=new Set(),visited=new Set(),trail=[];
 function walk(x){const id=x.s.key+"/"+x.p.id;if(visiting.has(id)){const i=trail.findIndex(t=>t.key===id);return [...trail.slice(i).map(t=>t.name),x.p.name];}if(visited.has(id))return null;visiting.add(id);trail.push({key:id,name:x.p.name});
  for(const raw of effectiveRelations(x.s,x.p,"requires")){const r=relationParts(raw),targets=(byId.get(r.id)||[]).filter(t=>scoped(x,t,r)===true&&evaluate(t,r.version)!==false);if(targets.length===1){const cycle=walk(targets[0]);if(cycle)return cycle;}}
  trail.pop();visiting.delete(id);visited.add(id);return null;
 }
 const cycle=walk({s,p});if(cycle)out.push("Declared dependency cycle: "+cycle.join(" → "));
 return [...new Set(out)];
}

async function inspectPublished(key,tag,button,onInspected){
 const origin=visiblePage();
 button.disabled=true;const old=button.textContent;button.textContent="Inspecting ZIP assets…";
 try{const result=await invoke("inspect_release_assets",{key,tag});sources=await invoke("list_sources");drawSources();onInspected?.();if(visiblePage()!==origin)return;const d=makeDialog("Published asset inspection · "+tag);
 for(const a of result.assets){d.append(el("h3",a.asset),el("p",a.format+" · "+(a.publisher_digest_verified?"Publisher asset digest matched":"No publisher digest supplied")));for(const c of a.candidates)d.append(el("p",c.name+" · "+c.version+" · "+c.id+" · "+c.path),el("p","SHA-256: "+c.sha256),...relationDetails(c));for(const w of a.warnings)d.append(el("p","⚠ "+w));}
 d.append(el("h3","Preferred equivalent distributions"));for(const c of result.preferred)d.append(el("p",c.id+" "+c.version+" → "+c.asset+" · "+c.path));for(const w of result.warnings)d.append(el("p","⚠ "+w));d.append(el("p","Results are structural inspection only; signatures and transfer eligibility are not verified."));const close=el("button","Close");close.onclick=()=>d.close();d.append(close);d.showModal();
 }catch(e){if(visiblePage()!==origin){$("status").textContent="Inspection failed: "+String(e);return;}const d=makeDialog("Inspection failed");d.append(el("p",String(e)));const close=el("button","Close");close.onclick=()=>d.close();d.append(close);d.showModal();}finally{button.disabled=false;button.textContent=old;}
}

function effectiveRelations(s,p,key){
 const declared=p[key]||[],tag=chosenRelease(s,p).tag;
 if(!tag)return declared;
 const candidates=inspectedCandidates(s,p,tag);
 const exact=SparkSelection.uniqueCandidate(candidates);
 if(!exact)return declared;
 const native=exact.candidate[key]||[];
 // Native constraints remain independent of Spark provenance constraints.
 return [...new Map([...declared,...native].map(r=>[JSON.stringify(relationParts(r)),r])).values()];
}

var usbVolumes=[],usbBusy=false,usbDiscovered=false;
let usbDestination=null;
const usbCache=new Map();
let usbPolling=false,usbRefreshRunning=false,usbRefreshPending=false,usbEpoch=0;
let usbRefreshTask=null,usbFocusedPending=false,usbPassivePending=false;
var usbLockTask=null;
const usbLockIntents=new Map();
const usbKey=v=>JSON.stringify([v.id,v.root,v.capacity]);
function installTooltip(button){const wrap=el("span");wrap.className="install-tooltip";wrap.append(button);return wrap;}
function setInstallAvailability(button,blocked,collect=null,collectionBlocked=false){const missing=!usbVolumes?.length;const shared=blocked||usbBusy||!!usbLockTask;button.disabled=shared||missing;if(collect)collect.disabled=shared||collectionBlocked;const reason=blocked?button.dataset.blockReason||"Operation unavailable":usbBusy?"USB scan in progress":usbLockTask?"Saving USB lock changes":missing?"Insert a USB to install":"";const wrap=button.parentElement;if(wrap?.classList.contains("install-tooltip")){wrap.title=reason;wrap.tabIndex=reason?0:-1;wrap.setAttribute("aria-label",reason);}button.title=reason;}
function refreshInstallControls(){updateSelectionToolbar();for(const b of document.querySelectorAll("[data-usb-install]"))setInstallAvailability(b,selectionBusy||sourceBusy||b.dataset.installBlocked==="true"||(b.dataset.collectionInstall==="true"&&collectionBusy));for(const b of document.querySelectorAll("[data-collection-edit]"))b.disabled=collectionBusy||b.dataset.collectionBlocked==="true";for(const entry of pageStack)entry.node.refreshPackageActions?.();}
function selectedUSB(){
 const value=$("usb-volume").value;
 return value===""?null:usbVolumes[Number(value)]||null;
}
function usbControls(){
 if(selectionBusy&&usbRefreshRunning&&!usbBusy){usbEpoch++;usbPassivePending=true;}
 refreshInstallControls();
 $("usb-refresh").disabled=usbBusy||selectionBusy||!!usbLockTask;
 $("usb-volume").disabled=usbBusy||selectionBusy||!!usbLockTask||!usbVolumes.length;
 for(const b of $("usb-inventory").querySelectorAll("[data-usb-mutation]"))b.disabled=usbBusy||selectionBusy|| (!!usbLockTask&&b.dataset.usbLock!=="true")||b.dataset.blocked==="true"||(b.dataset.requiresSources==="true"&&sourceBusy)||!usbCache.get(usbKey(selectedUSB()||{}))?.enabled;
 for(const b of $("usb-inventory").querySelectorAll("[data-usb-selection]"))b.disabled=usbBusy||selectionBusy||!!usbLockTask||b.dataset.blocked==="true"||!usbCache.get(usbKey(selectedUSB()||{}))?.enabled;
 for(const b of $("usb-inventory").querySelectorAll("[data-usb-check]"))b.disabled=sourceBusy||selectionBusy||usbBusy||!sourceReady;
 for(const b of $("usb-recovery").querySelectorAll("button"))b.disabled=usbBusy||selectionBusy||!!usbLockTask||b.dataset.enabled!=="true";
}
function capacity(v){
 $("usb-capacity").hidden=!v;
 if(!v)return;
 const used=Math.max(0,v.capacity-v.free);
 const gib=n=>(n/1073741824).toFixed(1)+" GiB";
 $("usb-capacity-name").textContent=(v.label||"USB")+" · "+v.root;
 $("usb-capacity-text").textContent=gib(v.free)+" free / "+gib(v.capacity);
 const bar=$("usb-capacity-bar");
 bar.max=Math.max(1,v.capacity);bar.value=Math.min(bar.max,used);
 bar.setAttribute("aria-valuetext",gib(used)+" used, "+gib(v.free)+" free");
}
function usbUpdateRows(result){
 return result.entries.filter(r=>r.package).map(r=>{
  const match=SparkUsbLibrary.matchPackage(r.package,sources,r.association?.provenance);
  if(!match?.s.enabled)return {r,update:{state:"unavailable"}};
  const {s,p}=match;
  if(["release_error","mapping_error"].includes(s.discovery?.status))return {r,update:{state:"unavailable"}};
  const release=preferredRelease(s,p),candidate=release&&SparkSelection.uniqueCandidate(inspectedCandidates(s,p,release.tag_name));
  const preferred=release?{...release,inspectedVersion:candidate?.candidate.version,sha256:candidate?.candidate.sha256}:null;
  return {r,match,repository:s.key,packageId:p.id,update:SparkUsbLibrary.updateCandidate(r.package,preferred,SparkVersions.compare)};
 });
}
function runUSBUpdates(result,groups){
 const items=groups.map(g=>({repository:g.repository,packageId:g.packageId,tag:g.tag,explicit:true}));
 const targets=groups.flatMap(g=>g.rows.map(x=>({repository:g.repository,packageId:g.packageId,filename:x.r.filename,sha256:x.r.package.sha256})));
 return prepareInstall(items,{volume:result.volume,targets});
}
let usbDeleteVolume=null;const usbDeleteSelection=new Set();
async function deleteUSBSelection(result,rows){
 if(!rows.length||usbBusy||selectionBusy||usbLockTask)return;
 let completedVolume=null;
 // A deliberate click on an enabled delete control is authorization.
 // Reconcile against the current cache; native still verifies every exact target.
 const cache=usbCache.get(usbKey(result.volume));
 if(!cache?.enabled||cache.inventory.metadata.status==="invalid")return;
 const reviewed=SparkUsbLibrary.reconcileDeletion(cache.inventory.entries,new Set(rows.map(SparkUsbLibrary.deleteKey)));
 if(reviewed.length!==rows.length)return;
 rows=reviewed;
 if(usbBusy||selectionBusy||usbLockTask||usbKey(selectedUSB()||{})!==usbKey(result.volume))return;
 selectionBusy=true;usbControls();
 try{await invoke("delete_usb_packages",{id:result.volume.id,root:result.volume.root,targets:rows.map(r=>({filename:r.filename,sha256:r.package.sha256})),confirmed:true});applyConfirmedUSBEdit(result.volume,rows,null);completedVolume=result.volume;$("status").textContent=rows.length+" package"+(rows.length===1?"":"s")+" deleted";}
 catch(e){await installResult("Deletion needs review",String(e));}finally{await finishUSBMutation(completedVolume);}
}
// Static SVG geometry, no user-controlled markup. Native button retains keyboard semantics.
function packageActionIcon(kind,label,state=""){
 const button=el("button");button.type="button";button.className="package-action-icon "+kind+"-action";button.title=label;button.setAttribute("aria-label",label);if(state)button.dataset.lockState=state;
 const ns="http://www.w3.org/2000/svg",svg=document.createElementNS(ns,"svg");svg.setAttribute("viewBox","0 0 24 24");svg.setAttribute("aria-hidden","true");svg.setAttribute("fill","none");svg.setAttribute("stroke","currentColor");svg.setAttribute("stroke-width","1.7");svg.setAttribute("stroke-linecap","round");svg.setAttribute("stroke-linejoin","round");
 function path(d,cls){const node=document.createElementNS(ns,"path");node.setAttribute("d",d);if(cls)node.setAttribute("class",cls);svg.append(node);return node;}
 if(kind==="lock"){
  path("M7 11V7a5 5 0 0 1 10 0v4","lock-shackle");path("M5 11h14v10H5z","lock-body");path("M12 15v2","lock-keyhole");
  path("M20 3h2m-1-1v2","lock-unknown");
 }else if(kind==="edit"){
  const ink=path("M3 17 C5 13 6 13 8 16 S11 19 13 15 S15 13 16 15","edit-ink-line");
  const pen=path("M0 0 L1 -4 L9 -12 L12 -9 L4 -1 Z M7 -10 L10 -7","edit-pen");
  pen.setAttribute("transform","translate(8.4 15.6) scale(0.6)");
  // The same sampled distance determines the visible ink endpoint and nib.
  // Reverse from the current progress on exit, including mid-animation.
  let progress=0,goal=0,frame=0,last=null,hovered=false,focused=false;
  const reduced=window.matchMedia("(prefers-reduced-motion: reduce)");
  const length=ink.getTotalLength();
  ink.style.strokeDasharray=String(length);
  function paint(p){
   const draw=Math.max(0,Math.min(1,(p-.25)/.75));
   const point=ink.getPointAtLength(length*draw);
   const approach=Math.min(1,p/.25);
   const x=8.4+(point.x-8.4)*approach,y=15.6+(point.y-15.6)*approach;
   pen.setAttribute("transform","translate("+x+" "+y+") scale(0.6)");
   ink.style.strokeDashoffset=String(length*(1-draw));
   ink.style.visibility=draw>0?"visible":"hidden";
   // Fill completes at 350 ms, writing at 560 ms. Reverse the fill
   // from its current height immediately on exit, not after writing.
   button.style.setProperty("--edit-ink-progress",String(p));
  }
  function tick(now){
   frame=0;
   if(!button.isConnected)return;
   if(last===null)last=now;
   const step=Math.min(1,(now-last)/560);last=now;
   progress=goal>progress?Math.min(goal,progress+step):Math.max(goal,progress-step);
   paint(progress);
   if(progress!==goal)frame=requestAnimationFrame(tick);else last=null;
  }
  function sync(){
   goal=!button.disabled&&(hovered||focused)?1:0;
   button.dataset.editActive=String(goal===1);
   if(reduced.matches){if(frame)cancelAnimationFrame(frame);frame=0;last=null;progress=goal;paint(progress);return;}
   if(!frame&&progress!==goal){last=null;frame=requestAnimationFrame(tick);}
  }
  button.addEventListener("pointerenter",()=>{hovered=true;sync();});
  button.addEventListener("pointerleave",()=>{hovered=false;sync();});
  button.addEventListener("focus",()=>{focused=button.matches(":focus-visible");sync();});
  button.addEventListener("blur",()=>{focused=false;sync();});
  // Attribute changes while hovered must return the icon to its resting state.
  new MutationObserver(sync).observe(button,{attributes:true,attributeFilter:["disabled"]});
  paint(0);
 }else{
  path("M6 8l1 13h10l1-13M10 11v6m4-6v6","trash-body");path("M4 6h16M9 6V3h6v3","trash-lid");
 }
 button.append(svg);return button;
}
function renderUSBInventory(result){
 const out=$("usb-inventory");out.replaceChildren();
 const updateRows=usbUpdateRows(result),rows=updateRows.map(x=>x.r);
 const volumeKey=usbKey(result.volume);if(usbDeleteVolume!==volumeKey){usbDeleteSelection.clear();usbDeleteVolume=volumeKey;}
 const eligible=rows.filter(SparkUsbLibrary.deletable),validKeys=new Set(eligible.map(SparkUsbLibrary.deleteKey));for(const key of usbDeleteSelection)if(!validKeys.has(key))usbDeleteSelection.delete(key);
 $("usb-status").textContent=rows.length+" package"+(rows.length===1?"":"s")+" on USB";
 capacity(result.volume);
 if(!rows.length){const empty=el("div");empty.className="usb-empty";const plus=el("button","+");plus.className="usb-add";plus.type="button";plus.setAttribute("aria-label","Add packages");plus.onclick=()=>{leaveUSB("hub");hubTab(false);};empty.append(plus,el("h2","No packages found"),el("p","Add packages from Package Hub"));out.append(empty);}
 const groups=SparkUsbLibrary.updateGroups(updateRows);
 if(rows.length){const toolbar=el("div");toolbar.className="usb-package-toolbar";const actions=el("div");actions.className="actions usb-update-actions";
  const check=el("button","Check for updates");check.dataset.usbCheck="true";check.disabled=sourceBusy||selectionBusy||usbBusy||!sourceReady;check.onclick=async()=>{await $("refresh-all").onclick();};
  const all=el("button","Update All");all.dataset.usbMutation="true";all.dataset.requiresSources="true";all.dataset.blocked=String(!groups.length||result.metadata.status==="invalid");all.disabled=sourceBusy||selectionBusy||usbBusy||all.dataset.blocked==="true"||!usbCache.get(usbKey(result.volume))?.enabled;all.onclick=()=>runUSBUpdates(result,groups);
  const updateCount=el("span",groups.length?groups.length+" package"+(groups.length===1?"":"s")+" with updates available":"No confirmed newer releases");updateCount.className="usb-update-count";actions.append(check,all,updateCount);
  const deletionActions=el("div");deletionActions.className="actions usb-delete-actions";
  const selectAll=el("button","Select unlocked"),clear=el("button","Clear selection"),delSelected=el("button","Delete "+usbDeleteSelection.size+" selected");
  selectAll.dataset.usbSelection="true";selectAll.dataset.blocked=String(!eligible.length||result.metadata.status==="invalid");selectAll.disabled=selectionBusy||usbBusy||selectAll.dataset.blocked==="true"||!usbCache.get(volumeKey)?.enabled;selectAll.onclick=()=>{for(const row of eligible)usbDeleteSelection.add(SparkUsbLibrary.deleteKey(row));renderUSBInventory(result);};
  clear.dataset.usbSelection="true";clear.dataset.blocked=String(!usbDeleteSelection.size);clear.disabled=selectionBusy||usbBusy||clear.dataset.blocked==="true"||!usbCache.get(volumeKey)?.enabled;clear.onclick=()=>{usbDeleteSelection.clear();renderUSBInventory(result);};
  delSelected.dataset.usbMutation="true";delSelected.dataset.blocked=String(!usbDeleteSelection.size||result.metadata.status==="invalid");delSelected.disabled=usbBusy||selectionBusy||delSelected.dataset.blocked==="true"||!usbCache.get(volumeKey)?.enabled;
  delSelected.onclick=()=>deleteUSBSelection(result,SparkUsbLibrary.reconcileDeletion(rows,usbDeleteSelection));
  deletionActions.append(selectAll,clear,delSelected);toolbar.append(actions,deletionActions);out.append(toolbar);
 }
 for(const {r,match,update} of updateRows){
  const c=r.package;
  const p=match?.p||{name:c.name,id:c.id};const card=el("article");card.className="usb-package-card usb-installed-row";
  const info=el("div");info.className="usb-installed-info";info.append(el("h3",p.name||c.name),el("p",p.forkBy?p.forkBy+" · Fork of "+(p.author||"upstream project"):p.author||c.authors?.join(", ")||"Unknown author"),el("p","Installed on USB · "+c.version));
  card.append(artwork(p,"tile",match?.s.key),info);
  const intent=usbLockIntents.get(usbLockKey(result.volume,r));
  const lockState=intent?(intent.desired?"locked":"unlocked"):(r.association?.lock_state||"unknown"),locked=lockState==="locked";
  const lock=packageActionIcon("lock",locked?"Unlock package":lockState==="unknown"?"Set package lock":"Lock package",lockState);lock.dataset.usbMutation="true";lock.dataset.blocked=String(result.metadata.status==="invalid");lock.disabled=usbBusy||selectionBusy||result.metadata.status==="invalid"||!usbCache.get(usbKey(result.volume))?.enabled;
  lock.dataset.usbLock="true";
  const controls=el("div");controls.className="usb-installed-controls";const updateSlot=el("div");updateSlot.className="usb-update-slot";
  lock.setAttribute("aria-pressed",lockState==="unknown"?"mixed":String(locked));
  function drawLockIntent(value,pending){
   const state=value?"locked":"unlocked",label=value?"Unlock package":"Lock package";
   lock.dataset.lockState=state;lock.dataset.pending=String(pending);lock.title=label+(pending?" · Saving…":"");lock.setAttribute("aria-label",lock.title);
   lock.setAttribute("aria-pressed",String(value));lock.setAttribute("aria-busy",String(pending));
  }
  if(intent)drawLockIntent(intent.desired,true);
  lock.onclick=()=>queueUSBLock(result.volume,r,drawLockIntent);
  const del=packageActionIcon("trash","Delete package");del.dataset.usbMutation="true";del.dataset.blocked=String(lockState!=="unlocked"||result.metadata.status==="invalid");del.disabled=usbBusy||selectionBusy||del.dataset.blocked==="true"||!usbCache.get(usbKey(result.volume))?.enabled;del.title=locked?"Unlock before deleting":lockState==="unknown"?"Set the package lock state before deleting":"Delete package from USB";
  del.onclick=()=>deleteUSBSelection(result,[r]);
  if(update.state==="available"){const note=el("p","Update available · "+update.version+(update.verified?"":" · Archive not yet inspected"));note.className="package-version";info.append(note);const up=el("button","Update");up.dataset.usbMutation="true";up.dataset.requiresSources="true";up.dataset.blocked=String(result.metadata.status==="invalid");up.disabled=sourceBusy||selectionBusy||usbBusy||up.dataset.blocked==="true"||!usbCache.get(usbKey(result.volume))?.enabled;up.onclick=()=>runUSBUpdates(result,groups.filter(g=>g.repository===match.s.key&&g.packageId===match.p.id));updateSlot.append(up);}
  else if(update.state==="review"){info.append(el("p","Latest release needs manual version review"));}
  const pick=el("input");pick.type="checkbox";pick.checked=usbDeleteSelection.has(SparkUsbLibrary.deleteKey(r));pick.dataset.usbSelection="true";pick.dataset.blocked=String(!SparkUsbLibrary.deletable(r)||result.metadata.status==="invalid");pick.disabled=selectionBusy||usbBusy||pick.dataset.blocked==="true"||!usbCache.get(volumeKey)?.enabled;pick.setAttribute("aria-label","Select "+c.name+" "+c.version+" for deletion");pick.onchange=()=>{const key=SparkUsbLibrary.deleteKey(r);if(pick.checked)usbDeleteSelection.add(key);else usbDeleteSelection.delete(key);renderUSBInventory(result);};
  controls.append(lock,del,pick);card.append(updateSlot,controls);
  out.append(card);
 }
 if(result.metadata.status==="invalid"){out.append(el("p","USB inventory needs review. Existing files are preserved."));}
 usbControls();
}
let logTab=null,logSelection=null,logRaw=false,logViewKey=null,usbLogPage=null;
function closeUSBLogPage(restore=true){
 const page=usbLogPage;if(!page)return;
 usbLogPage=null;page.node.remove();logTab=null;logSelection=null;logRaw=false;
 if(activePage==="usb"){$("usb").hidden=false;updatePageChrome();if(restore){main.scrollTop=page.scroll;animatePage($("usb"),true);const focus=page.focus?.isConnected?page.focus:Array.from($("usb-log-list").querySelectorAll("[data-log-category]")).find(b=>b.dataset.logCategory===page.category);focus?.focus({preventScroll:true});}}
}
function resetLogPage(){closeUSBLogPage(false);logTab=null;logSelection=null;logRaw=false;logViewKey=null;}
function openLogCategory(v,category,selection=null){
 if(activePage!=="usb"||usbTab!=="logs"||usbKey(selectedUSB()||{})!==usbKey(v)||!category)return;
 closeUSBLogPage(false);
 logTab=category;logSelection=selection;logRaw=false;
 const node=el("section");node.className="detail-page log-detail-page";node.dataset.pageTitle=SparkUsbLibrary.labels[category];
 usbLogPage={node,category,volume:usbKey(v),scroll:main.scrollTop,focus:document.activeElement,key:null};
 $("usb").hidden=true;main.append(node);main.scrollTop=0;updatePageChrome();animatePage(node);node.tabIndex=-1;node.focus({preventScroll:true});renderUSBExtras();
}
function openUSBLog(v,e){
 if(usbKey(selectedUSB()||{})!==usbKey(v))return;
 const category=SparkUsbLibrary.logCategory(e.path);if(!category)return;
 selectUSBTab("logs");openLogCategory(v,category,e.path);
}
function logArtwork(category){
 const matches=SparkUsbLibrary.matchLogArtwork(category,sources);
 if(matches.length===1)return artwork(matches[0].p,"tile",matches[0].s.key);
 return artwork({name:SparkUsbLibrary.labels[category]},"tile");
}
function embeddedLogViewer(v,e){
 const panel=el("div");panel.className="embedded-log-viewer";
 const status=el("p",e.path),body=el("pre","Reading log…"),actions=el("div");status.title=e.path;actions.className="actions";
 const raw=el("button",logRaw?"Severity view":"Raw view"),copy=el("button","Copy"),save=el("button","Export file");raw.disabled=copy.disabled=save.disabled=true;
 actions.append(raw,copy,save);panel.append(status,body,actions);
 invoke("read_usb_log",{id:v.id,root:v.root,relative:e.path}).then(content=>{
  if(!panel.isConnected||usbKey(selectedUSB()||{})!==usbKey(v))return;
  const ranges=SparkUsbLibrary.logPageRanges(content);let page=0;
  const paging=el("div"),prev=el("button","Previous"),next=el("button","Next"),jump=el("input"),pageStatus=el("span");paging.className="log-paging";jump.type="number";jump.min="1";jump.max=String(ranges.length);jump.setAttribute("aria-label","Log page number");pageStatus.setAttribute("role","status");
  paging.append(prev,jump,pageStatus,next);if(ranges.length>1)panel.insertBefore(paging,body);
  function draw(resetScroll=true){
   const [start,end]=ranges[page],chunk=content.slice(start,end);body.replaceChildren();
   if(logRaw)body.textContent=chunk;
   else{const frag=document.createDocumentFragment();let offset=start;for(const line of chunk.split(/(?<=\n)/)){const kind=offset===0||content[offset-1]==="\n"?SparkUsbLibrary.severity(line):null;offset+=line.length;if(kind){const span=el("span",line);span.className="log-severity-"+kind;frag.append(span);}else frag.append(document.createTextNode(line));}body.append(frag);}
   prev.disabled=page===0;next.disabled=page===ranges.length-1;jump.value=String(page+1);pageStatus.textContent="of "+ranges.length+" · "+Math.round(end/Math.max(content.length,1)*100)+"% through file";if(resetScroll)body.scrollTop=0;
  }
  function go(value){page=Math.max(0,Math.min(ranges.length-1,value));draw();}
  prev.onclick=()=>go(page-1);next.onclick=()=>go(page+1);jump.onchange=()=>go(Number.isFinite(jump.valueAsNumber)?Math.trunc(jump.valueAsNumber)-1:page);
  draw();raw.disabled=copy.disabled=save.disabled=false;
  raw.onclick=()=>{logRaw=!logRaw;raw.textContent=logRaw?"Severity view":"Raw view";draw(false);};
  copy.onclick=async()=>{try{await invoke("copy_log_text",{text:content});$("status").textContent=e.path+" · Copied";status.textContent=e.path+" · Copied";}catch(err){status.textContent=String(err);}};
  save.onclick=async()=>{save.disabled=true;try{if(await invoke("export_usb_log",{id:v.id,root:v.root,relative:e.path})){$("status").textContent=e.path+" · Exported";status.textContent=e.path+" · Exported";}}catch(err){status.textContent=String(err);}finally{save.disabled=false;}};
 }).catch(err=>{if(panel.isConnected){body.textContent="Could not read log: "+String(err);const retry=el("button","Retry");retry.onclick=()=>{if(usbLogPage)usbLogPage.key=null;renderUSBExtras();};actions.append(retry);}});
 return panel;
}
function renderLogLibrary(v,tree,entries){
 const logs=$("usb-log-list"),tabs=$("usb-log-tabs");tabs.hidden=true;tabs.replaceChildren();
 if(!tree){resetLogPage();logs.replaceChildren(el("p","Connect a USB to view logs."));return;}
 const categories=SparkUsbLibrary.visibleCategories(entries),files=entries.filter(e=>!e.directory&&SparkUsbLibrary.logCategory(e.path));
 if(usbLogPage&&(usbLogPage.volume!==usbKey(v)||!categories.includes(usbLogPage.category)))closeUSBLogPage(true);
 const key=JSON.stringify([usbKey(v),tree.fingerprint,artworkEpoch]);
 if(logViewKey!==key||!logs.childNodes.length){
  logViewKey=key;logs.replaceChildren();
  if(!categories.length)logs.append(el("p","No logs found on this USB."));
  else{
   const header=el("div");header.className="actions";
   if(tree.limited||tree.unreadable?.length)logs.append(el("p","Some directories could not be scanned completely. Exports include detected logs only."));
   header.append(logBundleButton(v,files,"Export all detected logs"));logs.append(header);
   for(const category of categories){
    const items=files.filter(e=>SparkUsbLibrary.logCategory(e.path)===category),groups=SparkUsbLibrary.newestLogGroups(items,category);
    const row=el("button"),info=el("div");row.type="button";row.className="log-library-row";row.dataset.logCategory=category;
    info.append(el("strong",SparkUsbLibrary.labels[category]),el("p",SparkUsbLibrary.logGroupSummary(groups)+" · "+items.length+" log"+(items.length===1?"":"s")));
    row.append(logArtwork(category),info,el("span","›"));row.onclick=()=>openLogCategory(v,category);logs.append(row);
   }
  }
 }
 const page=usbLogPage;if(!page)return;
 const items=files.filter(e=>SparkUsbLibrary.logCategory(e.path)===page.category),groups=SparkUsbLibrary.newestLogGroups(items,page.category);
 if(!items.some(e=>e.path===logSelection))logSelection=groups[0]?.files[0]?.path||null;
 const detailKey=JSON.stringify([usbKey(v),page.category,items.map(e=>[e.path,e.bytes,e.modified]),tree.limited,tree.unreadable,logSelection]);
 if(page.key===detailKey&&page.node.childNodes.length)return;page.key=detailKey;
 const oldSessions=page.node.querySelector(".log-session-list"),sessionScroll=oldSessions?.scrollTop||0;
 const focus=page.node.contains(document.activeElement)?document.activeElement.dataset.logFocus:null;
 page.node.replaceChildren();
 const header=el("div");header.className="log-detail-header";header.append(el("h1",SparkUsbLibrary.labels[page.category]),logBundleButton(v,items,"Export all"));
 page.node.append(header);
 if(tree.limited||tree.unreadable?.length)page.node.append(el("p","Listing incomplete — exports include detected logs only."));
 const layout=el("div"),sessions=el("div"),viewer=el("div");layout.className="log-page-layout";sessions.className="log-session-list";sessions.setAttribute("aria-label","Log sessions");viewer.className="log-page-view";
 for(const group of groups){
  const button=el("button",group.name);button.type="button";button.title=group.files[0]?.path||"";button.dataset.logFocus=group.files[0]?.path||"";button.setAttribute("aria-pressed",String(group.files.some(e=>e.path===logSelection)));
  button.onclick=()=>{logSelection=group.files[0].path;renderUSBExtras();};sessions.append(button);
 }
 const group=groups.find(g=>g.files.some(e=>e.path===logSelection));
 if(group){
  const controls=el("div");controls.className="actions log-file-actions";
  if(group.files.length>1){for(const e of group.files){const button=el("button",e.label||e.path.split("/").at(-1));button.title=e.path;button.dataset.logFocus="file:"+e.path;button.setAttribute("aria-pressed",String(e.path===logSelection));button.onclick=()=>{logSelection=e.path;renderUSBExtras();};controls.append(button);}controls.append(logBundleButton(v,group.files,group.collection?"Export collection ZIP":"Export session ZIP"));}
  viewer.append(controls,embeddedLogViewer(v,group.files.find(e=>e.path===logSelection)));
 }
 layout.append(sessions,viewer);page.node.append(layout);sessions.scrollTop=sessionScroll;
 if(focus){const target=Array.from(page.node.querySelectorAll("[data-log-focus]")).find(b=>b.dataset.logFocus===focus);target?.focus({preventScroll:true});}
}
function logBundleButton(v,entries,label){
 const b=el("button",label),paths=SparkUsbLibrary.diagnosticPaths(entries);
 b.disabled=!paths.length;b.onclick=async()=>{b.disabled=true;try{
  if(await invoke("export_usb_logs",{id:v.id,root:v.root,paths}))$("status").textContent=paths.length+" log file"+(paths.length===1?"":"s")+" exported · Original paths preserved";
 }catch(e){await installResult("Diagnostic export could not complete",String(e));}finally{b.disabled=false;}};
 return b;
}
async function openUSBFolder(v,relative=""){if(usbKey(selectedUSB()||{})!==usbKey(v))return;try{await invoke("open_usb_folder",{id:v.id,root:v.root,relative});}catch(e){$("usb-status").textContent=String(e);}}
function renderUSBExtras(){
 const v=selectedUSB(),key=v?usbKey(v):null,tree=v&&usbCache.get(key)?.tree;
 const contents=$("usb-content-list"),crumb=$("usb-breadcrumb");
 if(key!==usbTreeVolume){usbTreeVolume=key;usbExpanded.clear();usbTreeScroll=0;usbTreeRenderKey=null;}
 if(!tree){usbTreeRenderKey=null;contents.replaceChildren(el("p",v?"Reading USB contents…":"Connect a USB to view contents."));crumb.replaceChildren();renderLogLibrary(v,null,[]);return;}
 const showInternal=$("usb-show-internal").checked,entries=tree.entries.filter(e=>!SparkUsbLibrary.internal(e.path)||showInternal);
 if(activePage==="usb"&&usbTab==="logs")renderLogLibrary(v,tree,entries);
 SparkUsbLibrary.reconcileTreeExpansion(usbExpanded,tree);
 if(activePage!=="usb"||usbTab!=="contents")return;
 const renderKey=JSON.stringify([key,tree.fingerprint,tree.limited,tree.unreadable,showInternal,[...usbExpanded].sort()]);
 if(renderKey===usbTreeRenderKey&&contents.childNodes.length)return;
 const scroll=usbTreeRenderKey===null?usbTreeScroll:main.scrollTop;
 const focused=contents.contains(document.activeElement)?document.activeElement.dataset.treeFocus:null;
 usbTreeRenderKey=renderKey;contents.replaceChildren();crumb.replaceChildren();
 const explorer=el("button","Open in file manager");explorer.onclick=()=>openUSBFolder(v);crumb.append(explorer);
 const rows=SparkUsbLibrary.visibleTreeRows(tree.entries,usbExpanded,showInternal),fragment=document.createDocumentFragment();
 for(const {entry:e,depth} of rows){
  const row=el("div");row.className="usb-tree-row";row.style.setProperty("--tree-indent",Math.min(depth,24)*14+"px");
  const name=el(e.directory?"button":"span");name.className="usb-tree-name";name.title=e.path;
  const glyph=el("span",e.directory?(usbExpanded.has(e.path)?"▾":"▸"):"");glyph.className="usb-tree-chevron";glyph.setAttribute("aria-hidden","true");
  const icon=el("span");icon.className="usb-tree-icon "+(e.directory?"folder":"file");icon.setAttribute("aria-hidden","true");
  const label=el("span",e.path.split("/").at(-1));label.className="usb-tree-label";name.append(glyph,icon,label);row.append(name);
  if(e.directory){name.type="button";name.dataset.treeFocus=e.path;name.setAttribute("aria-expanded",String(usbExpanded.has(e.path)));name.onclick=()=>{if(usbExpanded.has(e.path))usbExpanded.delete(e.path);else usbExpanded.add(e.path);renderUSBExtras();};const open=el("button","Open folder");open.onclick=()=>openUSBFolder(v,e.path);row.append(open);}
  else{const size=el("span",Number.isFinite(e.bytes)?e.bytes.toLocaleString()+" bytes":"");size.className="usb-tree-size";row.append(size);if(SparkUsbLibrary.logCategory(e.path)){const open=el("button","Open log");open.onclick=()=>openUSBLog(v,e);row.append(open);}}
  fragment.append(row);
 }
 contents.append(fragment);
 if(!rows.length)contents.append(el("p","This USB contains no visible files."));
 if(tree.limited)contents.append(el("p","Directory listing reached its scan limit. Some files may not be shown."));
 if(tree.unreadable?.length){const details=el("details");details.append(el("summary","Unavailable paths ("+tree.unreadable.length+")"),...tree.unreadable.slice(0,8192).map(p=>el("p",p)));contents.append(details);}
 main.scrollTop=scroll;if(focused){const target=Array.from(contents.querySelectorAll("[data-tree-focus]")).find(b=>b.dataset.treeFocus===focused);target?.focus({preventScroll:true});}
}
$("usb-show-internal").onchange=renderUSBExtras;
function showCachedUSB(v){
 if(!v){usbDestination=null;usbDeleteSelection.clear();resetLogPage();$("usb-inventory").replaceChildren();$("usb-recovery").replaceChildren();$("usb-recovery").hidden=true;capacity(null);$("usb-status").textContent="No eligible mounted exFAT USB volumes.";renderUSBExtras();return;}
 if(usbDestination?.id!==v.id||usbDestination?.root!==v.root||usbDestination?.capacity!==v.capacity){usbDeleteSelection.clear();resetLogPage();}
 usbDestination={id:v.id,root:v.root,capacity:v.capacity};
 const cache=usbCache.get(usbKey(v));
 capacity(cache?.inventory?.volume||v);
 renderUSBExtras();
 if(cache?.inventory){renderUSBInventory(cache.inventory);renderCachedRecovery(v,cache.recovery||[],!cache.recoveryError,cache.recoveryError);}
 else{$("usb-inventory").replaceChildren();$("usb-recovery").replaceChildren();$("usb-recovery").hidden=true;$("usb-status").textContent="Reading USB packages…";}
}
async function cacheUSB(v,force=false,epoch=usbEpoch){
 const key=usbKey(v),old=usbCache.get(key);
 const tree=await invoke("inspect_usb_tree",{id:v.id,root:v.root});
 if(epoch!==usbEpoch||selectionBusy)return false;
 if(tree.volume&&usbKey(tree.volume)!==key)throw Error("USB identity changed during tree scan");
 // Metadata/tree fingerprints are UI cache hints, never write authorization.
 // Periodically re-inspect bytes even if timestamps are unchanged.
 const now=Date.now(),recent=old?.lastFullScan!==undefined&&now-old.lastFullScan<300000;
 if(!force&&recent&&old?.enabled&&old.inventory&&old.tree?.fingerprint===tree.fingerprint&&old.inventory.volume.free===v.free&&!tree.limited&&!tree.unreadable?.length&&!old.recoveryError){old.tree=tree;return false;}
 const before=SparkUsbLibrary.packageSnapshot(old?.tree),after=SparkUsbLibrary.packageSnapshot(tree);
 const reuse=!force&&recent&&old?.enabled&&old.inventory&&before!==null&&before===after;
 let inventory;
 if(reuse){
  const fresh=await invoke("inspect_usb_metadata",{id:v.id,root:v.root});
  inventory=SparkUsbLibrary.refreshMetadata(old.inventory,fresh.volume,fresh.metadata);
 }else inventory=await invoke("inspect_usb_volume",{id:v.id,root:v.root});
 if(epoch!==usbEpoch||selectionBusy)return false;
 if(usbKey(inventory.volume)!==key)throw Error("USB identity changed during inventory scan");
 let recovery=[],recoveryError=null;
 try{recovery=await invoke("list_usb_recovery",{id:v.id,root:v.root});}catch(e){recoveryError=String(e);}
 if(epoch!==usbEpoch||selectionBusy||!usbVolumes.some(x=>usbKey(x)===key))return false;
 usbCache.set(key,{tree,inventory,recovery,lastFullScan:reuse?old.lastFullScan:now,enabled:!recoveryError&&!recovery.some(r=>r.status!=="Verified complete"),recoveryError});
 return true;
}
async function scanUSB(force,focused){
 usbRefreshRunning=true;usbBusy=force||focused;const epoch=++usbEpoch;usbControls();
 try{
  const next=await invoke("list_usb_volumes");if(selectionBusy||epoch!==usbEpoch){if(force&&!usbLockTask)usbRefreshPending=true;else usbPassivePending=true;return;}usbDiscovered=true;
  const previous=usbDestination;
  const changed=JSON.stringify(next.map(v=>[v.id,v.root,v.label,v.capacity]))!==JSON.stringify(usbVolumes.map(v=>[v.id,v.root,v.label,v.capacity]));
  const live=new Set(next.map(usbKey));for(const key of usbCache.keys())if(!live.has(key))usbCache.delete(key);
  usbVolumes=next;
  const select=$("usb-volume");const match=usbVolumes.findIndex(v=>usbKey(v)===usbKey(previous||{}));
  if(changed||select.options.length!==next.length){select.replaceChildren(...next.map((v,i)=>{const o=el("option",(v.label||"USB")+" · "+v.root);o.value=String(i);return o;}));}
  if(next.length)select.value=String(match>=0?match:0);
  const v=selectedUSB();
  if(!v){showCachedUSB(null);return;}
  const switched=usbKey(v)!==usbKey(previous||{});
  if(force||changed||switched||!usbCache.has(usbKey(v)))showCachedUSB(v);
  for(const volume of focused?[v]:[v,...next.filter(x=>usbKey(x)!==usbKey(v))]){
   try{
    if(selectionBusy||epoch!==usbEpoch){if(force&&!usbLockTask)usbRefreshPending=true;else usbPassivePending=true;break;}
    const updated=await (focused?cacheFocusedUSB(volume,epoch):cacheUSB(volume,force,epoch));
    if(epoch!==usbEpoch||selectionBusy){if(force&&!usbLockTask)usbRefreshPending=true;else usbPassivePending=true;break;}
    if(usbKey(volume)===usbKey(selectedUSB()||{})&&(updated||force||changed||switched))showCachedUSB(volume);
   }catch(e){
    if(selectionBusy||epoch!==usbEpoch){if(force&&!usbLockTask)usbRefreshPending=true;else usbPassivePending=true;break;}
    usbCache.delete(usbKey(volume));
    if(usbKey(volume)===usbKey(selectedUSB()||{})){showCachedUSB(volume);$("usb-status").textContent="USB scan failed: "+String(e);}
   }
  }
 }catch(e){if(selectionBusy||epoch!==usbEpoch){if(force&&!usbLockTask)usbRefreshPending=true;else usbPassivePending=true;return;}usbVolumes=[];usbDestination=null;usbCache.clear();$("usb-volume").replaceChildren();showCachedUSB(null);$("usb-status").textContent="Drive discovery failed: "+String(e);}
 finally{usbRefreshRunning=false;usbBusy=!usbLockTask&&(usbFocusedPending||usbRefreshPending);usbControls();}
}
async function cacheFocusedUSB(v,epoch){
 const key=usbKey(v);
 const inventory=await invoke("inspect_usb_volume",{id:v.id,root:v.root});
 if(epoch!==usbEpoch||selectionBusy)return false;
 if(usbKey(inventory.volume)!==key)throw Error("USB identity changed during inventory scan");
 let recovery=[],recoveryError=null;
 try{recovery=await invoke("list_usb_recovery",{id:v.id,root:v.root});}catch(e){recoveryError=String(e);}
 if(epoch!==usbEpoch||selectionBusy||!usbVolumes.some(x=>usbKey(x)===key))return false;
 // Do not reuse a pre-mutation tree fingerprint; passive polling rebuilds it.
 usbCache.set(key,{tree:null,inventory,recovery,lastFullScan:Date.now(),enabled:!recoveryError&&!recovery.some(r=>r.status!=="Verified complete"),recoveryError});
 return true;
}
function refreshUSB(force=true,focused=false){
 if(focused)usbFocusedPending=true;else if(force)usbRefreshPending=true;else usbPassivePending=true;
 if(selectionBusy||usbLockTask)return Promise.resolve();
 if(usbRefreshTask)return usbRefreshTask;
 usbRefreshTask=(async()=>{
  let first=true;
  try{while(!selectionBusy&&!usbLockTask&&(first||usbFocusedPending||usbRefreshPending||usbPassivePending)){
   first=false;const focus=usbFocusedPending,full=usbRefreshPending;
   usbFocusedPending=false;usbRefreshPending=false;usbPassivePending=false;
   await scanUSB(full||focus,focus);
   // A focused authoritative scan satisfies an already queued full refresh;
   // subsequent passive polling can refresh the tree and other volumes.
  }}finally{usbRefreshTask=null;usbBusy=false;usbControls();}
 })();
 return usbRefreshTask;
}
// IPC success confirms only the exact edited targets, not the entire cached snapshot.
// Keep writes disabled until the authoritative inventory and recovery scan completes.
function applyConfirmedUSBEdit(volume,targets,locked){
 const key=usbKey(volume),cache=usbCache.get(key);
 if(!cache?.inventory)return;
 const matches=row=>targets.some(t=>row.filename===t.filename&&row.package?.sha256===t.package?.sha256);
 cache.enabled=false;
 cache.tree=null;
 const entries=locked===null?cache.inventory.entries.filter(row=>!matches(row)):cache.inventory.entries.map(row=>matches(row)?{...row,association:{...row.association,lock_state:locked?"locked":"unlocked",warning:null}}:row);
 cache.inventory={...cache.inventory,entries};
 if(usbKey(selectedUSB()||{})===key){
  for(const target of targets)if(locked!==false)usbDeleteSelection.delete(SparkUsbLibrary.deleteKey(target));
  renderUSBInventory(cache.inventory);usbControls();
 }
}
async function publishUSBCompletion(v){
 // Keep the transaction busy while inspecting the exact completed destination.
 const key=usbKey(v);usbCache.delete(key);
 try{
  const inventory=await invoke("inspect_usb_volume",{id:v.id,root:v.root});
  if(usbKey(inventory.volume)!==key)throw Error("USB identity changed after installation");
  let recovery=[],recoveryError=null;
  try{recovery=await invoke("list_usb_recovery",{id:v.id,root:v.root});}catch(e){recoveryError=String(e);}
  usbCache.set(key,{inventory,tree:null,recovery,enabled:!recoveryError&&inventory.metadata.status!=="invalid"&&!recovery.some(r=>r.status!=="Verified complete"),recoveryError,lastFullScan:Date.now()});
  if(usbKey(selectedUSB()||{})===key){renderUSBInventory(inventory);usbControls();}
  return true;
 }catch(e){if(usbKey(selectedUSB()||{})===key){showCachedUSB(v);$("usb-status").textContent="Installation verified; inventory refresh pending: "+String(e);}return false;}
}
// Desired lock state is UI-only until the native transaction acknowledges it.
// One writer per app; destructive operations stay blocked until all intents settle.
function usbLockKey(v,row){return JSON.stringify([usbKey(v),row.filename,row.package.sha256]);}
function queueUSBLock(v,row,draw){
 const cache=usbCache.get(usbKey(v));
 if(usbBusy||selectionBusy||usbKey(selectedUSB()||{})!==usbKey(v)||!cache?.enabled||cache.inventory.metadata.status==="invalid")return false;
 const current=cache.inventory.entries.find(x=>x.filename===row.filename&&x.package?.sha256===row.package.sha256);
 if(!current)return false;
 const key=usbLockKey(v,row);
 let intent=usbLockIntents.get(key);
 if(!intent){
  const confirmed=current.association?.lock_state==="locked"?true:current.association?.lock_state==="unlocked"?false:null;
  intent={v,row:current,confirmed,desired:confirmed};
  usbLockIntents.set(key,intent);
 }
 intent.desired=!intent.desired;
 if(intent.desired)usbDeleteSelection.delete(SparkUsbLibrary.deleteKey(current));
 if(!usbLockTask){
  ++usbEpoch; // invalidate any passive snapshot already in flight
  usbLockTask=Promise.resolve().then(drainUSBLocks);
 }
 draw(intent.desired,true);
 $("status").textContent="Saving USB lock changes…";
 usbControls();
 return true;
}
async function drainUSBLocks(){
 let failure=null;
 const affected=new Set();
 try{
  while(usbLockIntents.size){
   const [key,intent]=usbLockIntents.entries().next().value;
   const {v,row}=intent,cache=usbCache.get(usbKey(v));
   affected.add(usbKey(v));
   if(!cache?.enabled)throw Error("USB inventory is no longer available");
   if(intent.desired===intent.confirmed){usbLockIntents.delete(key);continue;}
   const locked=intent.desired;
   await invoke("set_usb_package_lock",{id:v.id,root:v.root,filename:row.filename,sha256:row.package.sha256,locked,confirmed:true});
   intent.confirmed=locked;
   // Preserve the pre-edit package tree for read-only reconciliation; a lock
   // edit changes metadata, never package bytes. Epoch invalidates in-flight scans.
   cache.inventory={...cache.inventory,entries:cache.inventory.entries.map(x=>x.filename===row.filename&&x.package?.sha256===row.package.sha256?{...x,association:{...x.association,lock_state:locked?"locked":"unlocked",warning:null}}:x)};
   if(intent.desired===locked)usbLockIntents.delete(key);
  }
 }catch(e){
  failure=String(e);
  for(const intent of usbLockIntents.values())affected.add(usbKey(intent.v));
  usbLockIntents.clear();
  for(const key of affected){const cache=usbCache.get(key);if(cache)cache.enabled=false;}
 }finally{
  usbLockTask=null;
  const v=selectedUSB(),cache=v&&usbCache.get(usbKey(v));
  if(cache?.inventory)renderUSBInventory(cache.inventory);
  $("status").textContent=failure?"USB lock changes need review: "+failure:"USB lock changes saved";
  usbControls();
  // A successful burst does not depend on a full scan to become interactive.
  // Native mutation checks are still mandatory; reconciliation is passive.
  if(failure)void refreshUSB(true,true);
  else void refreshUSB(false);
 }
}
function finishUSBMutation(completedVolume=null){
 const v=completedVolume||usbDestination||selectedUSB(),cache=v&&usbCache.get(usbKey(v));
 ++usbEpoch;
 if(completedVolume&&cache?.inventory){
  // Confirmed install/delete already published the known result. A delete
  // delta remains gated; a fully inspected install can use its recovery result.
  selectionBusy=false;usbBusy=false;usbControls();
  // Leave the next passive scan to its normal cadence; the install snapshot
  // already includes recovery checks. Delete deltas remain gated until a scan.
  if(cache.enabled)return Promise.resolve();
  return refreshUSB(false);
 }
 if(cache)cache.enabled=false;
 usbBusy=true;usbFocusedPending=true;selectionBusy=false;usbControls();
 return refreshUSB(true,true);
}
$("usb-refresh").onclick=()=>refreshUSB(true);
$("usb-volume").onchange=()=>{if(usbBusy||selectionBusy||usbLockTask)return;const v=selectedUSB();showCachedUSB(v);if(v&&!usbCache.has(usbKey(v)))refreshUSB(true);};
usbControls();
async function pollUSB(){if(usbPolling||usbRefreshRunning||selectionBusy||usbLockTask)return;usbPolling=true;try{await refreshUSB(false);}finally{usbPolling=false;}}
void pollUSB();
void loadCollections();
setInterval(pollUSB,15000);
window.addEventListener("focus",pollUSB);

async function previewUSB(requests){
 const d=makeDialog("Preview USB transfer"),status=el("p","Discovering USB drives…"),select=el("select"),run=el("button","Plan transfer"),out=el("div"),close=el("button","Close");run.disabled=true;close.onclick=()=>d.close();d.append(status,select,run,out,close);d.showModal();
 try{const volumes=await invoke("list_usb_volumes");for(const [i,v] of volumes.entries()){const o=el("option",(v.label||"USB")+" · "+v.root);o.value=String(i);select.append(o);}const retained=volumes.findIndex(v=>v.id===usbDestination?.id&&v.root===usbDestination?.root);if(retained>=0)select.value=String(retained);status.textContent=volumes.length?"Select the destination to preview. No writes are performed.":"No eligible exFAT USB drives.";run.disabled=!volumes.length;
 run.onclick=async()=>{run.disabled=true;select.disabled=true;out.replaceChildren();try{const v=volumes[Number(select.value)];const p=await invoke("preview_usb_transfer",{id:v.id,root:v.root,requests});out.append(el("p","Required: "+p.required_bytes.toLocaleString()+" bytes · Available: "+p.free_bytes.toLocaleString()+" bytes"));for(const s of p.steps){out.append(el("h3",s.id+" · "+s.version),el("p",s.action+" · "+s.filename+(s.lock_new?" · Lock new build":"")));if(s.reason)out.append(el("p",s.reason));for(const f of s.preserve)out.append(el("p","Preserve: "+f));for(const f of s.retire_after_verified_commit)out.append(el("p","Retire only after verified commit: "+f));}for(const b of p.blockers)out.append(el("p","⚠ "+b));const dependencies=el("details");dependencies.open=true;dependencies.append(el("summary","Backend dependency and conflict review"));if(!p.dependencies?.length)dependencies.append(el("p","No declared relations to review in the selected artifacts."));for(const f of p.dependencies||[])dependencies.append(el("p",(f.blocking?"⚠ ":"✓ ")+f.owner+" → "+f.relation+" · "+f.message));out.append(dependencies);const provenance=el("details");provenance.append(el("summary","Resolved source artifacts"));for(const item of p.resolved||[]){provenance.append(el("h3",item.id+" · "+item.version),el("p",item.repository+" · "+item.tag+" · "+item.asset),el("p","Member: "+(item.member||"(archive root)")),el("p","Package SHA-256: "+item.sha256),el("p","Asset SHA-256: "+item.asset_sha256));if(item.bundle)provenance.append(el("p","Verified common archive: "+item.bundle.asset));}out.append(provenance);}catch(e){out.append(el("p",String(e)));}finally{run.disabled=false;select.disabled=false;}};
 }catch(e){status.textContent=String(e);}
}


function confirmUsbInstall(review){
 return new Promise(resolve=>{
  const d=el("dialog");d.className="spark-confirm source-import-review";
  d.append(el("h2",review.resume?"Resume USB installation":"Install packages to USB"),el("p",(review.volume.label||"USB")+" · "+review.volume.root+" · "+review.required_bytes.toLocaleString()+" bytes required"));
  const list=el("div");list.className="manifest-import-list";
  for(const p of review.packages){
   const id=p.package_id||p.packageId;
   const matches=sources.flatMap(s=>s.packages.filter(x=>(x.internalId||x.id)===id));
   list.append(el("p",(matches.length===1?matches[0].name:id||p.filename)+" · "+p.version+(p.locked?" · Locked":"")));
  }
  d.append(list);
  if(review.retirements?.length){const retire=el("div");retire.append(el("h3","Older builds to remove after verification"));for(const p of review.retirements)retire.append(el("p",(p.packageId||p.package_id)+" · "+p.version));d.append(retire);}
  for(const warning of review.warnings)d.append(el("p",warning));
  d.append(el("p","Use a backed-up USB drive for this test build."));
  const actions=el("div");actions.className="actions confirm-actions";
  const cancel=el("button","Cancel"),ok=el("button",review.resume?"Resume installation":"Install to USB");ok.className="primary-action";
  cancel.onclick=()=>d.close("cancel");ok.onclick=()=>d.close("accept");
  actions.append(cancel,ok);d.append(actions);document.body.append(d);
  d.addEventListener("close",()=>{const accepted=d.returnValue==="accept";d.remove();resolve(accepted);},{once:true});
  d.showModal();cancel.focus();
 });
}
async function runUsbInstall(volume,recoveryId){
 showInstallProgress("Revalidating USB destination");
 const pause=el("button","Pause");pause.type="button";$("install-progress").append(pause);
 let finished=false,polling=false;
 pause.onclick=async()=>{pause.disabled=true;try{await invoke("pause_usb_install",{recoveryId});}catch(e){if(!finished){pause.disabled=false;$("status").textContent=String(e);}}};
 const timer=setInterval(async()=>{
  if(finished||polling)return;polling=true;
  try{const s=await invoke("usb_install_status");if(!finished&&s.recovery_id===recoveryId){showInstallProgress(s.phase,s.completed,s.total);$("status").textContent=s.cancel_requested?"Pausing at safe boundary…":s.phase;if(s.cancel_requested)pause.disabled=true;}}
  catch(e){if(!finished)$("status").textContent="Progress unavailable: "+String(e);}
  finally{polling=false;}
 },250);
 try{return await invoke("execute_usb_install",{id:volume.id,root:volume.root,recoveryId,confirmed:true});}
 finally{finished=true;clearInterval(timer);pause.remove();}
}


function renderCachedRecovery(v,rows,enabled,recoveryError){
 const panel=$("usb-recovery");panel.replaceChildren();panel.hidden=true;
 const note=$("usb-mode-note");
 try{
  note.textContent="Only reviewed and confirmed transactions modify USB packages.";
  if(recoveryError)throw Error(recoveryError);
  if(!rows.some(r=>r.status!=="Verified complete"))return;
  panel.hidden=false;panel.append(el("h2","Installation recovery"));
  for(const r of rows){
   const card=el("article");card.className="source-card recovery-card";
   if(r.status==="Verified complete")continue;
   const summary=el("div");summary.append(el("strong",r.status));
   const detail=el("details");detail.append(el("summary","Transaction ID"),el("p",r.recovery_id));summary.append(detail);
   card.append(summary);
   if(["Ready for recovery","Ready for edit recovery","Ready for edit cleanup"].includes(r.status)){
    const button=el("button",r.status==="Ready for edit cleanup"?"Review cleanup":"Review and resume");button.className="primary-action";button.dataset.enabled=String(enabled);
    button.disabled=!enabled||usbBusy||selectionBusy;
    button.onclick=()=>r.status!=="Ready for recovery"?resumeUSBEdit(v,r.recovery_id):resumeFromUSB(v,r.recovery_id);card.append(button);
   }
   panel.append(card);
  }
 }catch(e){
  panel.hidden=false;panel.append(el("h2","Installation recovery"),el("p","Recovery discovery unavailable: "+String(e)));
 }
}
async function resumeUSBEdit(v,name){
 if(usbBusy||selectionBusy||usbLockTask)return;selectionBusy=true;usbControls();
 try{const action=await invoke("recover_usb_edit",{id:v.id,root:v.root,name,confirmed:false});if(!await confirmAction("Recover interrupted USB edit",action+". Only the original approved files are involved.","Recover"))return;
 const message=await invoke("recover_usb_edit",{id:v.id,root:v.root,name,confirmed:true,expectedAction:action});$("status").textContent=message;
 }catch(e){await installResult("Recovery needs review",String(e));}finally{await finishUSBMutation();}
}
async function resumeFromUSB(v,recoveryId){
 if(usbBusy||selectionBusy||sourceBusy||usbLockTask)return;
 selectionBusy=true;updateSelectionToolbar();usbControls();
 let started=false,completedVolume=null;
 try{
  showInstallProgress("Reviewing interrupted installation");
  const review=await invoke("review_usb_recovery",{id:v.id,root:v.root,recoveryId});
  hideInstallProgress();
  if(!await confirmUsbInstall(review))return;
  started=true;
  const result=await runUsbInstall(v,recoveryId);
  hideInstallProgress();if(result==="complete")completedVolume=await publishUSBCompletion(v)?v:null;
  $("status").textContent=result==="complete"?"USB installation verified":"Installation paused";
  if(result!=="complete")await installResult("Installation paused","Recovery remains available in USB Library.");
 }catch(e){
  hideInstallProgress();$("status").textContent="Recovery needs review";
  await installResult("Recovery could not continue",String(e)+(started?" USB contents may have changed. Preserve transaction files.":" No USB files were written."));
 }finally{
  hideInstallProgress();await finishUSBMutation(completedVolume);drawSources();
 }
}
