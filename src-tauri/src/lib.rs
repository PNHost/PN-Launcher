mod auth;
mod config;
mod content;
mod error;
mod panel;
mod prism;
mod state;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(state::AppState::new())
        .invoke_handler(tauri::generate_handler![
            // Planet Nation account
            auth::pn_restore,
            auth::pn_user,
            auth::pn_login,
            auth::pn_logout,
            // Game panel
            panel::panel_status,
            panel::panel_connect,
            panel::panel_disconnect,
            panel::panel_request,
            panel::console_open,
            panel::console_send,
            panel::console_close,
            // Prism engine
            prism::prism_info,
            prism::mc_accounts,
            prism::mc_versions,
            prism::loader_versions,
            prism::list_instances,
            prism::create_instance,
            prism::rename_instance,
            prism::delete_instance,
            prism::open_instance_folder,
            prism::list_instance_content,
            prism::remove_instance_content,
            prism::launch_instance,
            prism::open_prism,
            // Planet Nation content
            content::install_content,
            content::install_modpack,
        ])
        .run(tauri::generate_context!())
        .expect("error while running PN Launcher");
}
