use serde::{Deserialize, Serialize};
use std::{collections::HashSet, fs, io::Write, path::{Path,PathBuf}, sync::Mutex, time::Duration};
use reqwest::{Client, StatusCode, Url};
use crate::relations::Relation;

pub struct SourceStore(pub Mutex<PathBuf>);
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all="camelCase")]
struct Package {
    id: String, name: String,
    #[serde(default)] author: Option<String>,
    #[serde(default, skip_serializing_if="Option::is_none")] fork_by: Option<String>,
    #[serde(default, skip_serializing_if="Option::is_none")] upstream_repository: Option<String>,
    #[serde(default, skip_serializing_if="Option::is_none")] internal_id: Option<String>,
    #[serde(default, skip_serializing_if="Vec::is_empty")] requires: Vec<Relation>,
    #[serde(default, skip_serializing_if="Vec::is_empty")] conflicts: Vec<Relation>,
    #[serde(default, skip_serializing_if="Vec::is_empty")] replaces: Vec<String>,
    #[serde(default)] description: Option<String>,
    #[serde(default, skip_serializing_if="Option::is_none")] long_description: Option<String>,
    #[serde(default, skip_serializing_if="Option::is_none")] preferred_artwork: Option<String>,
    #[serde(default)] icon: Option<String>,
    #[serde(default)] tile: Option<String>,
    #[serde(flatten)] previews: NumberedPreviews,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct NumberedPreviews {
    #[serde(default,skip_serializing_if="Option::is_none")] preview_0: Option<String>,
    #[serde(default,skip_serializing_if="Option::is_none")] preview_1: Option<String>,
    #[serde(default,skip_serializing_if="Option::is_none")] preview_2: Option<String>,
    #[serde(default,skip_serializing_if="Option::is_none")] preview_3: Option<String>,
    #[serde(default,skip_serializing_if="Option::is_none")] preview_4: Option<String>,
    #[serde(default,skip_serializing_if="Option::is_none")] preview_5: Option<String>,
    #[serde(default,skip_serializing_if="Option::is_none")] preview_6: Option<String>,
    #[serde(default,skip_serializing_if="Option::is_none")] preview_7: Option<String>,
    #[serde(default,skip_serializing_if="Option::is_none")] preview_8: Option<String>,
    #[serde(default,skip_serializing_if="Option::is_none")] preview_9: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all="camelCase")]
struct Manifest {
    schema_version: u32,
    #[serde(default, skip_serializing_if="Option::is_none")] repository: Option<String>,
    #[serde(default)] author: Option<String>,
    packages: Vec<Package>,
    #[serde(default)] distribution: Vec<serde_json::Value>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Source {
    key: String, name: String, enabled: bool, publisher_manifest: bool,
    #[serde(alias="plugins")]
    packages: Vec<Package>, distribution: Vec<serde_json::Value>,
    warning: Option<String>,
    #[serde(default)] imported_snapshot: bool,
    #[serde(default,skip_serializing_if="Option::is_none")] manifest_origin: Option<String>,
    #[serde(default)] discovery: Option<Discovery>,
    #[serde(default)] preferences: std::collections::BTreeMap<String,String>,
    #[serde(default)] commit_resolution: Option<CommitResolution>,
    #[serde(default)] package_commit_resolutions: std::collections::BTreeMap<String,CommitResolution>,
    #[serde(default)] default_branch: Option<String>,
    #[serde(default)] pushed_at: Option<String>,
    #[serde(default)] inspections: std::collections::BTreeMap<String,CachedInspection>,
}
#[derive(Default, Serialize, Deserialize)]
struct State { sources: Vec<Source> }
fn read(path: &Path) -> Result<State,String> {
    match fs::read(path) {
        Ok(b)=>serde_json::from_slice(&b).map_err(|e|e.to_string()),
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(State::default()),
        Err(e)=>Err(e.to_string()),
    }
}
fn save(path:&Path,state:&State)->Result<(),String>{
    let dir=path.parent().ok_or("Missing config directory")?;
    fs::create_dir_all(dir).map_err(|e|e.to_string())?;
    let mut f=tempfile::NamedTempFile::new_in(dir).map_err(|e|e.to_string())?;
    f.write_all(&serde_json::to_vec_pretty(state).map_err(|e|e.to_string())?).and_then(|_|f.as_file().sync_all()).map_err(|e|e.to_string())?;
    f.persist(path).map_err(|e|e.to_string())?; Ok(())
}
pub(crate) fn key(input:&str)->Result<String,String>{
    let url=Url::parse(input.trim()).map_err(|_|"Enter a valid HTTPS GitHub repository URL")?;
    if url.scheme()!="https" || url.host_str()!=Some("github.com") || url.port().is_some() || !url.username().is_empty() || url.password().is_some() || url.query().is_some() || url.fragment().is_some() {return Err("Use a plain https://github.com/owner/repository URL".into())}
    let parts:Vec<_>=url.path().trim_end_matches('/').trim_start_matches('/').split('/').collect();
    if parts.len()!=2 || parts.iter().any(|s|s.is_empty() || *s=="." || *s==".." || !s.bytes().all(|b|b.is_ascii_alphanumeric() || b"._-".contains(&b))) {return Err("Expected GitHub owner and repository".into())}
    let repo=parts[1].strip_suffix(".git").unwrap_or(parts[1]);
    if repo.is_empty(){return Err("Missing repository name".into())}
    Ok(format!("{}/{}",parts[0],repo).to_ascii_lowercase())
}
fn normalize_artwork(raw:&mut serde_json::Value){
    if let Some(repos)=raw.get_mut("repositories").and_then(|v|v.as_array_mut()){for repo in repos{normalize_artwork(repo);}}
    if let Some(packages)=raw.get_mut("packages").and_then(|v|v.as_array_mut()){
        for p in packages{
            let Some(obj)=p.as_object_mut()else{continue};
            let artwork=obj.get("artwork").and_then(|v|v.as_object()).cloned().unwrap_or_default();
            for kind in ["icon","tile"]{if !obj.contains_key(kind){if let Some(v)=artwork.get(kind){obj.insert(kind.into(),v.clone());}}}
            // The numbered fields are the only screenshot representation.
            // Empty fields are omitted; missing slots never renumber later slots.
            obj.remove("previews");
            for i in 0..10{
                let key=format!("preview_{i}");
                let value=obj.get(&key).or_else(||artwork.get(&key)).cloned();
                if let Some(path)=value.as_ref().and_then(|v|v.as_str()).map(str::trim).filter(|s|!s.is_empty()){
                    obj.insert(key,serde_json::Value::String(path.into()));
                }else{obj.remove(&key);}
            }
        }
    }
}
fn parse_manifest(bytes:&[u8])->Result<Manifest,String>{
    let mut raw:serde_json::Value=serde_json::from_slice(bytes).map_err(|e|format!("Invalid Spark-Manifest.json: {e}"))?;
    normalize_artwork(&mut raw);
    let m:Manifest=serde_json::from_value(raw).map_err(|e|format!("Invalid Spark-Manifest.json: {e}"))?;
    if m.schema_version!=1 || m.packages.is_empty() || m.packages.len()>256 {return Err("Unsupported manifest schema or package count".into())}
    let mut ids=HashSet::new();
    for p in &m.packages {
        if p.requires.len()>256||p.conflicts.len()>256||!p.requires.iter().chain(&p.conflicts).all(Relation::validate){return Err(format!("Invalid dependency or conflict declaration for {}",p.id))}
        if p.replaces.len()>256||p.replaces.iter().any(|id|!Relation::Text(id.clone()).validate()||id.chars().any(char::is_whitespace)){return Err("Invalid replacement identity".into())}
        if let Some(id)=&p.internal_id{if !Relation::Text(id.clone()).validate()||id.chars().any(char::is_whitespace){return Err("Invalid internal package identity".into())}}
        if let Some(url)=&p.upstream_repository{key(url)?;}
        if p.id.is_empty() || p.id.len()>128 || !p.id.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-".contains(&b)) || p.name.trim().is_empty() || !ids.insert(p.id.to_ascii_lowercase()) {return Err("Invalid or duplicate package identifier/name".into())}
    }
    Ok(m)
}
async fn body(mut response:reqwest::Response)->Result<Vec<u8>,String>{
    const LIMIT:usize=2*1024*1024;
    let mut out=Vec::new();
    while let Some(chunk)=response.chunk().await.map_err(|e|e.to_string())?{
        if out.len()+chunk.len()>LIMIT{return Err("GitHub metadata exceeds size limit".into())}
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}
fn status_error(s:StatusCode)->String{
    match s.as_u16(){404=>"Repository unavailable or private".into(),403|429=>"GitHub access denied or API rate limited".into(),_=>format!("GitHub returned HTTP {s}")}
}
#[derive(Deserialize)]
struct Repo { full_name:String, name:String, description:Option<String>, owner:Owner, default_branch:String, #[serde(default)] pushed_at:Option<String>, #[serde(default)] fork:bool, #[serde(default)] parent:Option<ParentRepo> }
#[derive(Deserialize)]
struct ParentRepo{full_name:String}
#[derive(Deserialize)]
struct Owner { login:String }
async fn discover(k:&str)->Result<Source,String>{
    let c=Client::builder().user_agent("SPARK-desktop/0.1").timeout(Duration::from_secs(25)).redirect(reqwest::redirect::Policy::none()).build().map_err(|e|e.to_string())?;
    let r=c.get(format!("https://api.github.com/repos/{k}")).send().await.map_err(|e|format!("Network failure: {e}"))?;
    if !r.status().is_success(){return Err(status_error(r.status()))}
    let meta:Repo=serde_json::from_slice(&body(r).await?).map_err(|e|format!("Invalid repository metadata: {e}"))?;
    if meta.full_name.to_ascii_lowercase()!=k{return Err("Repository identity changed; add its current URL".into())}
    let r=c.get(format!("https://api.github.com/repos/{k}/contents/Spark-Manifest.json")).header("Accept","application/vnd.github.raw+json").send().await.map_err(|e|format!("Network failure: {e}"))?;
    let mut source=Source{key:k.into(),name:meta.name.clone(),enabled:true,publisher_manifest:false,packages:vec![],distribution:vec![],warning:None,imported_snapshot:false,manifest_origin:None,discovery:None,preferences:Default::default(),commit_resolution:None,package_commit_resolutions:Default::default(),default_branch:None,pushed_at:None,inspections:Default::default()};
    source.default_branch=Some(meta.default_branch.clone());source.pushed_at=meta.pushed_at.clone();
    if r.status()==StatusCode::NOT_FOUND{
        source.packages.push(Package{id:meta.name.to_ascii_lowercase(),name:meta.name,author:None,fork_by:if meta.fork{Some(meta.owner.login.clone())}else{None},upstream_repository:meta.parent.as_ref().map(|p|format!("https://github.com/{}",p.full_name)),internal_id:None,requires:vec![],conflicts:vec![],replaces:vec![],description:meta.description,long_description:None,preferred_artwork:None,icon:None,tile:None,previews:NumberedPreviews::default()});
    }else{
        if !r.status().is_success(){return Err(status_error(r.status()))}
        let m=parse_manifest(&body(r).await?)?;
        if let Some(url)=&m.repository {if key(url)?!=k{return Err("Publisher manifest repository mismatch".into())}}
        source.publisher_manifest=true; source.distribution=m.distribution;
        source.packages=m.packages.into_iter().map(|mut p|{if p.author.is_none(){p.author=m.author.clone();}if p.description.is_none(){p.description=meta.description.clone();}p}).collect();
    }
    source.discovery=Some(inspect_releases(&c,k,&source).await);
    Ok(source)
}
#[tauri::command]
pub fn list_sources(store:tauri::State<'_,SourceStore>)->Result<Vec<Source>,String>{
    Ok(read(&store.0.lock().map_err(|e|e.to_string())?)?.sources)
}
#[tauri::command]
pub async fn add_source(store:tauri::State<'_,SourceStore>,url:String)->Result<Vec<Source>,String>{
    let k=key(&url)?;
    {let p=store.0.lock().map_err(|e|e.to_string())?;if read(&p)?.sources.iter().any(|s|s.key==k){return Err("Repository already added".into())}}
    let mut source=discover(&k).await?;
    auto_inspect_latest(&mut source).await;
    let p=store.0.lock().map_err(|e|e.to_string())?;
    let mut state=read(&p)?;
    if state.sources.iter().any(|s|s.key==k){return Err("Repository already added".into())}
    state.sources.push(source);save(&p,&state)?;Ok(state.sources)
}
#[tauri::command]
pub async fn refresh_source(store:tauri::State<'_,SourceStore>,key:String,metadata_only:Option<bool>)->Result<Vec<Source>,String>{
    let k=self::key(&format!("https://github.com/{key}"))?;
    let old={
        let p=store.0.lock().map_err(|e|e.to_string())?;
        read(&p)?.sources.into_iter().find(|s|s.key==k).ok_or("Repository no longer configured")?
    };
    let next=match discover(&k).await{
        Err(e)=>{
            let mut s=old.clone();let message=format!("Cached metadata — {e}");
            s.warning=Some(message.clone());
            if let Some(d)=&mut s.discovery{d.status="release_error".into();d.message=message;}
            s.commit_resolution=None;s.package_commit_resolutions.clear();s
        },
        Ok(mut fresh)=>{
            if fresh.discovery.as_ref().is_some_and(|d|d.status=="release_error"){
                let mut s=old.clone();let message=fresh.discovery.as_ref().unwrap().message.clone();
                s.warning=Some(format!("{message} — cached metadata retained"));
                if let Some(d)=&mut s.discovery{d.status="release_error".into();d.message=message;}
                s.commit_resolution=None;s.package_commit_resolutions.clear();s
            }else{
                if old.imported_snapshot{
                    let discovery=inspect_releases_cached(&fresh,&old);
                    let branch=fresh.default_branch.clone();let pushed=fresh.pushed_at.clone();fresh=old.clone();fresh.default_branch=branch;fresh.pushed_at=pushed;fresh.discovery=Some(discovery);
                    fresh.warning=None;
                }
                restore_refresh_cache(&mut fresh,&old);
                if !metadata_only.unwrap_or(false){auto_inspect_latest(&mut fresh).await;}
                // Generated package IDs can temporarily disappear when a release
                // changes and needs reinspection. Keep their preferences until
                // they can be rediscovered; only declared lists are authoritative.
                if fresh.publisher_manifest||fresh.imported_snapshot{
                    fresh.preferences.retain(|id,_|fresh.packages.iter().any(|p|&p.id==id));
                }
                fresh
            }
        }
    };
    let p=store.0.lock().map_err(|e|e.to_string())?;let mut state=read(&p)?;
    let existing=state.sources.iter_mut().find(|s|s.key==k).ok_or("Repository no longer configured")?;
    if serde_json::to_vec(existing).map_err(|e|e.to_string())?!=serde_json::to_vec(&old).map_err(|e|e.to_string())?{return Err("Repository changed during refresh; retry".into())}
    *existing=next;
    save(&p,&state)?;Ok(state.sources)
}
#[tauri::command]
pub fn change_source(store:tauri::State<'_,SourceStore>,key:String,action:String)->Result<Vec<Source>,String>{
    let p=store.0.lock().map_err(|e|e.to_string())?;let mut state=read(&p)?;
    let i=state.sources.iter().position(|s|s.key==key).ok_or("Unknown repository")?;
    match action.as_str(){"remove"=>{state.sources.remove(i);},"enable"=>state.sources[i].enabled=true,"disable"=>state.sources[i].enabled=false,_=>return Err("Unknown action".into())}
    save(&p,&state)?;Ok(state.sources)
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn urls(){assert_eq!(key("https://github.com/Nyx-Asteria/SPARK.git").unwrap(),"nyx-asteria/spark");for bad in ["http://github.com/a/b","https://github.com.evil/a/b","https://github.com/a/b/releases","https://x@github.com/a/b","https://github.com/a/b?x=1"]{assert!(key(bad).is_err())}}
    #[test]fn manifests(){assert!(parse_manifest(br#"{"schemaVersion":1,"packages":[{"id":"a","name":"A"},{"id":"b","name":"B"}]}"#).is_ok());assert!(parse_manifest(br#"{"schemaVersion":1,"packages":[{"id":"a","name":"A"},{"id":"A","name":"B"}]}"#).is_err());assert!(parse_manifest(br#"{"schemaVersion":2,"packages":[{"id":"a","name":"A"}]}"#).is_err());}
    #[test]fn corrupt_state(){let d=tempfile::tempdir().unwrap();let p=d.path().join("sources.json");fs::write(&p,b"bad").unwrap();assert!(read(&p).is_err());}
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all="camelCase")]
struct Aggregate { schema_version:u32, kind:String, repositories:Vec<Manifest> }
fn manifest_for(s:&Source)->Manifest {
    Manifest{schema_version:1, repository:Some(format!("https://github.com/{}",s.key)),
        author:None, packages:s.packages.clone(), distribution:s.distribution.clone()}
}
fn decode_import(bytes:&[u8])->Result<Vec<Source>,String>{
    if bytes.len()>2*1024*1024{return Err("Manifest exceeds 2 MiB".into())}
    let mut raw:serde_json::Value=serde_json::from_slice(bytes).map_err(|e|e.to_string())?;
    normalize_artwork(&mut raw);
    let manifests=if raw.get("kind").is_some(){
        let a:Aggregate=serde_json::from_value(raw).map_err(|e|e.to_string())?;
        if a.schema_version!=1||a.kind!="spark-repositories"||a.repositories.is_empty()||a.repositories.len()>256{return Err("Unsupported aggregate manifest".into())}
        a.repositories
    }else{vec![serde_json::from_value(raw).map_err(|e|e.to_string())?]};
    let mut seen=HashSet::new();let mut out=Vec::new();
    for m in manifests{
        let m=parse_manifest(&serde_json::to_vec(&m).map_err(|e|e.to_string())?)?;
        let k=key(m.repository.as_deref().ok_or("Imported manifest requires a repository URL")?)?;
        if !seen.insert(k.clone()){return Err("Duplicate repository in manifest".into())}
        let (owner,name)=k.split_once('/').ok_or("Invalid repository")?;
        let name=name.to_owned();let _owner=owner.to_owned();
        let packages=m.packages.into_iter().map(|mut p|{if p.author.is_none(){p.author=m.author.clone()}p}).collect();
        out.push(Source{key:k,name,enabled:false,publisher_manifest:false,packages,distribution:m.distribution,warning:Some("Imported metadata — not verified against repository".into()),imported_snapshot:true,manifest_origin:None,discovery:None,preferences:Default::default(),commit_resolution:None,package_commit_resolutions:Default::default(),default_branch:None,pushed_at:None,inspections:Default::default()});
    }
    Ok(out)
}
#[tauri::command]
pub fn export_manifest_data(store:tauri::State<'_,SourceStore>,key:Option<String>)->Result<String,String>{
    let p=store.0.lock().map_err(|e|e.to_string())?;let state=read(&p)?;
    if let Some(k)=key{
        let s=state.sources.iter().find(|s|s.key==k).ok_or("Unknown repository")?;
        serde_json::to_string_pretty(&manifest_for(s)).map_err(|e|e.to_string())
    }else{
        if state.sources.is_empty(){return Err("No repositories to export".into())}
        serde_json::to_string_pretty(&Aggregate{schema_version:1,kind:"spark-repositories".into(),repositories:state.sources.iter().map(manifest_for).collect()}).map_err(|e|e.to_string())
    }
}
#[tauri::command]
pub async fn save_manifest_file(data:String)->Result<bool,String>{
    let incoming=decode_import(data.as_bytes())?;
    for source in &incoming {
        let (_,issues)=distribution_rules(source);
        if !issues.is_empty(){return Err(issues.join("; "))}
    }
    let aggregate=serde_json::from_str::<serde_json::Value>(&data).map_err(|e|e.to_string())?.get("kind").is_some();
    tauri::async_runtime::spawn_blocking(move||{
        let Some(path)=rfd::FileDialog::new().add_filter("JSON manifest",&["json"]).set_file_name(if aggregate{"Spark-Repositories.json"}else{"Spark-Manifest.json"}).save_file() else{return Ok(false)};
        let dir=path.parent().ok_or("Missing destination directory")?;
        let mut f=tempfile::NamedTempFile::new_in(dir).map_err(|e|e.to_string())?;
        f.write_all(data.as_bytes()).and_then(|_|f.write_all(b"\n")).and_then(|_|f.as_file().sync_all()).map_err(|e|e.to_string())?;
        f.persist(&path).map_err(|e|e.to_string())?;Ok(true)
    }).await.map_err(|e|e.to_string())?
}
#[tauri::command]
pub async fn open_manifest_file()->Result<Option<String>,String>{
    tauri::async_runtime::spawn_blocking(||{
        use std::io::Read;
        let Some(path)=rfd::FileDialog::new().add_filter("JSON manifest",&["json"]).pick_file() else{return Ok(None)};
        let f=fs::File::open(path).map_err(|e|e.to_string())?;let mut b=Vec::new();
        f.take(2*1024*1024+1).read_to_end(&mut b).map_err(|e|e.to_string())?;
        decode_import(&b)?;
        Ok(Some(String::from_utf8(b).map_err(|e|e.to_string())?))
    }).await.map_err(|e|e.to_string())?
}
#[tauri::command]
pub async fn fetch_manifest_url(url:String)->Result<String,String>{
    let u=manifest_url(canonical_community_origin(url.trim()))?;
    let c=Client::builder().user_agent("SPARK-desktop/0.1").timeout(Duration::from_secs(25)).redirect(reqwest::redirect::Policy::none()).build().map_err(|e|e.to_string())?;
    let r=c.get(u).send().await.map_err(|e|e.to_string())?;
    if !r.status().is_success(){return Err(format!("Manifest request returned HTTP {}",r.status()))}
    let b=body(r).await?;decode_import(&b)?;String::from_utf8(b).map_err(|e|e.to_string())
}
fn manifest_url(url:&str)->Result<Url,String>{
 let u=Url::parse(url.trim()).map_err(|e|e.to_string())?;
 if u.scheme()!="https" || u.host_str().is_none() || !u.username().is_empty() || u.password().is_some() || u.port().is_some() || u.fragment().is_some(){return Err("Enter a direct HTTPS manifest URL".into())}
 Ok(u)
}
const COMMUNITY_MANIFEST:&str="https://raw.githubusercontent.com/Nyx-Asteria/Spark-Desktop/Custom-Manifests/Spark-Repositories.json";
const LEGACY_COMMUNITY_MANIFEST:&str="https://raw.githubusercontent.com/Nyx-Asteria/HMG-API-Utilities/Custom-Manifests/Spark-Repositories.json";
// Only migrate our exact former catalog URL; other user-provided origins are untouched.
fn canonical_community_origin(url:&str)->&str{if url==LEGACY_COMMUNITY_MANIFEST{COMMUNITY_MANIFEST}else{url}}
#[tauri::command]
pub fn preview_manifest(data:String)->Result<Vec<Source>,String>{decode_import(data.as_bytes())}
#[tauri::command]
pub fn import_manifest(store:tauri::State<'_,SourceStore>,data:String,origin:Option<String>)->Result<Vec<Source>,String>{
    let mut incoming=decode_import(data.as_bytes())?;
    let origin=origin.as_deref().map(|u|manifest_url(canonical_community_origin(u.trim()))).transpose()?.map(|u|u.to_string());
    for s in &mut incoming{
     let (_,issues)=distribution_rules(s);
     if !issues.is_empty(){return Err(issues.join("; "))}
     s.manifest_origin=origin.clone();
    }
    let p=store.0.lock().map_err(|e|e.to_string())?;let mut state=read(&p)?;
    for s in incoming{if !state.sources.iter().any(|old|old.key==s.key){state.sources.push(s)}}
    save(&p,&state)?;Ok(state.sources)
}
// Explicitly opt in to refresh an existing imported snapshot from its saved
// URL. Locally edited sources have no origin and cannot be replaced here.
// Never add/remove repositories or change enable state during refresh.
fn merge_linked_manifest(old:&Source,mut fresh:Source)->Result<Source,String>{
 if !old.imported_snapshot||old.manifest_origin.is_none()||old.key!=fresh.key{return Err("Manifest origin or repository identity mismatch".into())}
 let (_,issues)=distribution_rules(&fresh);
 if !issues.is_empty(){return Err(issues.join("; "))}
 fresh.enabled=old.enabled;fresh.name=old.name.clone();fresh.manifest_origin=old.manifest_origin.as_deref().map(|u|canonical_community_origin(u).to_string());
 fresh.default_branch=old.default_branch.clone();fresh.pushed_at=old.pushed_at.clone();
 fresh.preferences=old.preferences.clone();fresh.preferences.retain(|id,_|fresh.packages.iter().any(|p|&p.id==id));
 fresh.discovery=old.discovery.as_ref().map(|d|{
  let mut next=classify(&fresh,d.releases.clone());
  if d.status=="release_error"{next.status=d.status.clone();next.message=d.message.clone();}
  next
 });
 retain_matching_inspections(&mut fresh,old);
 fresh.warning=None;
 Ok(fresh)
}
#[tauri::command]
pub async fn refresh_linked_manifest(store:tauri::State<'_,SourceStore>,key:String)->Result<Vec<Source>,String>{
 let old={
  let p=store.0.lock().map_err(|e|e.to_string())?;
  read(&p)?.sources.into_iter().find(|s|s.key==key).ok_or("Unknown repository")?
 };
 let url=old.manifest_origin.clone().ok_or("No linked manifest URL; local metadata is preserved")?;
 let data=fetch_manifest_url(url).await?;
 let fresh=decode_import(data.as_bytes())?.into_iter().find(|s|s.key==key).ok_or("Repository missing from linked manifest; existing source preserved")?;
 let next=merge_linked_manifest(&old,fresh)?;
 let p=store.0.lock().map_err(|e|e.to_string())?;let mut state=read(&p)?;
 let current=state.sources.iter_mut().find(|s|s.key==key).ok_or("Repository no longer configured")?;
 if serde_json::to_vec(current).map_err(|e|e.to_string())?!=serde_json::to_vec(&old).map_err(|e|e.to_string())?{return Err("Repository changed during manifest refresh; retry".into())}
 *current=next;save(&p,&state)?;Ok(state.sources)
}
// Opt-in migration for pre-link imports: only attach the community origin
// when the stored manifest is exactly equivalent to the current catalog entry.
// Local corrections and publisher manifests remain independent.
#[tauri::command]
pub async fn link_community_snapshots(store:tauri::State<'_,SourceStore>)->Result<Vec<Source>,String>{
 let data=fetch_manifest_url(COMMUNITY_MANIFEST.into()).await?;
 let incoming=decode_import(data.as_bytes())?;
 let p=store.0.lock().map_err(|e|e.to_string())?;let mut state=read(&p)?;
 for old in &mut state.sources{
  if !old.imported_snapshot||old.manifest_origin.is_some()||old.warning.as_deref()==Some("Local manifest overrides applied"){continue}
  if let Some(new)=incoming.iter().find(|s|s.key==old.key){
   if serde_json::to_value(manifest_for(old)).map_err(|e|e.to_string())?==serde_json::to_value(manifest_for(new)).map_err(|e|e.to_string())?{
    old.manifest_origin=Some(COMMUNITY_MANIFEST.into());
   }
  }
 }
 save(&p,&state)?;Ok(state.sources)
}
#[derive(Serialize)]
pub(crate) struct CommunityMigration{key:String,name:String,identical:bool,local_override:bool,changes:Vec<String>,expected:String,proposed:String}
fn manifest_token(s:&Source)->Result<String,String>{
 use sha2::{Digest,Sha256};
 Ok(format!("{:x}",Sha256::digest(serde_json::to_vec(&manifest_for(s)).map_err(|e|e.to_string())?)))
}
fn migration_preview(old:&Source,new:&Source)->Result<Option<CommunityMigration>,String>{
 if !old.imported_snapshot||old.publisher_manifest||old.manifest_origin.is_some()||old.key!=new.key{return Ok(None)}
 let (_,issues)=distribution_rules(new);if !issues.is_empty(){return Err(issues.join("; "))}
 let expected=manifest_token(old)?;let proposed=manifest_token(new)?;
 let mut changes=Vec::new();
 if old.distribution!=new.distribution{changes.push("Package distribution mappings changed".into());}
 for p in &old.packages{
  match new.packages.iter().find(|q|q.id==p.id){
   None=>changes.push(format!("Package removed: {}",p.name)),
   Some(q) if serde_json::to_value(p).map_err(|e|e.to_string())?!=serde_json::to_value(q).map_err(|e|e.to_string())?=>changes.push(format!("Package metadata or artwork changed: {}",p.name)),
   _=>{}
  }
 }
 for p in &new.packages{if !old.packages.iter().any(|q|q.id==p.id){changes.push(format!("Package added: {}",p.name));}}
 if expected!=proposed&&changes.is_empty(){changes.push("Manifest ordering or metadata changed".into());}
 Ok(Some(CommunityMigration{key:old.key.clone(),name:old.name.clone(),identical:expected==proposed,local_override:old.warning.as_deref()==Some("Local manifest overrides applied"),changes,expected,proposed}))
}
#[tauri::command]
pub async fn preview_community_migration(store:tauri::State<'_,SourceStore>)->Result<Vec<CommunityMigration>,String>{
 let data=fetch_manifest_url(COMMUNITY_MANIFEST.into()).await?;let incoming=decode_import(data.as_bytes())?;
 let p=store.0.lock().map_err(|e|e.to_string())?;let state=read(&p)?;let mut rows=Vec::new();
 for old in &state.sources{if let Some(new)=incoming.iter().find(|s|s.key==old.key){if let Some(row)=migration_preview(old,new)?{rows.push(row);}}}
 Ok(rows)
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MigrationChoice{key:String,expected:String,proposed:String}
#[tauri::command]
pub async fn apply_community_migration(store:tauri::State<'_,SourceStore>,choices:Vec<MigrationChoice>,confirmed:bool)->Result<Vec<Source>,String>{
 if !confirmed||choices.is_empty()||choices.len()>256{return Err("Select and confirm the reviewed repositories".into())}
 let data=fetch_manifest_url(COMMUNITY_MANIFEST.into()).await?;let incoming=decode_import(data.as_bytes())?;
 let p=store.0.lock().map_err(|e|e.to_string())?;let mut state=read(&p)?;let mut seen=HashSet::new();
 for choice in choices{
  if !seen.insert(choice.key.clone()){return Err("Duplicate migration selection".into())}
  let old=state.sources.iter_mut().find(|s|s.key==choice.key).ok_or("Repository no longer configured")?;
  let new=incoming.iter().find(|s|s.key==choice.key).ok_or("Repository missing from community catalog")?;
  let preview=migration_preview(old,new)?.ok_or("Repository no longer eligible for migration")?;
  if preview.expected!=choice.expected||preview.proposed!=choice.proposed{return Err("Manifest changed since review; review again".into())}
  if preview.identical{old.manifest_origin=Some(COMMUNITY_MANIFEST.into());old.warning=None;}
  else{let mut linked=old.clone();linked.manifest_origin=Some(COMMUNITY_MANIFEST.into());*old=merge_linked_manifest(&linked,new.clone())?;}
 }
 save(&p,&state)?;Ok(state.sources)
}
#[cfg(test)]
mod import_tests{
    use super::*;
    #[test]fn round_trip(){
        let b=br#"{"schemaVersion":1,"repository":"https://github.com/a/b","packages":[{"id":"one","name":"One","icon":"assets/icon.png"}],"distribution":[{"format":"bundle"}]}"#;
        let s=decode_import(b).unwrap();assert!(!s[0].enabled);assert!(s[0].imported_snapshot);
        let m=manifest_for(&s[0]);let bytes=serde_json::to_vec(&m).unwrap();let again=decode_import(&bytes).unwrap();
        assert_eq!(again[0].packages[0].icon.as_deref(),Some("assets/icon.png"));assert_eq!(again[0].distribution,s[0].distribution);
        let a=Aggregate{schema_version:1,kind:"spark-repositories".into(),repositories:vec![m.clone(),m]};assert!(decode_import(&serde_json::to_vec(&a).unwrap()).is_err());
    }
    #[test]fn linked_refresh_preserves_enable_and_rejects_local_override(){
      let mut old=decode_import(br#"{"schemaVersion":1,"repository":"https://github.com/a/b","packages":[{"id":"one","name":"Old"}]}"#).unwrap().remove(0);
      let new=decode_import(br#"{"schemaVersion":1,"repository":"https://github.com/a/b","packages":[{"id":"one","name":"New"}]}"#).unwrap().remove(0);
      assert!(merge_linked_manifest(&old,new.clone()).is_err());
      old.manifest_origin=Some(COMMUNITY_MANIFEST.into());old.enabled=true;old.preferences.insert("one".into(),"stable".into());
      let next=merge_linked_manifest(&old,new).unwrap();
      assert!(next.enabled);assert_eq!(next.packages[0].name,"New");assert_eq!(next.manifest_origin,old.manifest_origin);assert_eq!(next.preferences,old.preferences);
    }
    #[test]fn migration_review_detects_changed_distribution_and_local_metadata(){
      let old=decode_import(br#"{"schemaVersion":1,"repository":"https://github.com/a/b","packages":[{"id":"one","name":"Old"}]}"#).unwrap().remove(0);
      let new=decode_import(br#"{"schemaVersion":1,"repository":"https://github.com/a/b","packages":[{"id":"one","name":"New"}]}"#).unwrap().remove(0);
      let same=migration_preview(&old,&old).unwrap().unwrap();assert!(same.identical);
      let different=migration_preview(&old,&new).unwrap().unwrap();assert!(!different.identical);assert_eq!(different.changes.len(),1);assert_ne!(different.expected,different.proposed);
      let mut local=old.clone();local.warning=Some("Local manifest overrides applied".into());assert!(migration_preview(&local,&new).unwrap().unwrap().local_override);
      local.manifest_origin=Some(COMMUNITY_MANIFEST.into());assert!(migration_preview(&local,&new).unwrap().is_none());
    }
    #[test]fn missing_source(){assert!(decode_import(br#"{"schemaVersion":1,"packages":[{"id":"a","name":"A"}]}"#).is_err());}
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Discovery { status:String, message:String, releases:Vec<Release>, warnings:Vec<String>, #[serde(default)] mappings:Vec<AssetMapping> }
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Release { tag_name:String, #[serde(default)] name:Option<String>, #[serde(default)] body:Option<String>, #[serde(default)] published_at:Option<String>, prerelease:bool, draft:bool, assets:Vec<Asset> }
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct Asset { name:String, pub(crate) size:u64, #[serde(default)] digest:Option<String>, #[serde(default)] browser_download_url:Option<String> }
fn classify(source:&Source,releases:Vec<Release>)->Discovery {
    let mut warnings=Vec::new();
    for p in &source.packages {
        for (label,missing) in [("icon",p.icon.as_deref().unwrap_or("").trim().is_empty()),("tile",p.tile.as_deref().unwrap_or("").trim().is_empty())] {
            if missing { warnings.push(format!("{}: missing {label}; generated artwork used",p.name)); }
        }
    }
    let releases:Vec<_>=releases.into_iter().filter(|r|!r.draft).collect();
    let (mappings,issues)=map_assets(source,&releases);
    let (status,message)=if releases.is_empty(){("no_releases","No published releases found.".into())}
    else if releases.iter().all(|r|r.assets.is_empty()){("no_assets","Published releases contain no downloadable assets.".into())}
    else if source.distribution.is_empty()&&source.key=="open-hmg/hmg-api"&&source.packages.iter().all(|p|p.id=="hmgapi"){("catalog_only","Framework installation uses separate publisher installers. See the official installation instructions.".into())}
    else if source.distribution.is_empty(){("format_unknown","Packages not found in a verified expected format. Edit the manifest to specify package format and asset mappings. Icon, tile and preview are optional.".into())}
    else if !issues.is_empty(){("mapping_error",issues.join("; "))}
    else if mappings.is_empty(){("mapping_error","No release assets match the declared package mappings. Edit the manifest.".into())}
    else{("mapping_pending","Release assets matched declared mappings; archive contents still require validation.".into())};
    Discovery{status:status.into(),message,releases,warnings,mappings}
}
fn inspect_releases_cached(fresh:&Source,existing:&Source)->Discovery {
    match &fresh.discovery {
        Some(d) if d.status=="release_error"=>d.clone(),
        Some(d)=>classify(existing,d.releases.clone()),
        None=>classify(existing,vec![])
    }
}
async fn inspect_releases(c:&Client,k:&str,s:&Source)->Discovery {
    async fn fetch(c:&Client,k:&str)->Result<Vec<Release>,String>{
        let r=c.get(format!("https://api.github.com/repos/{k}/releases?per_page=30")).send().await.map_err(|e|format!("Network failure: {e}"))?;
        if !r.status().is_success(){return Err(status_error(r.status()))}
        serde_json::from_slice(&body(r).await?).map_err(|e|format!("Invalid release metadata: {e}"))
    }
    match fetch(c,k).await{Ok(r)=>classify(s,r),Err(e)=>{let mut d=classify(s,vec![]);d.status="release_error".into();d.message=format!("Release discovery failed: {e}");d}}
}
#[tauri::command]
pub fn apply_manifest_metadata(store:tauri::State<'_,SourceStore>,key:String,data:String)->Result<Vec<Source>,String>{
    let mut incoming=decode_import(data.as_bytes())?;
    if incoming.len()!=1||incoming[0].key!=key{return Err("Manifest must match the selected repository".into())}
    let (_,issues)=distribution_rules(&incoming[0]);
    if !issues.is_empty(){return Err(issues.join("; "))}
    let p=store.0.lock().map_err(|e|e.to_string())?;let mut state=read(&p)?;
    let old=state.sources.iter_mut().find(|s|s.key==key).ok_or("Unknown repository")?;
    let mut edited=incoming.remove(0);edited.enabled=old.enabled;edited.name=old.name.clone();edited.default_branch=old.default_branch.clone();edited.pushed_at=old.pushed_at.clone();edited.inspections=old.inspections.clone();edited.preferences=old.preferences.clone();edited.preferences.retain(|id,_|edited.packages.iter().any(|p|&p.id==id));
    edited.discovery=old.discovery.as_ref().map(|d|{
        let mut next=classify(&edited,d.releases.clone());
        if d.status=="release_error"{next.status=d.status.clone();next.message=d.message.clone();}
        next
    });
    edited.inspections.clear();retain_matching_inspections(&mut edited,old);
    edited.commit_resolution=None;edited.warning=Some("Local manifest overrides applied".into());*old=edited;
    save(&p,&state)?;Ok(state.sources)
}
#[cfg(test)]
mod discovery_tests {
    use super::*;
    #[test]fn numbered_previews(){let s=decode_import(br#"{"schemaVersion":1,"repository":"https://github.com/a/b","packages":[{"id":"a","name":"A","artwork":{"preview_6":"six.png","preview_4":"four.png"}}]}"#).unwrap().remove(0);assert_eq!(s.packages[0].previews.preview_4.as_deref(),Some("four.png"));assert_eq!(s.packages[0].previews.preview_6.as_deref(),Some("six.png"));assert!(s.packages[0].previews.preview_0.is_none());let exported=serde_json::to_value(manifest_for(&s)).unwrap();let p=&exported["packages"][0];assert_eq!(p["preview_4"],"four.png");assert_eq!(p["preview_6"],"six.png");assert!(p.get("previews").is_none());assert!(p.get("preview_0").is_none());let again=decode_import(&serde_json::to_vec(&exported).unwrap()).unwrap();assert_eq!(again[0].packages[0].previews.preview_6.as_deref(),Some("six.png"));}
    #[test]fn diagnostics(){
        let s=decode_import(br#"{"schemaVersion":1,"repository":"https://github.com/a/b","packages":[{"id":"a","name":"A"}]}"#).unwrap().remove(0);
        let d=classify(&s,vec![]);assert_eq!(d.status,"no_releases");assert_eq!(d.warnings.len(),2);
        let r=Release{tag_name:"v1".into(),name:None,body:None,published_at:None,prerelease:false,draft:false,assets:vec![Asset{name:"unknown.zip".into(),size:10,digest:None,browser_download_url:None}]};
        assert_eq!(classify(&s,vec![r.clone()]).status,"format_unknown");
        let framework=decode_import(br#"{"schemaVersion":1,"repository":"https://github.com/Open-HMG/HMG-API","packages":[{"id":"hmgapi","name":"HMG-API"}]}"#).unwrap().remove(0);
        assert_eq!(classify(&framework,vec![r]).status,"catalog_only");
    }
}

#[tauri::command]
pub fn set_package_preference(store:tauri::State<'_,SourceStore>,key:String,package_id:String,preference:String)->Result<Vec<Source>,String>{
    if !["inherit","stable","prerelease","commit"].contains(&preference.as_str()){return Err("Unknown release preference".into())}
    let p=store.0.lock().map_err(|e|e.to_string())?;let mut state=read(&p)?;
    let s=state.sources.iter_mut().find(|s|s.key==key).ok_or("Unknown repository")?;
    if !s.packages.iter().any(|p|p.id==package_id){return Err("Unknown package".into())}
    if preference=="inherit"{s.preferences.remove(&package_id);}else{s.preferences.insert(package_id,preference);}
    save(&p,&state)?;Ok(state.sources)
}

#[derive(Clone,Debug,Serialize,Deserialize)]
struct CommitResolution{status:String,message:String,tag:Option<String>,candidates:Vec<String>}
#[derive(Clone,Debug)]
struct Candidate{tag:String,sha:String,prerelease:bool,published:String}
#[derive(Deserialize)]
struct CommitRef{sha:String}
#[derive(Deserialize)]
struct Comparison{status:String}
async fn github_json<T:serde::de::DeserializeOwned>(c:&Client,url:Url)->Result<T,String>{
    let r=c.get(url).send().await.map_err(|e|format!("Network failure: {e}"))?;
    if !r.status().is_success(){return Err(status_error(r.status()))}
    serde_json::from_slice(&body(r).await?).map_err(|e|format!("Invalid GitHub response: {e}"))
}
fn api_path(k:&str,parts:&[&str])->Result<Url,String>{
    let mut u=Url::parse(&format!("https://api.github.com/repos/{k}/")).map_err(|e|e.to_string())?;
    {let mut p=u.path_segments_mut().map_err(|_|"Invalid GitHub URL")?;p.pop_if_empty();for s in parts{p.push(s);}}
    Ok(u)
}
fn collapse_same_commit(mut candidates:Vec<Candidate>)->Vec<Candidate>{
    // Stable beats prerelease at identical SHA; publication date only breaks same-channel ties.
    candidates.sort_by(|a,b|a.prerelease.cmp(&b.prerelease).then_with(||b.published.cmp(&a.published)).then_with(||a.tag.cmp(&b.tag)));
    let mut seen=HashSet::new();candidates.retain(|c|seen.insert(c.sha.clone()));candidates
}
async fn resolve_commits(k:&str,allowed:&HashSet<String>,known:&HashSet<String>)->Result<CommitResolution,String>{
    let c=Client::builder().user_agent("SPARK-desktop/0.1").timeout(Duration::from_secs(15)).redirect(reqwest::redirect::Policy::none()).build().map_err(|e|e.to_string())?;
    // Do not claim a complete result if the bounded history is exceeded.
    let mut releases=Vec::new();
    for page in 1..=4{
        let mut u=api_path(k,&["releases"])?;u.query_pairs_mut().append_pair("per_page","25").append_pair("page",&page.to_string());
        let batch:Vec<Release>=github_json(&c,u).await?;let done=batch.len()<25;
        releases.extend(batch.into_iter().filter(|r|!r.draft));
        if done{break}
        if page==4{return Err("Release history exceeds the initial 100-entry resolution limit".into())}
    }
    // Compare only releases associated with this package; unknown history is not silently excluded.
    if releases.iter().any(|r|!known.contains(&r.tag_name)&&!r.assets.is_empty()){return Err("Published history extends beyond classified releases; inspect or refresh before resolving".into())}
    releases.retain(|r|allowed.contains(&r.tag_name));
    if releases.is_empty(){return Ok(CommitResolution{status:"empty".into(),message:"No eligible published releases for this package".into(),tag:None,candidates:vec![]})}
    if releases.len()>30{return Err("More than 30 published candidates; resolution deferred to avoid exhausting the API quota".into())}
    let mut candidates=Vec::new();
    for r in releases{
        // GitHub commits/{ref} resolves both lightweight and annotated tags.
        let commit:CommitRef=github_json(&c,api_path(k,&["commits",&r.tag_name])?).await?;
        if commit.sha.len()!=40||!commit.sha.bytes().all(|b|b.is_ascii_hexdigit()){return Err("Invalid commit SHA returned by GitHub".into())}
        candidates.push(Candidate{tag:r.tag_name,sha:commit.sha,prerelease:r.prerelease,published:r.published_at.unwrap_or_default()});
    }
    let candidates=collapse_same_commit(candidates);
    // Maintain all maximal candidates. A descendant removes its ancestors;
    // a dominated candidate cannot dominate any other maximal candidate.
    let mut maxima:Vec<Candidate>=Vec::new();let mut comparisons=0;
    for candidate in candidates{
        let mut dominated=false;let mut remove=Vec::new();
        for (i,m) in maxima.iter().enumerate(){
            comparisons+=1;if comparisons>40{return Err("Commit comparison budget exceeded; choose a release manually".into())}
            let pair=format!("{}...{}",m.sha,candidate.sha);
            let comparison:Comparison=github_json(&c,api_path(k,&["compare",&pair])?).await?;
            match comparison.status.as_str(){
                "ahead"=>remove.push(i),
                "behind"=>{dominated=true;break},
                "diverged"=>{},
                "identical"=>{return Err("Unexpected identical comparison for distinct SHAs".into())},
                _=>return Err("Unknown commit comparison status".into())
            }
        }
        if !dominated{for i in remove.into_iter().rev(){maxima.remove(i);}maxima.push(candidate);}
    }
    let tags:Vec<_>=maxima.iter().map(|x|x.tag.clone()).collect();
    if maxima.len()==1{Ok(CommitResolution{status:"resolved".into(),message:"Latest by Commit resolved using published tag ancestry".into(),tag:tags.first().cloned(),candidates:tags})}
    else{Ok(CommitResolution{status:"diverged".into(),message:format!("Published histories diverge: {}. Select a release manually.",tags.join(", ")),tag:None,candidates:tags})}
}
// A tag can be eligible, ineligible, or unknown. Unknown ZIP-bearing releases
// prevent an authoritative ancestry answer rather than silently choosing an older build.
fn package_release_scope(s:&Source,package_id:&str)->Result<(HashSet<String>,HashSet<String>),String>{
    let p=s.packages.iter().find(|p|p.id==package_id).ok_or("Unknown package")?;
    let d=s.discovery.as_ref().ok_or("Release discovery unavailable")?;
    if d.status=="release_error"||d.status=="mapping_error"{return Err("Refresh or repair release mappings before commit resolution".into())}
    let id=p.internal_id.as_deref().unwrap_or(&p.id);
    let mut allowed=HashSet::new();let mut known=HashSet::new();let mut unknown=Vec::new();
    for r in &d.releases{
        let mappings:Vec<_>=d.mappings.iter().filter(|m|m.tag==r.tag_name&&m.package==p.id).collect();
        if let Some(cache)=s.inspections.get(&r.tag_name){
            if (s.publisher_manifest||s.imported_snapshot)&&mappings.is_empty(){known.insert(r.tag_name.clone());continue}
            if !cache_matches(s,r,cache)||!cache.result.warnings.is_empty(){unknown.push(r.tag_name.clone());continue}
            let matched=cache.result.assets.iter().any(|a|a.candidates.iter().any(|c|c.id==id&&cache.result.preferred.iter().any(|x|x.id==c.id&&x.version==c.version&&x.sha256==c.sha256)&&(!(s.publisher_manifest||s.imported_snapshot)||mappings.iter().any(|m|m.asset==a.asset&&m.member.as_deref().unwrap_or("(archive root)")==c.path))));
            if matched{allowed.insert(r.tag_name.clone());}
            known.insert(r.tag_name.clone());
        }else if s.publisher_manifest||s.imported_snapshot{
            if !mappings.is_empty(){allowed.insert(r.tag_name.clone());}
            known.insert(r.tag_name.clone());
        }else if r.assets.iter().any(|a|a.name.to_ascii_lowercase().ends_with(".zip")){unknown.push(r.tag_name.clone());}
        else{known.insert(r.tag_name.clone());}
    }
    if !unknown.is_empty(){return Err(format!("Package membership unresolved for: {}. Inspect these releases before resolving by commit.",unknown.join(", ")))}
    Ok((allowed,known))
}
#[tauri::command]
pub async fn resolve_latest_by_commit(store:tauri::State<'_,SourceStore>,key:String,package_id:String)->Result<Vec<Source>,String>{
    let k=self::key(&format!("https://github.com/{key}"))?;
    let snapshot={let p=store.0.lock().map_err(|e|e.to_string())?;let state=read(&p)?;let s=state.sources.iter().find(|s|s.key==k).ok_or("Unknown repository")?;package_release_scope(s,&package_id)};
    let resolution=match &snapshot{Ok((allowed,known))=>resolve_commits(&k,allowed,known).await,Err(e)=>Err(e.clone())};
    let resolution=match resolution{Ok(r)=>r,Err(e)=>CommitResolution{status:"error".into(),message:format!("Commit resolution failed: {e}"),tag:None,candidates:vec![]}};
    let p=store.0.lock().map_err(|e|e.to_string())?;let mut state=read(&p)?;
    let s=state.sources.iter_mut().find(|s|s.key==k).ok_or("Repository no longer configured")?;
    if package_release_scope(s,&package_id)!=snapshot{return Err("Package eligibility changed during resolution; retry".into())}
    s.package_commit_resolutions.insert(package_id,resolution);save(&p,&state)?;Ok(state.sources)
}
#[cfg(test)]
mod commit_tests{
    use super::*;
    #[test]fn same_commit_prefers_stable(){
        let a=Candidate{tag:"rc".into(),sha:"same".into(),prerelease:true,published:"2026-12-04".into()};
        let b=Candidate{tag:"stable".into(),sha:"same".into(),prerelease:false,published:"2026-12-01".into()};
        assert_eq!(collapse_same_commit(vec![a,b])[0].tag,"stable");
    }
    #[test]fn encoded_tag(){let u=api_path("a/b",&["commits","release/v1"]).unwrap();assert!(u.as_str().ends_with("/commits/release%2Fv1"));}
}

pub(crate) fn artwork_branch(store:&SourceStore,k:&str)->Result<Option<String>,String>{
    let p=store.0.lock().map_err(|e|e.to_string())?;
    let state=read(&p)?;
    let s=state.sources.iter().find(|s|s.key==k).ok_or("Unknown artwork repository")?;
    Ok(s.default_branch.clone())
}

pub(crate) fn repository_manifest_json(store:&SourceStore,k:&str)->Result<String,String>{let p=store.0.lock().map_err(|e|e.to_string())?;let state=read(&p)?;let s=state.sources.iter().find(|s|s.key==k).ok_or("Unknown repository")?;serde_json::to_string_pretty(&manifest_for(s)).map_err(|e|e.to_string())}

#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
struct AssetMapping{tag:String,asset:String,package:String,format:String,member:Option<String>}
#[derive(Deserialize)]
#[serde(rename_all="camelCase")]
struct Rule{asset_pattern:String,format:String,packages:Vec<String>,#[serde(default)] members:Vec<Member>}
#[derive(Deserialize)]
struct Member{package:String,path:String}
fn safe_member(p:&str)->bool{
    !p.is_empty()&&p.len()<=512&&p.split('/').all(|s|!s.is_empty()&&s!="."&&s!=".."&&!s.ends_with('.')&&!s.ends_with(' ')&&!s.chars().any(|c|c.is_control()||"\\:<>\"|?*".contains(c)))
}
fn valid_pattern(p:&str)->bool{
    !p.is_empty()&&p.len()<=256&&!p.chars().any(|c|c.is_control()||"/\\:<>\"|".contains(c))
}
// Bounded wildcard matching; '*' matches zero or more characters, '?' one.
fn glob(pattern:&str,name:&str)->bool{
    if name.len()>1024{return false}
    let n:Vec<char>=name.chars().collect();let mut row=vec![false;n.len()+1];row[0]=true;
    for c in pattern.chars(){let mut next=vec![false;n.len()+1];if c=='*'{next[0]=row[0];}
        for i in 1..=n.len(){next[i]=if c=='*'{row[i]||next[i-1]}else{row[i-1]&&(c=='?'||c==n[i-1])};}row=next;}
    row[n.len()]
}
fn distribution_rules(s:&Source)->(Vec<Rule>,Vec<String>){
    let mut issues=Vec::new();let mut rules=Vec::new();
    if s.distribution.len()>256{return (rules,vec!["Too many distribution rules".into()])}
    for (i,raw) in s.distribution.iter().enumerate(){
        let rule:Rule=match serde_json::from_value(raw.clone()){Ok(r)=>r,Err(e)=>{issues.push(format!("Distribution rule {}: {e}",i+1));continue}};
        let ids:HashSet<_>=rule.packages.iter().collect();
        if !valid_pattern(&rule.asset_pattern)||!["standalone","wrapper","bundle","framework-update"].contains(&rule.format.as_str())||ids.is_empty()||ids.len()!=rule.packages.len()||rule.packages.iter().any(|id|!s.packages.iter().any(|p|&p.id==id)){
            issues.push(format!("Distribution rule {}: invalid pattern, format or package reference",i+1));continue;
        }
        let member_ids:HashSet<_>=rule.members.iter().map(|m|&m.package).collect();
        let member_paths:HashSet<_>=rule.members.iter().map(|m|m.path.to_ascii_lowercase()).collect();
        let valid=if rule.format=="framework-update"{s.key=="open-hmg/hmg-api"&&rule.asset_pattern=="hmgapi-*-update.zip"&&rule.packages.len()==1&&rule.packages[0]=="hmgapi"&&rule.members.is_empty()}else if rule.format=="standalone"{rule.packages.len()==1&&rule.members.is_empty()}else{
            member_ids==ids&&rule.members.len()==ids.len()&&member_paths.len()==ids.len()&&rule.members.iter().all(|m|safe_member(&m.path))
        };
        if !valid{issues.push(format!("Distribution rule {}: invalid or missing archive member paths",i+1));continue;}
        rules.push(rule);
    }
    (rules,issues)
}
fn map_assets(s:&Source,releases:&[Release])->(Vec<AssetMapping>,Vec<String>){
    let (rules,mut issues)=distribution_rules(s);
    let mut mappings=Vec::new();
    for release in releases{
        for asset in &release.assets{
            let matches:Vec<_>=rules.iter().filter(|r|glob(&r.asset_pattern,&asset.name)).collect();
            if matches.len()>1{issues.push(format!("{} / {}: ambiguous overlapping distribution rules",release.tag_name,asset.name));continue;}
            if let Some(r)=matches.first(){
                for package in &r.packages{
                    mappings.push(AssetMapping{tag:release.tag_name.clone(),asset:asset.name.clone(),package:package.clone(),format:r.format.clone(),member:r.members.iter().find(|m|&m.package==package).map(|m|m.path.clone())});
                }
            }
        }
    }
    if !rules.is_empty(){for p in &s.packages{if !mappings.iter().any(|m|m.package==p.id){issues.push(format!("{}: no matching published assets",p.name));}}}
    (mappings,issues)
}
#[cfg(test)]
mod mapping_tests{
 use super::*;
 #[test]fn framework_mapping_excludes_installers(){let s=decode_import(br#"{"schemaVersion":1,"repository":"https://github.com/Open-HMG/HMG-API","packages":[{"id":"hmgapi","name":"HMG-API"}],"distribution":[{"assetPattern":"hmgapi-*-update.zip","format":"framework-update","packages":["hmgapi"]}]}"#).unwrap().remove(0);let r=Release{tag_name:"v1".into(),name:None,body:None,published_at:None,prerelease:false,draft:false,assets:["hmgapi-1-update.zip","hmgapi-1-usb.zip","hmgapi-1-adb.zip","hmgapi-1-nemesis.zip"].iter().map(|n|Asset{name:n.to_string(),size:10,digest:None,browser_download_url:None}).collect()};let (m,e)=map_assets(&s,&[r]);assert!(e.is_empty());assert_eq!(m.len(),1);assert_eq!(m[0].asset,"hmgapi-1-update.zip");}
 #[test]fn wildcard(){assert!(glob("a-*.zip","a-1.zip"));assert!(!glob("a-*.zip","b-1.zip"));assert!(glob("a?.zip","a1.zip"));}
 #[test]fn paths(){for p in ["../a.zip","a/../b.zip","C:/a.zip","/a.zip","a\\b.zip","a//b.zip"]{assert!(!safe_member(p));}assert!(safe_member("nested/a.zip"));}
 #[test]fn declared_bundle(){
  let s=decode_import(br#"{"schemaVersion":1,"repository":"https://github.com/a/b","packages":[{"id":"a","name":"A"},{"id":"b","name":"B"}],"distribution":[{"assetPattern":"suite-*.zip","format":"bundle","packages":["a","b"],"members":[{"package":"a","path":"a.zip"},{"package":"b","path":"b.zip"}]}]}"#).unwrap().remove(0);
  let r=Release{tag_name:"v1".into(),name:None,body:None,published_at:None,prerelease:false,draft:false,assets:vec![Asset{name:"suite-1.zip".into(),size:10,digest:None,browser_download_url:None}]};
  let (m,e)=map_assets(&s,&[r]);assert!(e.is_empty());assert_eq!(m.len(),2);
 }
}

#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct InspectedAsset{asset:String,tag:String,asset_sha256:String,publisher_digest_verified:bool,format:String,candidates:Vec<crate::archive::Candidate>,warnings:Vec<String>}
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct ReleaseInspection{assets:Vec<InspectedAsset>,preferred:Vec<PreferredCandidate>,warnings:Vec<String>}
#[derive(Clone,Debug,Serialize,Deserialize)]
struct PreferredCandidate{id:String,version:String,sha256:String,asset:String,path:String,format:String}
fn preferred_candidates(assets:&[InspectedAsset])->(Vec<PreferredCandidate>,Vec<String>){
    let mut groups:std::collections::BTreeMap<(String,String),Vec<(&InspectedAsset,&crate::archive::Candidate)>>=Default::default();
    for a in assets{for c in &a.candidates{groups.entry((c.id.clone(),c.version.clone())).or_default().push((a,c));}}
    let mut out=Vec::new();let mut warnings=Vec::new();
    for ((id,version),mut group) in groups{
        let digests:HashSet<_>=group.iter().map(|(_,c)|&c.sha256).collect();
        if digests.len()!=1{warnings.push(format!("{id} {version}: conflicting package hashes; no preferred distribution"));continue;}
        group.sort_by_key(|(a,c)|(if c.path=="(archive root)"{0}else if a.candidates.len()==1{1}else{2},a.asset.clone(),c.path.clone()));
        let (a,c)=group[0];
        out.push(PreferredCandidate{id,version,sha256:c.sha256.clone(),asset:a.asset.clone(),path:c.path.clone(),format:a.format.clone()});
    }
    (out,warnings)
}
fn validate_asset_url(k:&str,tag:&str,asset:&Asset)->Result<Url,String>{
    let url=Url::parse(asset.browser_download_url.as_deref().ok_or("Missing release asset URL; refresh repository")?).map_err(|e|e.to_string())?;
    if url.scheme()!="https"||url.host_str()!=Some("github.com")||url.port().is_some()||!url.username().is_empty()||url.password().is_some()||url.query().is_some()||url.fragment().is_some(){return Err("Unexpected release asset URL".into())}
    let mut expected=Url::parse(&format!("https://github.com/{k}/releases/download/")).map_err(|e|e.to_string())?;
    {let mut p=expected.path_segments_mut().map_err(|_|"Invalid asset URL")?;p.pop_if_empty();p.push(tag);p.push(&asset.name);}
    // GitHub may preserve owner/repository casing; only these two path segments are case-insensitive.
    let got:Vec<_>=url.path().split('/').collect();let want:Vec<_>=expected.path().split('/').collect();
    if got.len()!=want.len()||got.iter().zip(want.iter()).enumerate().any(|(i,(a,b))|if i==1||i==2{!a.eq_ignore_ascii_case(b)}else{a!=b}){return Err("Release asset URL does not match repository, tag and filename".into())}
    Ok(url)
}
#[tauri::command]
pub async fn inspect_release_assets(store:tauri::State<'_,SourceStore>,key:String,tag:String)->Result<ReleaseInspection,String>{
    let k=self::key(&format!("https://github.com/{key}"))?;
    let (assets,scope)={let p=store.0.lock().map_err(|e|e.to_string())?;let state=read(&p)?;let s=state.sources.iter().find(|s|s.key==k).ok_or("Unknown repository")?;let r=s.discovery.as_ref().and_then(|d|d.releases.iter().find(|r|r.tag_name==tag&&!r.draft)).ok_or("Unknown published release")?;(r.assets.clone(),inspection_scope(s,&tag))};
    if scope.as_ref().is_some_and(|m|m.is_empty()){return Err("No declared package assets for this release".into())}
    let result=inspect_assets(&k,&tag,&assets,scope.as_deref()).await?;
    let p=store.0.lock().map_err(|e|e.to_string())?;let mut state=read(&p)?;
    let s=state.sources.iter_mut().find(|s|s.key==k).ok_or("Repository removed during inspection")?;
    let current=s.discovery.as_ref().and_then(|d|d.releases.iter().find(|r|r.tag_name==tag)).ok_or("Release removed during inspection")?;
    if current.assets!=assets||inspection_scope(s,&tag)!=scope{return Err("Release assets or mappings changed during inspection; retry after refresh".into())}
    // Declared package identity must also match the actual member's mod.json.
    let mut result=result;
    validate_declared_identities(s,scope.as_deref(),&mut result);
    s.inspections.insert(tag.clone(),CachedInspection{assets,scope,result:result.clone()});
    while s.inspections.len()>30{let victim=s.inspections.keys().find(|x|*x!=&tag).cloned();if let Some(v)=victim{s.inspections.remove(&v);}else{break}}
    discover_packages_from_inspections(s);
    s.package_commit_resolutions.clear();
    save(&p,&state)?;Ok(result)
}
#[cfg(test)]
mod release_inspection_tests{
 use super::*;
 fn zip(entries:&[(&str,&[u8])])->Vec<u8>{
  use std::io::{Cursor,Write};
  let mut writer=zip::ZipWriter::new(Cursor::new(Vec::new()));
  for (name,bytes) in entries{writer.start_file(*name,zip::write::SimpleFileOptions::default()).unwrap();writer.write_all(bytes).unwrap();}
  writer.finish().unwrap().into_inner()
 }
 fn generated_fixture()->(Source,Release,CachedInspection){
  use sha2::{Sha256,Digest};
  let one=zip(&[("mod.json",br#"{"id":"one","name":"One","version":"1.0","hmgapi":">=1.0"}"#)]);
  let two=zip(&[("mod.json",br#"{"id":"two","name":"Two","version":"1.0","hmgapi":">=1.0"}"#)]);
  let bundle=zip(&[("HMGAPI/updates/one.zip",&one),("HMGAPI/updates/two.zip",&two)]);
  let inspected=crate::archive::inspect(&bundle).unwrap();
  assert_eq!(inspected.candidates.len(),2);
  let asset=Asset{name:"bundle.zip".into(),size:bundle.len() as u64,digest:Some(format!("sha256:{:x}",Sha256::digest(&bundle))),browser_download_url:Some("https://github.com/a/b/releases/download/v1/bundle.zip".into())};
  let release=Release{tag_name:"v1".into(),name:None,body:None,published_at:None,prerelease:false,draft:false,assets:vec![asset]};
  let assets=vec![InspectedAsset{asset:"bundle.zip".into(),tag:"v1".into(),asset_sha256:format!("{:x}",Sha256::digest(&bundle)),publisher_digest_verified:true,format:inspected.format,candidates:inspected.candidates,warnings:vec![]}];
  let (preferred,warnings)=preferred_candidates(&assets);assert!(warnings.is_empty());
  let cache=CachedInspection{assets:release.assets.clone(),scope:None,result:ReleaseInspection{assets,preferred,warnings}};
  let mut source=decode_import(br#"{"schemaVersion":1,"repository":"https://github.com/a/b","packages":[{"id":"b","name":"Repository fallback"}]}"#).unwrap().remove(0);
  source.imported_snapshot=false;source.enabled=true;
  source.discovery=Some(classify(&source,vec![release.clone()]));
  (source,release,cache)
 }
 #[test]fn metadata_only_refresh_rebuilds_two_generated_packages_without_download(){
  let (mut fresh,release,cache)=generated_fixture();
  let mut old=fresh.clone();old.inspections.insert(release.tag_name.clone(),cache);
  discover_packages_from_inspections(&mut old);assert_eq!(old.packages.len(),2);
  old.preferences.insert("two".into(),"prerelease".into());
  // The synchronous helper is exactly the metadata-only refresh path;
  // it has no client, async runtime, or archive download operation.
  restore_refresh_cache(&mut fresh,&old);
  assert_eq!(fresh.packages.iter().map(|p|p.id.as_str()).collect::<Vec<_>>(),vec!["one","two"]);
  assert_eq!(fresh.preferences.get("two").map(String::as_str),Some("prerelease"));
  assert_eq!(fresh.inspections.len(),1);
  assert_eq!(fresh.discovery.as_ref().unwrap().status,"inspection_discovered");
 }
 #[test]fn changed_release_does_not_reconstruct_from_stale_inspection(){
  let (mut fresh,mut release,cache)=generated_fixture();
  let mut old=fresh.clone();old.inspections.insert(release.tag_name.clone(),cache);
  discover_packages_from_inspections(&mut old);old.preferences.insert("two".into(),"commit".into());
  release.assets[0].size+=1;fresh.discovery=Some(classify(&fresh,vec![release]));
  restore_refresh_cache(&mut fresh,&old);
  assert!(fresh.inspections.is_empty());assert_eq!(fresh.packages[0].id,"b");
  assert_eq!(fresh.preferences.get("two").map(String::as_str),Some("commit"));
 }

 #[test]fn asset_origin(){let mut a=Asset{name:"x.zip".into(),size:1,digest:None,browser_download_url:Some("https://github.com/A/B/releases/download/v1/x.zip".into())};assert!(validate_asset_url("a/b","v1",&a).is_ok());a.browser_download_url=Some("https://example.com/x.zip".into());assert!(validate_asset_url("a/b","v1",&a).is_err());}
}

#[derive(Clone,Debug,Serialize,Deserialize)]
struct CachedInspection{
    assets:Vec<Asset>,
    // None = unmanifested discovery. Legacy manifest caches must be reinspected.
    #[serde(default)] scope:Option<Vec<AssetMapping>>,
    result:ReleaseInspection
}
fn inspection_scope(s:&Source,tag:&str)->Option<Vec<AssetMapping>>{
    if !(s.publisher_manifest||s.imported_snapshot){return None}
    let mut mappings:Vec<_>=s.discovery.as_ref().into_iter().flat_map(|d|d.mappings.iter()).filter(|m|m.tag==tag).cloned().collect();
    mappings.sort_by(|a,b|a.asset.cmp(&b.asset).then(a.package.cmp(&b.package)).then(a.member.cmp(&b.member)));
    Some(mappings)
}
fn cache_matches(s:&Source,r:&Release,c:&CachedInspection)->bool{
    c.assets==r.assets&&c.scope==inspection_scope(s,&r.tag_name)
}
fn retain_matching_inspections(s:&mut Source,old:&Source){
    let releases=s.discovery.as_ref().map(|d|d.releases.clone()).unwrap_or_default();
    for r in releases{
        if let Some(c)=old.inspections.get(&r.tag_name){
            if cache_matches(s,&r,c)&&c.result.warnings.is_empty(){s.inspections.insert(r.tag_name.clone(),c.clone());}
        }
    }
}

// Shared refresh step: reconstruct generated package identities from only
// still-matching, successful cached inspections, even when no ZIP is fetched.
fn restore_refresh_cache(fresh:&mut Source,old:&Source){
    fresh.enabled=old.enabled;fresh.preferences=old.preferences.clone();
    fresh.inspections.clear();fresh.commit_resolution=None;fresh.package_commit_resolutions.clear();
    retain_matching_inspections(fresh,old);
    discover_packages_from_inspections(fresh);
}

fn validate_declared_identities(s:&Source,scope:Option<&[AssetMapping]>,result:&mut ReleaseInspection){
    if let Some(mappings)=scope{
        for m in mappings{
            let Some(p)=s.packages.iter().find(|p|p.id==m.package)else{continue};
            let id=p.internal_id.as_deref().unwrap_or(&p.id);
            let path=m.member.as_deref().unwrap_or("(archive root)");
            if !result.assets.iter().any(|a|a.asset==m.asset&&a.candidates.iter().any(|c|c.path==path&&c.id==id)){
                result.warnings.push(format!("{}: declared package {} does not match inspected identity at {}",m.asset,id,path));
            }
        }
    }
}
pub(crate) const MAX_RELEASE_ASSET:u64=crate::limits::RELEASE;
pub(crate) fn release_asset_client()->Result<Client,String>{
    Client::builder().user_agent("SPARK-desktop/0.1").timeout(Duration::from_secs(45)).redirect(reqwest::redirect::Policy::custom(|attempt|{
        let u=attempt.url();
        if attempt.previous().len()<4&&u.scheme()=="https"&&matches!(u.host_str(),Some("release-assets.githubusercontent.com"|"objects.githubusercontent.com"|"github.com"))&&u.port().is_none()&&u.username().is_empty()&&u.password().is_none(){attempt.follow()}else{attempt.stop()}
    })).build().map_err(|e|e.to_string())
}
pub(crate) async fn download_release_asset(c:&Client,k:&str,tag:&str,a:&Asset)->Result<(Vec<u8>,String,bool),String>{
    use sha2::{Sha256,Digest};
    if a.size==0||a.size>MAX_RELEASE_ASSET{return Err("Asset outside download size limit".into())}
            let url=validate_asset_url(k,tag,a)?;
            let mut r=c.get(url).send().await.map_err(|e|e.to_string())?;
            if !r.status().is_success(){return Err(format!("Asset HTTP {}",r.status()))}
            let mut b=Vec::new();while let Some(chunk)=r.chunk().await.map_err(|e|e.to_string())?{if b.len()+chunk.len()>MAX_RELEASE_ASSET as usize||b.len()+chunk.len()>a.size as usize{return Err("Asset exceeds declared size or download limit".into())}b.extend_from_slice(&chunk);}
            if b.len() as u64!=a.size{return Err("Asset size mismatch".into())}
            let digest=format!("{:x}",Sha256::digest(&b));
            let verified=if let Some(expected)=&a.digest{if expected.to_ascii_lowercase()!=format!("sha256:{digest}"){return Err("Publisher asset digest mismatch or unsupported digest".into())}true}else{false};
    Ok((b,digest,verified))
}
async fn inspect_assets(k:&str,tag:&str,assets:&[Asset],scope:Option<&[AssetMapping]>)->Result<ReleaseInspection,String>{
    const MAX:u64=MAX_RELEASE_ASSET;
    let c=release_asset_client()?;
    let mut inspected=Vec::new();let mut warnings=Vec::new();let mut count=0;let mut budget=0u64;
    for a in assets.iter().filter(|a|a.name.to_ascii_lowercase().ends_with(".zip")&&scope.is_none_or(|m|m.iter().any(|x|x.asset==a.name))){
        let declared=scope.map(|m|m.iter().filter(|x|x.asset==a.name).filter_map(|x|x.member.clone()).collect::<Vec<_>>());
        if a.size>MAX||count>=64||budget.saturating_add(a.size)>crate::limits::BATCH{warnings.push(format!("{}: inspection budget exceeded",a.name));continue}
        count+=1;budget=budget.saturating_add(a.size);
        let result:Result<InspectedAsset,String>=async{
            let (b,digest,verified)=download_release_asset(&c,k,tag,a).await?;
            let framework=k=="open-hmg/hmg-api"&&scope.is_some_and(|m|m.iter().any(|x|x.asset==a.name&&x.format=="framework-update"));
            let inspection=tauri::async_runtime::spawn_blocking(move||{
                if framework{let c=crate::archive::framework_update(&b)?.ok_or("Not a recognized framework update")?;Ok(crate::archive::Inspection{format:"framework update candidate".into(),candidates:vec![c],warnings:vec!["Structural recognition only; publisher signature and compatibility not verified.".into()]})}
                else{crate::archive::inspect_selected(&b,declared.as_deref())}
            }).await.map_err(|e|e.to_string())??;
            Ok(InspectedAsset{asset:a.name.clone(),tag:tag.to_owned(),asset_sha256:digest,publisher_digest_verified:verified,format:inspection.format,candidates:inspection.candidates,warnings:inspection.warnings})
        }.await;
        match result{
            Ok(a)=>{
                for w in &a.warnings{if w!="Structural recognition only; publisher signature and compatibility not verified."{warnings.push(format!("{}: {w}",a.asset));}}
                if let Some(mappings)=scope{
                    for m in mappings.iter().filter(|m|m.asset==a.asset){
                        let path=m.member.as_deref().unwrap_or("(archive root)");
                        if !a.candidates.iter().any(|c|c.path==path){warnings.push(format!("{}: declared member {path} not recognized",a.asset));}
                    }
                }
                inspected.push(a);
            },Err(e)=>warnings.push(format!("{}: {e}",a.name))
        }
    }
    if count==0{warnings.push("No eligible ZIP assets found".into());}
    let (preferred,issues)=preferred_candidates(&inspected);warnings.extend(issues);
    if !warnings.is_empty(){warnings.push("Inspection incomplete or ambiguous; do not treat preferred candidates as an approved transfer plan.".into());}
    Ok(ReleaseInspection{assets:inspected,preferred,warnings})
}

fn discover_packages_from_inspections(source:&mut Source){
    if source.publisher_manifest||source.imported_snapshot{return}
    let template=source.packages.first().cloned();
    let mut found=std::collections::BTreeMap::<String,Package>::new();
    let mut releases=source.discovery.as_ref().map(|d|d.releases.clone()).unwrap_or_default();
    releases.sort_by(|a,b|b.published_at.cmp(&a.published_at).then(a.tag_name.cmp(&b.tag_name)));
    for r in &releases{
        let Some(cache)=source.inspections.get(&r.tag_name)else{continue};
        if !cache_matches(source,r,cache)||!cache.result.warnings.is_empty(){continue}
        for p in &cache.result.preferred{
            if !Relation::Text(p.id.clone()).validate()||p.id.chars().any(char::is_whitespace){continue}
            let Some(c)=cache.result.assets.iter().find(|a|a.asset==p.asset).and_then(|a|a.candidates.iter().find(|c|c.path==p.path&&c.sha256==p.sha256))else{continue};
            found.entry(c.id.clone()).or_insert_with(||Package{id:c.id.clone(),name:c.name.clone(),author:if c.authors.is_empty(){None}else{Some(c.authors.join(", "))},fork_by:template.as_ref().and_then(|p|p.fork_by.clone()),upstream_repository:template.as_ref().and_then(|p|p.upstream_repository.clone()),internal_id:Some(c.id.clone()),requires:vec![],conflicts:vec![],replaces:vec![],description:template.as_ref().and_then(|p|p.description.clone()),long_description:None,preferred_artwork:None,icon:None,tile:None,previews:NumberedPreviews::default()});
        }
    }
    if !found.is_empty(){
        source.packages=found.into_values().take(256).collect();
        if let Some(d)=&mut source.discovery{d.status="inspection_discovered".into();d.message="Packages recognized from published ZIP contents; older releases may need inspection. Signatures not verified.".into();}
    }
}
async fn auto_inspect_latest(source:&mut Source){
    let mut releases=source.discovery.as_ref().map(|d|d.releases.clone()).unwrap_or_default();
    releases.sort_by(|a,b|b.published_at.cmp(&a.published_at).then(a.tag_name.cmp(&b.tag_name)));
    // At most one release per channel per source; declared scope excludes unrelated ZIPs.
    for prerelease in [false,true]{
        let Some(r)=releases.iter().find(|r|r.prerelease==prerelease&&r.assets.iter().any(|a|a.name.to_ascii_lowercase().ends_with(".zip"))&&inspection_scope(source,&r.tag_name).is_none_or(|m|!m.is_empty()))else{continue};
        if source.inspections.get(&r.tag_name).is_some_and(|c|cache_matches(source,r,c)&&c.result.warnings.is_empty()){continue}
        let scope=inspection_scope(source,&r.tag_name);
        match inspect_assets(&source.key,&r.tag_name,&r.assets,scope.as_deref()).await{
            Ok(mut result)=>{validate_declared_identities(source,scope.as_deref(),&mut result);source.inspections.insert(r.tag_name.clone(),CachedInspection{assets:r.assets.clone(),scope,result});},
            Err(e)=>{if let Some(d)=&mut source.discovery{d.warnings.push(format!("Automatic inspection {}: {e}",r.tag_name));}}
        }
    }
    discover_packages_from_inspections(source);
}

#[derive(Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
pub struct PlanRequest{pub repository:String,pub package_id:String,pub tag:String}
#[derive(Debug,Serialize)]
pub(crate) struct ResolvedTransfer{
    pub(crate) repository:String,pub(crate) tag:String,pub(crate) asset:String,pub(crate) asset_sha256:String,pub(crate) member:Option<String>,
    pub(crate) id:String,pub(crate) version:String,pub(crate) sha256:String,
    #[serde(skip)] pub(crate) asset_metadata:Asset,
    pub(crate) bundle:Option<crate::dependency_review::BundleKey>,
    #[serde(skip)] pub(crate) requires:Vec<Relation>,
    #[serde(skip)] pub(crate) conflicts:Vec<Relation>,
    #[serde(skip)] pub(crate) hmgapi:String,
}
impl ResolvedTransfer{
 pub(crate) fn review_package(&self)->crate::dependency_review::Package{
  use crate::dependency_review::{Package,Origin};
  Package{id:self.id.clone(),version:self.version.clone(),sha256:self.sha256.clone(),
   origin:Some(Origin{repository:self.repository.clone(),bundle:self.bundle.clone(),member:self.member.clone()}),
   requires:self.requires.clone(),conflicts:self.conflicts.clone(),selected:true}
 }
}
pub(crate) fn transfer_candidates(store:&SourceStore,requests:&[PlanRequest],_global_preference:&str)->Result<(Vec<crate::transfer_plan::Incoming>,Vec<ResolvedTransfer>),String>{
    let guard=store.0.lock().map_err(|e|e.to_string())?;
    let state=read(&guard)?;
    let mut choices=Vec::new();let mut seen=HashSet::new();
    for request in requests{
        let key=key(&format!("https://github.com/{}",request.repository))?;
        if !seen.insert((key,request.package_id.clone())){return Err("Duplicate package selection".into())}
        let alternatives=transfer_candidate(&state,request,_global_preference).map_err(|e|format!("{}/{} @ {}: {e}",request.repository,request.package_id,request.tag))?;
        choices.push(alternatives);
    }
    let review_choices:Vec<Vec<_>>=choices.iter().map(|xs|xs.iter().map(|(_,r)|r.review_package()).collect()).collect();
    let picks=crate::dependency_review::bundle_choices(&review_choices);
    let mut incoming=Vec::new();let mut resolved=Vec::new();
    for (mut options,pick) in choices.into_iter().zip(picks){let (i,r)=options.swap_remove(pick);incoming.push(i);resolved.push(r);}
    Ok((incoming,resolved))
}
fn transfer_candidate(state:&State,request:&PlanRequest,global_preference:&str)->Result<Vec<(crate::transfer_plan::Incoming,ResolvedTransfer)>,String>{
    use crate::transfer_plan::{Incoming,Intent};
    let k=key(&format!("https://github.com/{}",request.repository))?;
    let s=state.sources.iter().find(|s|s.key==k&&s.enabled).ok_or("Unknown or disabled source")?;
    let p=s.packages.iter().find(|p|p.id==request.package_id).ok_or("Unknown package")?;
    let d=s.discovery.as_ref().ok_or("No release discovery")?;
    if d.status=="release_error"||d.status=="mapping_error"{return Err("Refresh or correct repository metadata".into())}
    let r=d.releases.iter().find(|r|r.tag_name==request.tag&&!r.draft).ok_or("Unknown published release")?;
    let cache=s.inspections.get(&r.tag_name).ok_or("Inspect this release first")?;
    if !cache_matches(s,r,cache)||!cache.result.warnings.is_empty(){return Err("Inspection stale or incomplete".into())}
    let id=p.internal_id.as_deref().unwrap_or(&p.id);
    let mappings:Vec<_>=d.mappings.iter().filter(|m|m.package==p.id&&m.tag==r.tag_name).collect();
    let mut candidates=Vec::new();
    for a in &cache.result.assets{
        for c in &a.candidates{
            if c.id!=id{continue}
            if (s.publisher_manifest||s.imported_snapshot)&&!mappings.iter().any(|m|m.asset==a.asset&&m.member.as_deref().unwrap_or("(archive root)")==c.path){continue}
            if !cache.result.preferred.iter().any(|x|x.id==c.id&&x.version==c.version&&x.sha256==c.sha256){continue}
            candidates.push((a,c));
        }
    }
    if candidates.is_empty(){return Err("No inspected artifact matches this package".into())}
    let unique:HashSet<_>=candidates.iter().map(|(_,c)|(&c.version,&c.sha256)).collect();
    if unique.len()!=1{return Err("Multiple distinct builds in this release; review manually".into())}
    candidates.sort_by_key(|(a,c)|(if c.path=="(archive root)"{0}else if a.candidates.len()==1{1}else{2},a.asset.clone(),c.path.clone()));
    // Historical/manual choice is always protected when preferred status is unknown.
    let preferred={
        let mut eligible:Vec<_>=d.releases.iter().filter(|r|!r.draft).filter(|r|{
            if s.publisher_manifest||s.imported_snapshot{
                // A failed inspection does not make an older declared release preferred.
                d.mappings.iter().any(|m|m.package==p.id&&m.tag==r.tag_name)
            }else if let Some(cache)=s.inspections.get(&r.tag_name){
                cache.result.warnings.is_empty()&&cache_matches(s,r,cache)&&cache.result.assets.iter().any(|a|a.candidates.iter().any(|c|c.id==id&&cache.result.preferred.iter().any(|x|x.id==c.id&&x.version==c.version&&x.sha256==c.sha256)))
            }else{false}
        }).collect();
        eligible.sort_by(|a,b|b.published_at.cmp(&a.published_at).then(a.tag_name.cmp(&b.tag_name)));
        eligible.first().map(|r|r.tag_name.clone())
    };
    let mut alternatives=Vec::new();
    for (a,c) in candidates{
        let filename=if c.path=="(archive root)"{a.asset.clone()}else{c.path.rsplit('/').next().ok_or("Missing member filename")?.to_owned()};
        let member=if c.path=="(archive root)"{None}else{Some(c.path.clone())};
        let distinct:HashSet<_>=a.candidates.iter().map(|x|&x.id).collect();
        let declared_bundle=if s.publisher_manifest||s.imported_snapshot{mappings.iter().any(|m|m.asset==a.asset&&m.format=="bundle"&&m.member==member)}else{a.format=="bundle candidate"};
        let bundle=if declared_bundle&&member.is_some()&&distinct.len()>1{
            Some(crate::dependency_review::BundleKey{repository:k.clone(),tag:r.tag_name.clone(),asset:a.asset.clone(),asset_sha256:a.asset_sha256.clone()})
        }else{None};
        let metadata=r.assets.iter().find(|x|x.name==a.asset).ok_or("Inspected asset no longer published")?.clone();
        let origin=ResolvedTransfer{repository:k.clone(),tag:r.tag_name.clone(),asset:a.asset.clone(),asset_sha256:a.asset_sha256.clone(),member,id:c.id.clone(),version:c.version.clone(),sha256:c.sha256.clone(),asset_metadata:metadata,bundle,
            requires:p.requires.iter().chain(&c.requires).cloned().collect(),conflicts:p.conflicts.iter().chain(&c.conflicts).cloned().collect(),hmgapi:c.hmgapi.clone()};
        alternatives.push((Incoming{filename,id:c.id.clone(),version:c.version.clone(),sha256:c.sha256.clone(),bytes:c.bytes as u64,intent:if preferred.as_deref()==Some(r.tag_name.as_str()){Intent::AddPreferred}else{Intent::AddHistorical},supersedes:None},origin));
    }
    Ok(alternatives)
}

#[cfg(test)]
mod renamed_catalog_tests{
 use super::*;
 #[test]fn exact_legacy_catalog_migrates_without_redirects(){
  assert_eq!(canonical_community_origin(LEGACY_COMMUNITY_MANIFEST),COMMUNITY_MANIFEST);
  assert_eq!(canonical_community_origin(COMMUNITY_MANIFEST),COMMUNITY_MANIFEST);
  let unrelated="https://example.com/HMG-API-Utilities/Custom-Manifests/Spark-Repositories.json";assert_eq!(canonical_community_origin(unrelated),unrelated);
 }
}
