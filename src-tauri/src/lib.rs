mod appupdate;
mod auth;
mod config;
mod content;
mod error;
mod extras;
mod game;
mod ini;
mod index;
mod localserver;
mod minecraft;
mod modcheck;
mod msa;
mod panel;
mod prism;
mod serverplayers;
mod state;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(state::AppState::new())
        .setup(|app| {
            prism::start_monitor(app.handle().clone());
            appupdate::start(app.handle().clone());
            Ok(())
        })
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
            panel::panel_install_file,
            // Prism engine
            prism::prism_info,
            prism::running_instances,
            prism::stop_instance,
            // Minecraft accounts, skins & capes
            minecraft::mc_accounts,
            minecraft::mc_profile,
            minecraft::mc_skin_upload,
            minecraft::mc_skin_url,
            minecraft::mc_skin_reset,
            minecraft::mc_cape,
            msa::msa_start,
            msa::msa_cancel,
            msa::msa_remove,
            msa::msa_set_default,
            msa::msa_refresh,
            prism::mc_versions,
            prism::loader_versions,
            prism::list_instances,
            prism::create_instance,
            prism::rename_instance,
            prism::delete_instance,
            prism::open_instance_folder,
            prism::list_instance_content,
            prism::remove_instance_content,
            prism::toggle_instance_content,
            modcheck::check_mods,
            prism::launch_instance,
            prism::open_prism,
            // Planet Nation content
            content::install_content,
            content::install_modpack,
            content::cf_request,
            // Instance details (console, worlds, screenshots, picture, settings)
            game::game_log,
            game::list_logs,
            game::read_log,
            game::upload_log,
            // Maps, schematics, datapacks
            extras::install_map,
            extras::install_schematic,
            extras::list_schematics,
            extras::remove_schematic,
            extras::install_datapack,
            extras::list_datapacks,
            extras::remove_datapack,
            game::open_game_folder,
            game::list_worlds,
            game::list_screenshots,
            game::delete_screenshot,
            game::set_instance_icon,
            game::clear_instance_icon,
            game::get_global_settings,
            game::save_global_settings,
            game::get_instance_settings,
            game::save_instance_settings,
            game::change_instance_version,
            // Local servers (run on this computer)
            localserver::server_versions,
            localserver::create_local_server,
            localserver::list_local_servers,
            localserver::update_local_server,
            localserver::reinstall_local_server,
            localserver::delete_local_server,
            localserver::open_local_server_folder,
            localserver::get_server_properties,
            localserver::save_server_properties,
            localserver::get_proxy_config,
            localserver::save_proxy_config,
            localserver::copy_mods_to_server,
            localserver::start_local_server,
            localserver::stop_local_server,
            localserver::local_server_command,
            localserver::local_server_log,
            localserver::local_server_stats,
            localserver::lan_address,
            localserver::install_server_plugin,
            localserver::list_server_plugins,
            localserver::remove_server_plugin,
            localserver::toggle_server_plugin,
            localserver::get_server_icon,
            localserver::set_server_icon,
            localserver::list_server_backups,
            localserver::create_server_backup,
            localserver::restore_server_backup,
            localserver::delete_server_backup,
            serverplayers::server_players,
            serverplayers::server_player_action,
            panel::panel_write_file,
            panel::panel_read_file_base64,
            panel::panel_set_icon,
            // Launcher updates
            appupdate::app_update_status,
            appupdate::check_app_update,
            appupdate::install_app_update,
            appupdate::set_auto_update,
            appupdate::ack_app_update,
        ])
        .build(tauri::generate_context!())
        .expect("error while running PN Launcher")
        .run(|_app, event| {
            // Save and stop local servers before the launcher quits.
            if let tauri::RunEvent::Exit = event {
                localserver::stop_all_blocking();
            }
        });
}
