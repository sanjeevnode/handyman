//! The SSH screen's commands. The work is in `handyman-mod-ssh`; these run it off the
//! main thread, since it starts `ssh` and friends and waits for them.

use handyman_mod_ssh::{Key, Overview, Server, ServerForm, SshHelper, Test};
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

fn helper() -> Result<SshHelper, String> {
    SshHelper::for_this_user().ok_or_else(|| "Windows didn't say where your user folder is.".to_string())
}

/// Runs SSH work on a blocking thread.
async fn off_main<T: Send + 'static>(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn ssh_overview() -> Result<Overview, String> {
    off_main(|| helper()?.overview()).await
}

#[tauri::command]
pub async fn ssh_github_create(email: String, passphrase: String) -> Result<Key, String> {
    off_main(move || helper()?.github_create(&email, &passphrase)).await
}

#[tauri::command]
pub async fn ssh_github_use(path: String) -> Result<Key, String> {
    off_main(move || helper()?.github_use(&path)).await
}

/// Copies the GitHub public key to the clipboard.
#[tauri::command]
pub async fn ssh_copy_public_key() -> Result<(), String> {
    off_main(|| {
        let key = helper()?.github_public_key()?;
        handyman_mod_ssh::copy_text(&key)
    })
    .await
}

#[tauri::command]
pub fn ssh_open_github() -> Result<(), String> {
    handyman_mod_ssh::open_github_page()
}

#[tauri::command]
pub async fn ssh_test(name: String) -> Result<Test, String> {
    off_main(move || helper()?.test(&name)).await
}

#[tauri::command]
pub async fn ssh_trust(name: String, fingerprints: Vec<String>) -> Result<Test, String> {
    off_main(move || helper()?.trust(&name, &fingerprints)).await
}

#[tauri::command]
pub async fn ssh_server_save(server: ServerForm, original: Option<String>) -> Result<Vec<Server>, String> {
    off_main(move || helper()?.server_save(&server, original.as_deref())).await
}

#[tauri::command]
pub async fn ssh_server_remove(name: String, delete_key: bool) -> Result<Vec<Server>, String> {
    off_main(move || helper()?.server_remove(&name, delete_key)).await
}

#[tauri::command]
pub fn ssh_open_terminal(name: String) -> Result<(), String> {
    helper()?.open_terminal(&name)
}

#[tauri::command]
pub fn ssh_add_to_agent() -> Result<(), String> {
    helper()?.add_to_agent()
}

/// Turns on Windows' SSH agent. Windows asks for an administrator's yes.
#[tauri::command]
pub async fn ssh_agent_on() -> Result<(), String> {
    off_main(handyman_mod_ssh::agent_turn_on).await
}

#[tauri::command]
pub async fn ssh_git_use_windows() -> Result<(), String> {
    off_main(handyman_mod_ssh::git_use_windows_ssh).await
}

/// Windows' Open box, for the server's PEM file. None when the user closes it.
#[tauri::command]
pub async fn ssh_pick_pem(app: AppHandle) -> Result<Option<String>, String> {
    off_main(move || {
        let picked = app
            .dialog()
            .file()
            .set_title("Pick the server's key")
            .add_filter("Key files", &["pem", "key", "cer"])
            .add_filter("All files", &["*"])
            .blocking_pick_file();
        Ok(picked
            .and_then(|file| file.into_path().ok())
            .map(|path| path.to_string_lossy().into_owned()))
    })
    .await
}
