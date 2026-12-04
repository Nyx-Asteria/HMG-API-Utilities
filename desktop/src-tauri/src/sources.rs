use serde::{Deserialize, Serialize};
use std::{collections::HashSet, fs, io::Write, path::{Path,PathBuf}, sync::Mutex, time::Duration};
use reqwest::{Client, StatusCode, Url};

pub struct SourceStore(pub Mutex<PathBuf>);
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all="camelCase")]
struct Package {
    id: String, name: String,
    #[serde(default)] author: Option<String>,
    #[serde(default)] description: Option<String>,
    #[serde(default)] icon: Option<String>,
    #[serde(default)] tile: Option<String>,
    #[serde(default)] previews: Vec<String>,
}
#[derive(Debug, Deserialize)]
#[serde(rename_all="camelCase")]
struct Manifest {
    schema_version: u32,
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
fn key(input:&str)->Result<String,String>{
    let url=Url::parse(input.trim()).map_err(|_|"Enter a valid HTTPS GitHub repository URL")?;
    if url.scheme()!="https" || url.host_str()!=Some("github.com") || url.port().is_some() || !url.username().is_empty() || url.password().is_some() || url.query().is_some() || url.fragment().is_some() {return Err("Use a plain https://github.com/owner/repository URL".into())}
    let parts:Vec<_>=url.path().trim_end_matches('/').trim_start_matches('/').split('/').collect();
    if parts.len()!=2 || parts.iter().any(|s|s.is_empty() || *s=="." || *s==".." || !s.bytes().all(|b|b.is_ascii_alphanumeric() || b"._-".contains(&b))) {return Err("Expected GitHub owner and repository".into())}
    let repo=parts[1].strip_suffix(".git").unwrap_or(parts[1]);
    if repo.is_empty(){return Err("Missing repository name".into())}
    Ok(format!("{}/{}",parts[0],repo).to_ascii_lowercase())
}
fn parse_manifest(bytes:&[u8])->Result<Manifest,String>{
    let m:Manifest=serde_json::from_slice(bytes).map_err(|e|format!("Invalid Spark-Manifest.json: {e}"))?;
    if m.schema_version!=1 || m.packages.is_empty() || m.packages.len()>256 {return Err("Unsupported manifest schema or package count".into())}
    let mut ids=HashSet::new();
    for p in &m.packages {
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
struct Repo { full_name:String, name:String, description:Option<String>, owner:Owner }
#[derive(Deserialize)]
struct Owner { login:String }
async fn discover(k:&str)->Result<Source,String>{
    let c=Client::builder().user_agent("SPARK-desktop/0.1").timeout(Duration::from_secs(25)).redirect(reqwest::redirect::Policy::none()).build().map_err(|e|e.to_string())?;
    let r=c.get(format!("https://api.github.com/repos/{k}")).send().await.map_err(|e|format!("Network failure: {e}"))?;
    if !r.status().is_success(){return Err(status_error(r.status()))}
    let meta:Repo=serde_json::from_slice(&body(r).await?).map_err(|e|format!("Invalid repository metadata: {e}"))?;
    if meta.full_name.to_ascii_lowercase()!=k{return Err("Repository identity changed; add its current URL".into())}
    let r=c.get(format!("https://api.github.com/repos/{k}/contents/Spark-Manifest.json")).header("Accept","application/vnd.github.raw+json").send().await.map_err(|e|format!("Network failure: {e}"))?;
    let mut source=Source{key:k.into(),name:meta.name.clone(),enabled:true,publisher_manifest:false,packages:vec![],distribution:vec![],warning:None};
    if r.status()==StatusCode::NOT_FOUND{
        source.packages.push(Package{id:meta.name.to_ascii_lowercase(),name:meta.name,author:Some(meta.owner.login),description:meta.description,icon:None,tile:None,previews:vec![]});
    }else{
        if !r.status().is_success(){return Err(status_error(r.status()))}
        let m=parse_manifest(&body(r).await?)?;
        source.publisher_manifest=true; source.distribution=m.distribution;
        source.packages=m.packages.into_iter().map(|mut p|{if p.author.is_none(){p.author=m.author.clone().or_else(||Some(meta.owner.login.clone()));}if p.description.is_none(){p.description=meta.description.clone();}p}).collect();
    }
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
    let source=discover(&k).await?;
    let p=store.0.lock().map_err(|e|e.to_string())?;
    let mut state=read(&p)?;
    if state.sources.iter().any(|s|s.key==k){return Err("Repository already added".into())}
    state.sources.push(source);save(&p,&state)?;Ok(state.sources)
}
#[tauri::command]
pub async fn refresh_source(store:tauri::State<'_,SourceStore>,key:String)->Result<Vec<Source>,String>{
    let k=self::key(&format!("https://github.com/{key}"))?;
    let result=discover(&k).await;
    let p=store.0.lock().map_err(|e|e.to_string())?;let mut state=read(&p)?;
    let existing=state.sources.iter_mut().find(|s|s.key==k).ok_or("Repository no longer configured")?;
    match result{Ok(mut s)=>{s.enabled=existing.enabled;*existing=s},Err(e)=>existing.warning=Some(format!("Cached metadata — {e}"))}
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
