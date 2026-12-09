//! Which modules are on. The choice is saved as a setting per module; a module the user
//! never changed uses its own default.

use handyman_module::Registry;
use handyman_store::{Result, Store};

fn key(id: &str) -> String {
    format!("module.{id}.on")
}

/// Whether a module is on. Unknown ids are off.
pub fn is_on(store: &Store, registry: &Registry, id: &str) -> Result<bool> {
    let Some(module) = registry.get(id) else {
        return Ok(false);
    };
    Ok(match store.setting(&key(id))? {
        Some(value) => value == "true",
        None => module.info().on_by_default,
    })
}

/// Turns a module on or off.
pub fn set_on(store: &Store, id: &str, on: bool) -> Result<()> {
    store.set_setting(&key(id), if on { "true" } else { "false" })
}
