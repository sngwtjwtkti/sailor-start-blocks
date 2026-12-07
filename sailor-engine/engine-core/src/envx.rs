//! Settings lookup: process environment natively; a preset map in the browser (where there is no environment).
#[cfg(not(target_arch = "wasm32"))]
pub fn var(name: &str) -> Result<String, std::env::VarError> { std::env::var(name) }

#[cfg(target_arch = "wasm32")]
thread_local! { static PRESET: std::cell::RefCell<std::collections::HashMap<String, String>> = Default::default(); }
#[cfg(target_arch = "wasm32")]
pub fn var(name: &str) -> Result<String, std::env::VarError> { PRESET.with(|p| p.borrow().get(name).cloned()).ok_or(std::env::VarError::NotPresent) }
#[cfg(target_arch = "wasm32")]
pub fn set(name: &str, value: &str) { PRESET.with(|p| { p.borrow_mut().insert(name.into(), value.into()); }); }
