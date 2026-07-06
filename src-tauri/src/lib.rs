mod commands;
mod state;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(state::DesktopState::default())
        .invoke_handler(tauri::generate_handler![
            commands::desktop_status,
            commands::desktop_load_connections,
            commands::desktop_save_connections,
            commands::desktop_search,
            commands::desktop_around,
            commands::desktop_tail_snapshot,
            commands::desktop_clear_index,
            commands::desktop_rebuild_index,
            commands::desktop_pick_files,
            commands::desktop_pick_directory,
            commands::desktop_add_files,
            commands::desktop_add_directory,
            commands::desktop_add_paths,
            commands::desktop_clear_workspace,
            commands::desktop_remove_file,
            commands::desktop_remove_directory,
            commands::desktop_update_directory,
        ])
        .run(tauri::generate_context!())
        .expect("failed to run LogSearch desktop app");
}
