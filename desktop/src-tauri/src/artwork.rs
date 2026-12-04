use std::{fs,io::Write,path::{Path,PathBuf},time::{Duration,SystemTime}};
use reqwest::{Client,Url};
use sha2::{Sha256,Digest};
use base64::{Engine as _,engine::general_purpose::STANDARD};
use tauri::Manager;
use crate::sources::{SourceStore,key,artwork_branch};

const MAX_BYTES:usize=4*1024*1024;
const MAX_CACHE_BYTES:u64=64*1024*1024;
const MAX_CACHE_FILES:usize=256;
const TTL:Duration=Duration::from_secs(24*60*60);
fn image_url(k:&str,branch:Option<&str>,path:&str)->Result<Url,String>{
    if path.len()>2048||path.is_empty(){return Err("Invalid artwork path length".into())}
    if let Ok(u)=Url::parse(path){
        // Explicit external links supported via the restricted public GitHub image hosts.
        // General public HTTPS hosting requires a separately reviewed network policy.
        if u.scheme()!="https"||!matches!(u.host_str(),Some("raw.githubusercontent.com"|"user-images.githubusercontent.com"|"private-user-images.githubusercontent.com"|"avatars.githubusercontent.com"))||!u.username().is_empty()||u.password().is_some()||u.port().is_some()||u.fragment().is_some(){return Err("Use repository-relative artwork or a supported GitHub HTTPS image URL".into())}
        return Ok(u)
    }
    let branch=branch.ok_or("Refresh repository to discover its default branch")?;
    if path.starts_with('/')||path.contains('\\')||path.contains('?')||path.contains('#')||path.split('/').any(|s|s.is_empty()||s=="."||s==".."||s.chars().any(char::is_control)){return Err("Artwork must use a safe repository-relative path".into())}
    let mut u=Url::parse("https://raw.githubusercontent.com/").map_err(|e|e.to_string())?;
    {let mut seg=u.path_segments_mut().map_err(|_|"Invalid URL")?;seg.pop_if_empty();for x in k.split('/'){seg.push(x);}for x in branch.split('/'){seg.push(x);}for x in path.split('/'){seg.push(x);}}
    Ok(u)
}
fn validate_image(b:&[u8])->Result<&'static str,String>{
    if b.len()>MAX_BYTES{return Err("Artwork exceeds 4 MiB".into())}
    let format=image::guess_format(b).map_err(|_|"Unsupported image format")?;
    let mime=match format{image::ImageFormat::Png=>"image/png",image::ImageFormat::Jpeg=>"image/jpeg",image::ImageFormat::WebP=>"image/webp",_=>return Err("Only PNG, JPEG and WebP artwork is supported".into())};
    let mut reader=image::ImageReader::with_format(std::io::Cursor::new(b),format);
    let mut limits=image::Limits::default();
    limits.max_image_width=Some(4096);limits.max_image_height=Some(4096);limits.max_alloc=Some(80*1024*1024);
    reader.limits(limits);
    let decoded=reader.decode().map_err(|e|format!("Invalid or oversized artwork: {e}"))?;
    if decoded.width()==0||decoded.height()==0{return Err("Empty artwork".into())}
    Ok(mime)
}
fn as_data(b:&[u8])->Result<String,String>{Ok(format!("data:{};base64,{}",validate_image(b)?,STANDARD.encode(b)))}
fn read_cache(path:&Path)->Option<(Vec<u8>,bool)>{
    let meta=fs::metadata(path).ok()?;
    if !meta.is_file()||meta.len()>MAX_BYTES as u64{return None}
    let fresh=meta.modified().ok().and_then(|x|SystemTime::now().duration_since(x).ok()).is_some_and(|age|age<TTL);
    let b=fs::read(path).ok()?;if validate_image(&b).is_ok(){Some((b,fresh))}else{None}
}
fn save_cache(dir:&Path,path:&Path,b:&[u8])->Result<(),String>{
    fs::create_dir_all(dir).map_err(|e|e.to_string())?;
    let mut f=tempfile::NamedTempFile::new_in(dir).map_err(|e|e.to_string())?;
    f.write_all(b).map_err(|e|e.to_string())?;f.persist(path).map_err(|e|e.to_string())?;
    let mut entries:Vec<_>=fs::read_dir(dir).map_err(|e|e.to_string())?.filter_map(Result::ok).filter_map(|x|{let p=x.path();if p.extension()?.to_str()?!="img"{return None}let m=x.metadata().ok()?;if !m.is_file(){return None}Some((m.modified().unwrap_or(SystemTime::UNIX_EPOCH),m.len(),p))}).collect();
    entries.sort_by_key(|x|x.0);
    let mut total:u64=entries.iter().map(|x|x.1).sum();let mut count=entries.len();
    for (_,size,p) in entries{if total<=MAX_CACHE_BYTES&&count<=MAX_CACHE_FILES{break}if p!=path&&fs::remove_file(p).is_ok(){total=total.saturating_sub(size);count-=1;}}
    Ok(())
}
#[derive(serde::Serialize)]
pub struct Artwork{data:String,warning:Option<String>}
#[tauri::command]
pub async fn load_artwork(app:tauri::AppHandle,store:tauri::State<'_,SourceStore>,repository:String,path:String)->Result<Artwork,String>{
    let k=key(&format!("https://github.com/{repository}"))?;
    let branch=artwork_branch(&store,&k)?;
    let url=image_url(&k,branch.as_deref(),path.trim())?;
    let dir:PathBuf=app.path().app_cache_dir().map_err(|e|e.to_string())?.join("artwork");
    let id=format!("{:x}",Sha256::digest(url.as_str().as_bytes()));
    let file=dir.join(format!("{id}.img"));
    let cached=read_cache(&file);
    if let Some((b,true))=&cached{return Ok(Artwork{data:as_data(b)?,warning:None})}
    let fetch=async{
        let c=Client::builder().user_agent("SPARK-desktop/0.1").timeout(Duration::from_secs(15)).redirect(reqwest::redirect::Policy::none()).build().map_err(|e|e.to_string())?;
        let mut r=c.get(url).send().await.map_err(|e|e.to_string())?;
        if !r.status().is_success(){return Err(format!("Artwork HTTP {}",r.status()))}
        let mut b=Vec::new();while let Some(chunk)=r.chunk().await.map_err(|e|e.to_string())?{if b.len()+chunk.len()>MAX_BYTES{return Err("Artwork exceeds 4 MiB".into())}b.extend_from_slice(&chunk);}
        let data=as_data(&b)?;let warning=save_cache(&dir,&file,&b).err().map(|e|format!("Artwork cache write failed: {e}"));
        Ok(Artwork{data,warning})
    }.await;
    match fetch{Ok(a)=>Ok(a),Err(e)=>if let Some((b,_))=cached{Ok(Artwork{data:as_data(&b)?,warning:Some(format!("Cached artwork — {e}"))})}else{Err(e)}}
}
#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn paths(){assert_eq!(image_url("a/b",Some("main"),"assets/icon.png").unwrap().as_str(),"https://raw.githubusercontent.com/a/b/main/assets/icon.png");for p in ["../icon.png","/icon.png","http://example.com/icon.png","https://127.0.0.1/icon.png","https://raw.githubusercontent.com.evil/icon.png"]{assert!(image_url("a/b",Some("main"),p).is_err())}}
 #[test]fn invalid(){assert!(validate_image(b"<svg/>").is_err());assert!(validate_image(&[0;20]).is_err());}
}
