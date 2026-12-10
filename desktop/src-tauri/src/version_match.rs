//! Conservative port of the existing frontend version matcher.
//! Unsupported ranges remain unknown, not satisfied.
use std::cmp::Ordering;
#[derive(Clone,Debug)]
struct Version { numbers:[u32;3], pre:Vec<String> }
fn valid_identifiers(s:&str)->bool{
 !s.is_empty()&&s.split('.').all(|x|!x.is_empty()&&x.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-'))
}
fn parse(s:&str)->Option<Version>{
 if s.len()>256{return None}
 let s=s.trim().strip_prefix('v').unwrap_or(s.trim());
 let s=match s.split_once('+'){Some((a,b)) if valid_identifiers(b)=>a,Some(_)=>return None,None=>s};
 let (core,pre)=match s.split_once('-'){Some((a,b)) if valid_identifiers(b)=>(a,b.split('.').map(str::to_owned).collect()),Some(_)=>return None,None=>(s,vec![])};
 let mut numbers=[0;3];let parts:Vec<_>=core.split('.').collect();
 if parts.is_empty()||parts.len()>3{return None}
 for (i,p) in parts.iter().enumerate(){if p.is_empty()||!p.bytes().all(|b|b.is_ascii_digit()){return None}let n=p.parse::<u32>().ok()?;if n>i32::MAX as u32{return None}numbers[i]=n;}
 Some(Version{numbers,pre})
}
fn numeric(s:&str)->bool{s=="0"||(!s.starts_with('0')&&!s.is_empty()&&s.bytes().all(|b|b.is_ascii_digit()))}
fn compare(a:&Version,b:&Version)->Ordering{
 let n=a.numbers.cmp(&b.numbers);if n!=Ordering::Equal{return n}
 match (a.pre.is_empty(),b.pre.is_empty()){
  (true,false)=>return Ordering::Greater,(false,true)=>return Ordering::Less,(true,true)=>return Ordering::Equal,_=>{}
 }
 for (x,y) in a.pre.iter().zip(&b.pre){
  if x==y{continue}
  let nx=numeric(x);let ny=numeric(y);
  return match (nx,ny){(true,true)=>x.len().cmp(&y.len()).then_with(||x.cmp(y)),(true,false)=>Ordering::Less,(false,true)=>Ordering::Greater,_=>x.cmp(y)};
 }
 a.pre.len().cmp(&b.pre.len())
}
pub(crate) fn compare_versions(a:&str,b:&str)->Option<Ordering>{Some(compare(&parse(a)?,&parse(b)?))}
pub(crate) fn satisfies(value:&str,range:Option<&str>)->Option<bool>{
 let r=range.unwrap_or("").trim();
 if r.is_empty()||r=="*"{return Some(true)}
 if r.len()>256{return None}
 let have=parse(value)?;let mut ok=true;
 for t in r.split_whitespace(){
  let (op,v)=[">=","<=",">","<","=","^","~"].into_iter().find_map(|op|t.strip_prefix(op).map(|v|(op,v))).unwrap_or(("=",t));
  let want=parse(v)?;let c=compare(&have,&want);
  ok &= match op{
   ">="=>c!=Ordering::Less,"<="=>c!=Ordering::Greater,">"=>c==Ordering::Greater,"<"=>c==Ordering::Less,"="=>c==Ordering::Equal,
   "^"=>c!=Ordering::Less&&have.numbers[0]==want.numbers[0]&&(want.numbers[0]!=0||have.numbers[1]==want.numbers[1]),
   "~"=>c!=Ordering::Less&&have.numbers[..2]==want.numbers[..2],_=>return None
  };
 }
 Some(ok)
}
#[cfg(test)]mod tests{use super::*;
 #[test]fn parity(){
  for (v,r,w) in [("2.1.0",">=2.0",Some(true)),("3.0.0","^2.0",Some(false)),("2.1.5","~2.1",Some(true)),("3.0.0",">=2.1 <3",Some(false)),("2.0.0-rc.10",">=2.0.0-rc.9",Some(true)),("2.0.0-rc.1",">=2.0.0",Some(false)),("0.2.4","^0.2.1",Some(true)),("0.3.0","^0.2.1",Some(false)),("0.0.2","^0.0.1",Some(true)),("1.1.0-beta.2",">=1.1.0-rc.1",Some(false)),("1.1.0","1.1",Some(true)),("release-main",">=1",None),("1.0","1.x",None),("1.0",">=2 nonsense",None),("1.1.0-rc.01",">1.1.0-rc.2",Some(true))]{assert_eq!(satisfies(v,Some(r)),w,"{v} {r}");}
 }
}
