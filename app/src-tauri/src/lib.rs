mod commands;

use std::path::PathBuf;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            // Seed asset scope with repo assets/photos so the default demo folder loads.
            let demo = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join("..")
                .join("assets")
                .join("photos");
            if demo.is_dir() {
                let _ = commands::allow_read_dir(
                    app.handle().clone(),
                    demo.to_string_lossy().to_string(),
                );
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_images,
            commands::export_keepers,
            commands::allow_read_dir,
            commands::demo_dir,
            commands::load_selection,
            commands::save_selection,
            commands::reject_file,
            commands::restore_file,
            commands::check_file,
            commands::read_photo_meta
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
