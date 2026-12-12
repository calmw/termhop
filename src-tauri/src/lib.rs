mod db;
mod files;
mod term;

use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let db = db::open().expect("无法打开 TermHop 数据库");
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(db)
        .manage(term::Hub::default())
        .invoke_handler(tauri::generate_handler![
            db::hosts_list,
            db::hosts_save,
            db::hosts_delete,
            files::list_dir,
            term::term_open_local,
            term::term_open_ssh,
            term::term_write,
            term::term_resize,
            term::term_close,
        ])
        .setup(|app| {
            if let Some(window) = app.get_webview_window("main") {
                if let Ok(Some(monitor)) = window.primary_monitor() {
                    let origin = monitor.position();
                    let _ = window.set_position(tauri::PhysicalPosition::new(origin.x + 64, origin.y + 64));
                }
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
