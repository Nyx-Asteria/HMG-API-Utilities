//! Shared resource ceilings for package handling, not HMG-API requirements.
pub(crate) const MIB:u64=1024*1024;
pub(crate) const GIB:u64=1024*MIB;
pub(crate) const RELEASE:u64=512*MIB;
pub(crate) const PACKAGE:u64=256*MIB;
pub(crate) const BATCH:u64=2*GIB;
pub(crate) const EXPANDED:u64=4*GIB;
pub(crate) const PACKAGES:usize=256;
pub(crate) const RECOVERY:u64=5*GIB;
pub(crate) const INTENT:u64=512*1024;
#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn budget_relationships(){assert!(PACKAGE<=RELEASE&&RELEASE<=BATCH&&BATCH<RECOVERY&&EXPANDED>=RELEASE);assert_eq!(PACKAGES,256);}
}
