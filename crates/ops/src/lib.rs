//! Low-level operations every module shares: delete, move, rename, send to the Recycle Bin,
//! close apps, power actions and running a command. Modules decide *what* to do; this crate
//! does it carefully, the same way everywhere.
//!
//! Built from phase 2 of the plan. This crate does not depend on Tauri.
