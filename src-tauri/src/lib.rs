mod commands;
mod pi;
mod workspace;

use commands::AppState;
use tauri::Manager;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let prefs_path = app.path().app_config_dir()?.join("preferences.json");
            let bundled = app
                .path()
                .resource_dir()?
                .join("resources")
                .join("approval.mjs");
            let approval = if cfg!(debug_assertions) && !bundled.is_file() {
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("resources")
                    .join("approval.mjs")
            } else {
                bundled
            };
            app.manage(AppState::new(prefs_path, approval));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::choose_engine,
            commands::set_preferences,
            commands::open_workspace,
            commands::update_recent,
            commands::snapshot,
            commands::action,
            commands::attach_image,
        ])
        .build(tauri::generate_context!())
        .expect("could not build Pi Workspace")
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::ExitRequested { .. }) {
                tauri::async_runtime::block_on(app.state::<AppState>().shutdown());
            }
        });
}
