"use strict";
const $ = id => document.getElementById(id);
const invoke = window.__TAURI__?.core?.invoke;
let state = {schema_version:1,theme:"kia",display_mode:"icons",release_preference:"stable"};
let busy = false, ready = false;
function render(){
  document.documentElement.dataset.theme=state.theme;
  $("theme").value=state.theme; $("view").value=state.display_mode;
  $("hub-view").value=state.display_mode; $("catalog").dataset.mode=state.display_mode; $("release").value=state.release_preference;
  for(const id of ["theme","view","hub-view","release"]) $(id).disabled=busy||!ready;
}
function navigate(page){
  document.querySelectorAll("nav button").forEach(b=>{if(b.dataset.page===page)b.setAttribute("aria-current","page");else b.removeAttribute("aria-current");});
  document.querySelectorAll("main section").forEach(s=>s.hidden=s.id!==page);
}
async function change(key,value){
  if(!ready||busy)return;
  busy=true; const next={...state,[key]:value}; render();
  try{await invoke("save_settings",{settings:next});state=next;$("status").textContent="Settings saved";}
  catch(e){$("status").textContent="Settings not saved: "+String(e);}
  finally{busy=false;render();}
}
document.querySelectorAll("nav button").forEach(b=>b.addEventListener("click",()=>navigate(b.dataset.page)));
$("open-repos").addEventListener("click",()=>navigate("repos"));
function hubTab(collections){$("packages").setAttribute("aria-pressed",String(!collections));$("collections").setAttribute("aria-pressed",String(collections));$("package-empty").hidden=collections;$("collection-empty").hidden=!collections; drawCatalog();}
$("packages").addEventListener("click",()=>hubTab(false));
$("collections").addEventListener("click",()=>hubTab(true));
for(const [id,key] of [["theme","theme"],["view","display_mode"],["hub-view","display_mode"],["release","release_preference"]]) $(id).addEventListener("change",e=>change(key,e.target.value));
(async()=>{render();try{if(!invoke)throw Error("Desktop runtime required");state=await invoke("load_settings");ready=true;$("status").textContent="Ready · no repositories configured";}catch(e){$("status").textContent="Settings unavailable: "+String(e);}render();})();

let sources=[], sourceBusy=false, sourceReady=false;
const selected=new Set();
function el(tag,text){const e=document.createElement(tag);if(text!==undefined)e.textContent=text;return e;}
function artwork(p,kind){
 const box=el("div");box.className="artwork art-"+kind;
 if(kind==="icon"){box.append(el("span",Array.from((p.name||"").trim())[0]?.toUpperCase()||"?"));}
 else {const heading=el("strong",p.name||"Unnamed package");box.append(heading);if(kind==="preview"){const letter=artwork(p,"icon");box.prepend(letter);box.append(el("span",p.description||"No description provided."));}}
 return box;
}
function drawCatalog(){
 const root=$("catalog");root.replaceChildren();
 const collection=$("collections").getAttribute("aria-pressed")==="true";
 root.hidden=collection;
 const packages=sources.filter(s=>s.enabled).flatMap(s=>s.packages.map(p=>({s,p})));
 $("package-empty").hidden=collection||packages.length>0;
 if(collection)return;
 for(const {s,p} of packages){
  const k=s.key+"/"+p.id,card=el("article"),title=el("button",p.name),check=el("input");
  card.className="package-card";check.type="checkbox";check.checked=selected.has(k);check.setAttribute("aria-label","Select "+p.name);
  check.onchange=()=>check.checked?selected.add(k):selected.delete(k);
  title.onclick=()=>{const d=el("dialog"),h=el("h2",p.name),close=el("button","Close");close.onclick=()=>d.close();d.append(h,artwork(p,"preview"),el("p",p.description||"No description supplied"),el("p","Source: "+s.key),el("p","Release discovery not implemented yet."),close);d.addEventListener("close",()=>d.remove());document.body.append(d);d.showModal();};
  const visuals=el("div");visuals.className="package-art";
 for(const kind of ["icon","tile","preview"])visuals.append(artwork(p,kind));
 const info=el("div");info.className="package-info";info.append(title,el("p",p.author||"Unknown author"),el("p",s.warning||p.description||""));
 card.append(check,visuals,info);root.append(card);
 }
}
function drawSources(){
 const root=$("source-list");root.replaceChildren();
 if(!sources.length)root.append(el("p","No sources configured."));
 for(const s of sources){
  const row=el("article");row.className="source-card";
  row.append(el("h2",s.name),el("p",s.key+" · "+s.packages.length+" packages · "+(s.publisher_manifest?"Publisher manifest":"Generated metadata")+(s.enabled?"":" · Disabled")));
  if(s.warning)row.append(el("p",s.warning));
  const buttons=el("div");buttons.className="actions";
  for(const [label,command,params] of [["Refresh","refresh_source",{key:s.key}],[s.enabled?"Disable":"Enable","change_source",{key:s.key,action:s.enabled?"disable":"enable"}],["Remove","change_source",{key:s.key,action:"remove"}]]){
   const b=el("button",label);b.disabled=sourceBusy;b.onclick=()=>sourceAction(command,params);buttons.append(b);
  }row.append(buttons);root.append(row);
 }
 $("add-source").disabled=sourceBusy||!sourceReady;$("refresh-all").disabled=sourceBusy||!sourceReady||!sources.length;drawCatalog();
}
async function sourceAction(command,params){
 if(sourceBusy||!sourceReady)return;sourceBusy=true;drawSources();$("source-status").textContent="Working…";
 try{sources=await invoke(command,params);$("source-status").textContent="Sources updated";if(command==="add_source")$("source-url").value="";}
 catch(e){$("source-status").textContent=String(e);}
 finally{sourceBusy=false;drawSources();}
}
$("source-form").addEventListener("submit",e=>{e.preventDefault();sourceAction("add_source",{url:$("source-url").value});});
$("refresh-all").onclick=async()=>{if(sourceBusy||!sourceReady)return;sourceBusy=true;drawSources();try{for(const s of [...sources])sources=await invoke("refresh_source",{key:s.key});$("source-status").textContent="Refresh complete";}catch(e){$("source-status").textContent=String(e);}finally{sourceBusy=false;drawSources();}};
(async()=>{drawSources();try{sources=await invoke("list_sources");sourceReady=true;}catch(e){$("source-status").textContent="Sources unavailable: "+String(e);}drawSources();})();
