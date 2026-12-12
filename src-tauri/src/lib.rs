mod db;
mod files;
mod forward;
mod serial;
mod sftp;
mod sshutil;
mod term;
mod vault;

use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let db = db::open().expect("无法打开 TermHop 数据库");
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(db)
        .manage(term::Hub::default())
        .manage(vault::Vault::default())
        .invoke_handler(tauri::generate_handler![
            db::hosts_list,
            db::hosts_save,
            db::hosts_delete,
            db::snippets_list,
            db::snippets_save,
            db::snippets_delete,
            files::list_dir,
            forward::forwards_list,
            forward::forwards_save,
            forward::forwards_delete,
            forward::forwards_start,
            forward::forwards_stop,
            serial::serial_list,
            serial::term_open_serial,
            sftp::sftp_list,
            sftp::sftp_mkdir,
            sftp::sftp_rename,
            sftp::sftp_remove,
            sftp::sftp_upload,
            sftp::sftp_download,
            sftp::sftp_read,
            sftp::sftp_write,
            term::term_open_local,
            term::term_open_ssh,
            term::term_write,
            term::term_resize,
            term::term_close,
            vault::vault_status,
            vault::vault_setup,
            vault::vault_unlock,
            vault::vault_lock,
            vault::vault_touch_enable,
            vault::vault_touch_unlock,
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
