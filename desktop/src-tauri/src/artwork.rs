use std::{fs,io::{Read,Write},path::{Path,PathBuf},time::Duration};
use reqwest::{Client,Url};
use sha2::{Sha256,Digest};
use base64::{Engine as _,engine::general_purpose::STANDARD};
use tauri::Manager;
use crate::sources::{SourceStore,key,artwork_branch};

const MAX_BYTES:usize=4*1024*1024;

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
fn safe_component(s:&str)->String{
    // Always suffix a digest, avoiding reserved Windows device names, case collisions,
    // trailing dots and unsafe path components.
    let clean:String=s.chars().take(64).map(|c|if c.is_ascii_alphanumeric()||c=='-'||c=='_'{c}else{'_'}).collect();
    let hash=format!("{:x}",Sha256::digest(s.as_bytes()));
    format!("{clean}-{}",&hash[..10])
}
fn repository_dir(app:&tauri::AppHandle,k:&str)->Result<PathBuf,String>{
    let (owner,repo)=k.split_once('/').ok_or("Invalid repository identity")?;
    Ok(app.path().document_dir().map_err(|e|e.to_string())?.join("SPARK").join("Repositories").join(safe_component(owner)).join(safe_component(repo)))
}
fn read_library(path:&Path)->Option<Vec<u8>>{
    let meta=fs::symlink_metadata(path).ok()?;
    if !meta.is_file()||meta.file_type().is_symlink()||meta.len()>MAX_BYTES as u64{return None}
    #[cfg(windows)]{use std::os::windows::fs::MetadataExt;if meta.file_attributes()&0x400!=0{return None}}
    let mut b=Vec::new();fs::File::open(path).ok()?.take(MAX_BYTES as u64+1).read_to_end(&mut b).ok()?;
    if b.len() as u64!=meta.len(){return None}
    if validate_image(&b).is_ok(){Some(b)}else{None}
}
fn write_managed(path:&Path,b:&[u8])->Result<(),String>{
    let dir=path.parent().ok_or("Missing library directory")?;
    fs::create_dir_all(dir).map_err(|e|e.to_string())?;
    let mut f=tempfile::NamedTempFile::new_in(dir).map_err(|e|e.to_string())?;
    f.write_all(b).and_then(|_|f.as_file().sync_all()).map_err(|e|e.to_string())?;
    f.persist(path).map_err(|e|e.to_string())?;Ok(())
}
fn artwork_file(dir:&Path,id:&str,ext:&str)->PathBuf{dir.join(format!("{id}.{ext}"))}
fn existing_artwork(dir:&Path,id:&str)->Option<Vec<u8>>{
    for ext in ["png","jpg","webp"]{if let Some(b)=read_library(&artwork_file(dir,id,ext)){return Some(b)}}None
}
#[tauri::command]
pub fn sync_repository_manifest(app:tauri::AppHandle,store:tauri::State<'_,SourceStore>,repository:String)->Result<(),String>{
    let k=key(&format!("https://github.com/{repository}"))?;
    let data=crate::sources::repository_manifest_json(&store,&k)?;
    // The library copy is managed by SPARK; author exports remain separate.
    write_managed(&repository_dir(&app,&k)?.join("Spark-Manifest.json"),data.as_bytes())
}
#[tauri::command]
pub fn open_repository_folder(app:tauri::AppHandle,store:tauri::State<'_,SourceStore>,repository:String)->Result<(),String>{
    let k=key(&format!("https://github.com/{repository}"))?;
    artwork_branch(&store,&k)?;
    let dir=repository_dir(&app,&k)?;fs::create_dir_all(&dir).map_err(|e|e.to_string())?;
    #[cfg(target_os="windows")]
    {std::process::Command::new("explorer.exe").arg(&dir).spawn().map_err(|e|e.to_string())?;Ok(())}
    #[cfg(target_os="linux")]
    {std::process::Command::new("xdg-open").arg(&dir).spawn().map_err(|e|format!("Unable to open folder using xdg-open: {e}"))?;Ok(())}
    #[cfg(not(any(target_os="windows",target_os="linux")))]
    {Err("Folder opening is not supported on this platform".into())}
}
#[derive(serde::Serialize)]
pub struct Artwork{data:String,warning:Option<String>}
#[tauri::command]
pub async fn load_artwork(app:tauri::AppHandle,store:tauri::State<'_,SourceStore>,repository:String,package_id:String,kind:String,path:String,refresh:bool)->Result<Artwork,String>{
    let k=key(&format!("https://github.com/{repository}"))?;
    let branch=artwork_branch(&store,&k)?;
    let url=image_url(&k,branch.as_deref(),path.trim())?;
    if !["icon","tile","preview"].contains(&kind.as_str())||package_id.is_empty()||package_id.len()>128{return Err("Invalid artwork identity".into())}
    let dir=repository_dir(&app,&k)?.join("Assets").join(safe_component(&package_id));
    let hash=format!("{:x}",Sha256::digest(url.as_str().as_bytes()));
    let id=format!("{kind}-{}",&hash[..16]);
    let cached=existing_artwork(&dir,&id);
    if !refresh{if let Some(b)=&cached{return Ok(Artwork{data:as_data(b)?,warning:None})}}
    // Recover previously validated AppData artwork on demand without deleting old files.
    if cached.is_none()&&!refresh{
        let legacy=app.path().app_cache_dir().map_err(|e|e.to_string())?.join("artwork").join(format!("{hash}.img"));
        if let Some(b)=read_library(&legacy){
            let ext=match validate_image(&b)?{"image/png"=>"png","image/jpeg"=>"jpg",_=>"webp"};
            let warning=write_managed(&artwork_file(&dir,&id,ext),&b).err();
            return Ok(Artwork{data:as_data(&b)?,warning})
        }
    }
    let fetch=async{
        let c=Client::builder().user_agent("SPARK-desktop/0.1").timeout(Duration::from_secs(15)).redirect(reqwest::redirect::Policy::none()).build().map_err(|e|e.to_string())?;
        let mut r=c.get(url).header(reqwest::header::CACHE_CONTROL,"no-cache").send().await.map_err(|e|e.to_string())?;
        if !r.status().is_success(){return Err(format!("Artwork HTTP {}",r.status()))}
        let mut b=Vec::new();while let Some(chunk)=r.chunk().await.map_err(|e|e.to_string())?{if b.len()+chunk.len()>MAX_BYTES{return Err("Artwork exceeds 4 MiB".into())}b.extend_from_slice(&chunk);}
        let data=as_data(&b)?;
        let ext=match validate_image(&b)?{"image/png"=>"png","image/jpeg"=>"jpg",_=>"webp"};
        let warning=write_managed(&artwork_file(&dir,&id,ext),&b).err().map(|e|format!("Artwork library write failed: {e}"));
        if warning.is_none(){for old in ["png","jpg","webp"]{if old!=ext{let _=fs::remove_file(artwork_file(&dir,&id,old));}}}
        Ok(Artwork{data,warning})
    }.await;
    match fetch{Ok(a)=>Ok(a),Err(e)=>if let Some(b)=cached{Ok(Artwork{data:as_data(&b)?,warning:Some(format!("Cached artwork — {e}"))})}else{Err(e)}}
}
#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn paths(){assert_eq!(image_url("a/b",Some("main"),"assets/icon.png").unwrap().as_str(),"https://raw.githubusercontent.com/a/b/main/assets/icon.png");for p in ["../icon.png","/icon.png","http://example.com/icon.png","https://127.0.0.1/icon.png","https://raw.githubusercontent.com.evil/icon.png"]{assert!(image_url("a/b",Some("main"),p).is_err())}}
 #[test]fn valid_cache_roundtrip_and_corruption(){
  let temp=tempfile::tempdir().unwrap();let path=temp.path().join("icon.png");
  let mut png=std::io::Cursor::new(Vec::new());
  image::DynamicImage::new_rgba8(8,8).write_to(&mut png,image::ImageFormat::Png).unwrap();
  let bytes=png.into_inner();write_managed(&path,&bytes).unwrap();
  assert_eq!(read_library(&path),Some(bytes.clone()));
  assert!(as_data(&bytes).unwrap().starts_with("data:image/png;base64,"));
  fs::write(&path,b"not an image").unwrap();assert!(read_library(&path).is_none());
  write_managed(&path,&bytes).unwrap();assert_eq!(read_library(&path),Some(bytes));
 }
 #[test]fn invalid(){assert!(validate_image(b"<svg/>").is_err());assert!(validate_image(&[0;20]).is_err());}
}
