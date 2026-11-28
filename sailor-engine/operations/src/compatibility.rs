//! Compatibility is a declaration plus verified evidence, never inferred certification.
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Platform { Windows, Linux, Proton, SteamDeck, Mac, Web, Android, Ios }
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Integrity { Casual, ServerAuthoritative, ReplayVerified, ClientKernel { vendor: String, certified: Vec<Platform> } }
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum Support { Supported, RequiresVerification, Unsupported }
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Compatibility { pub platform: Platform, pub support: Support, pub reason: String }
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Evidence { pub runtime_tested: Vec<Platform>, pub authoritative_server: bool, pub replay_verifier: bool }
pub fn assess(platform: Platform, tier: &Integrity, evidence: &Evidence) -> Compatibility {
    let (support, reason) = match tier {
        Integrity::ClientKernel { certified, .. } if !certified.contains(&platform) => (Support::Unsupported, "Vendor has not certified this platform/translation layer"),
        Integrity::ServerAuthoritative if !evidence.authoritative_server => (Support::RequiresVerification, "An authoritative server has not been verified"),
        Integrity::ReplayVerified if !evidence.replay_verifier => (Support::RequiresVerification, "A server-side replay verifier has not been verified"),
        _ if !evidence.runtime_tested.contains(&platform) => (Support::RequiresVerification, "A real target runtime/controller/driver test is required"),
        _ => (Support::Supported, "Declared integrity dependencies and runtime evidence match"),
    };
    Compatibility { platform, support, reason: reason.into() }
}
pub fn matrix(tier: &Integrity, evidence: &Evidence) -> Vec<Compatibility> {
    [Platform::Windows, Platform::Linux, Platform::Proton, Platform::SteamDeck, Platform::Mac, Platform::Web, Platform::Android, Platform::Ios]
        .into_iter().map(|p| assess(p,tier,evidence)).collect()
}