//! SSH helpers: a GitHub key, and servers from PEM files. Feature list section 1.5.
//!
//! This module adds a screen, not task actions: setting up a key or a server is something
//! you do once, by hand. It uses the SSH tools built into Windows (`ssh`, `ssh-keygen`,
//! `ssh-keyscan`, `ssh-add`) and changes only Handyman's own marked entries in the SSH
//! config, after backing it up. Private keys are never read or shown.

pub mod config;
mod helper;
mod output;
mod tools;

pub use helper::{
    Agent, GITHUB_NEW_KEY_PAGE, Github, Key, Overview, Server, ServerForm, SshHelper, Test, Tools, agent_turn_on,
    check_pem, copy_text, git_use_windows_ssh, open_github_page,
};

use handyman_module::{ActionInfo, Module, ModuleInfo};
use handyman_tasks::Step;

pub struct Ssh;

impl Module for Ssh {
    fn info(&self) -> ModuleInfo {
        ModuleInfo {
            id: "ssh",
            name: "SSH helpers",
            summary: "Sets up your GitHub SSH key, and adds servers from a .pem file so you can connect by a short name.",
            on_by_default: true,
            phase: 6,
        }
    }

    fn actions(&self) -> &'static [ActionInfo] {
        &[]
    }

    fn check_step(&self, step: &Step) -> Result<(), String> {
        Err(format!("SSH helpers has no action called \"{}\".", step.kind))
    }
}
