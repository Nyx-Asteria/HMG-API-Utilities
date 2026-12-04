"use strict";
const $ = id => document.getElementById(id);
const invoke = window.__TAURI__?.core?.invoke;
let state = {schema_version:1,theme:"kia",display_mode:"icons",release_preference:"stable"};
let busy = false, ready = false;
function render(){
  document.documentElement.dataset.theme=state.theme;
  $("theme").value=state.theme; $("view").value=state.display_mode;
  $("hub-view").value=state.display_mode; $("release").value=state.release_preference;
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
function hubTab(collections){$("plugins").setAttribute("aria-pressed",String(!collections));$("collections").setAttribute("aria-pressed",String(collections));$("plugin-empty").hidden=collections;$("collection-empty").hidden=!collections;}
$("plugins").addEventListener("click",()=>hubTab(false));
$("collections").addEventListener("click",()=>hubTab(true));
for(const [id,key] of [["theme","theme"],["view","display_mode"],["hub-view","display_mode"],["release","release_preference"]]) $(id).addEventListener("change",e=>change(key,e.target.value));
(async()=>{render();try{if(!invoke)throw Error("Desktop runtime required");state=await invoke("load_settings");ready=true;$("status").textContent="Ready · no repositories configured";}catch(e){$("status").textContent="Settings unavailable: "+String(e);}render();})();
