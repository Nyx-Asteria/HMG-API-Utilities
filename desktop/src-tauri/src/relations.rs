use serde::{Deserialize,Serialize};
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(untagged)]
pub enum Relation{Text(String),Object{ id:String,#[serde(default)] version:Option<String>,#[serde(default)] reason:Option<String>,#[serde(default,skip_serializing_if="Option::is_none")] repository:Option<String>,#[serde(default,skip_serializing_if="Option::is_none")] bundled:Option<bool> }}
impl Relation{
 pub fn parts(&self)->(&str,Option<&str>){match self{Self::Text(s)=>{let mut p=s.trim().splitn(2,char::is_whitespace);(p.next().unwrap_or(""),p.next().map(str::trim).filter(|v|!v.is_empty()))},Self::Object{id,version,..}=>(id.as_str(),version.as_deref())}}
 pub fn validate(&self)->bool{if let Self::Object{repository:Some(url),..}=self{if crate::sources::key(url).is_err(){return false}}let (id,v)=self.parts();!id.is_empty()&&id.len()<=128&&id.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-".contains(&b))&&v.is_none_or(|x|x.len()<=256&&!x.chars().any(char::is_control))}
}
#[cfg(test)]mod tests{use super::*;#[test]fn upstream_forms(){let r:Vec<Relation>=serde_json::from_str(r#"["hello-api ^1.0",{"id":"wireless-carplay-aa","version":">=2.2"}]"#).unwrap();assert_eq!(r[0].parts(),("hello-api",Some("^1.0")));assert!(r.iter().all(Relation::validate));}}
