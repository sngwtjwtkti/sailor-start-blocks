//! CPU contract smoke only; not a claim of platform/biometric/live-service acceptance.
use crate::{Result,input::TextInput,locale::LocaleRules,compatibility::*};
pub fn run()->Result<serde_json::Value> {
    let mut text=TextInput::new(50);text.focus(true);text.preedit("にほん",Some((0,9)))?;text.commit("日本")?;
    let locale=LocaleRules::new("de-DE")?;
    Ok(serde_json::json!({"ime_committed":text.text,"number":locale.number(123456,2)?,
        "linux":matrix(&Integrity::ServerAuthoritative,&Evidence::default()),
        "live_services_verified":false,"biometric_hardware_verified":false,"platform_devices_verified":false}))
}