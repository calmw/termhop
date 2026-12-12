use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::Mutex;

use base64::Engine;
use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use tauri::{AppHandle, Emitter, State};

use crate::db::{self, Db};

enum Cmd {
    Data(Vec<u8>),
    Resize(u16, u16),
    Close,
}

#[derive(Default)]
pub struct Hub {
    txs: Mutex<HashMap<String, std::sync::mpsc::Sender<Cmd>>>,
}

#[tauri::command]
pub fn term_open_local(
    app: AppHandle,
    hub: State<Hub>,
    id: String,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    let mut cmd = CommandBuilder::new(shell);
    cmd.env("TERM", "xterm-256color");
    if let Some(home) = dirs::home_dir() {
        cmd.cwd(home);
    }
    open_session(&app, &hub, &id, cmd, cols, rows, None)
}

#[tauri::command]
pub fn term_open_ssh(
    app: AppHandle,
    db: State<Db>,
    hub: State<Hub>,
    id: String,
    host_id: String,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    let host = {
        let hosts = db::list_hosts(&db)?;
        hosts
            .into_iter()
            .find(|host| host.id == host_id)
            .ok_or("找不到这台主机")?
    };
    let mut cmd = CommandBuilder::new("ssh");
    cmd.arg("-tt");
    cmd.arg("-p");
    cmd.arg(host.port.to_string());
    cmd.arg("-o");
    cmd.arg("StrictHostKeyChecking=accept-new");
    let password = if host.auth_method == "password" {
        cmd.arg("-o");
        cmd.arg("PreferredAuthentications=password,keyboard-interactive");
        cmd.arg("-o");
        cmd.arg("PubkeyAuthentication=no");
        let secret = host.password.clone();
        if secret.is_empty() { None } else { Some(secret) }
    } else {
        let key_path = expand_tilde(host.key_path.trim());
        if !key_path.is_empty() {
            cmd.arg("-i");
            cmd.arg(&key_path);
            cmd.arg("-o");
            cmd.arg("IdentitiesOnly=yes");
        }
        cmd.arg("-o");
        cmd.arg("PreferredAuthentications=publickey");
        None
    };
    cmd.arg(format!("{}@{}", host.username, host.hostname));
    cmd.env("TERM", "xterm-256color");
    open_session(&app, &hub, &id, cmd, cols, rows, password)?;
    let _ = db::touch_connected(&db, &host_id);
    Ok(())
}

#[tauri::command]
pub fn term_write(hub: State<Hub>, id: String, data: String) -> Result<(), String> {
    send(&hub, &id, Cmd::Data(data.into_bytes()))
}

#[tauri::command]
pub fn term_resize(hub: State<Hub>, id: String, cols: u16, rows: u16) -> Result<(), String> {
    if cols < 2 || rows < 2 {
        return Ok(());
    }
    send(&hub, &id, Cmd::Resize(cols, rows))
}

#[tauri::command]
pub fn term_close(hub: State<Hub>, id: String) -> Result<(), String> {
    let tx = {
        let mut txs = hub.txs.lock().map_err(|err| err.to_string())?;
        txs.remove(&id)
    };
    if let Some(tx) = tx {
        let _ = tx.send(Cmd::Close);
    }
    Ok(())
}

fn open_session(
    app: &AppHandle,
    hub: &Hub,
    id: &str,
    cmd: CommandBuilder,
    cols: u16,
    rows: u16,
    password: Option<String>,
) -> Result<(), String> {
    term_close_id(hub, id);
    let tx = spawn_pty(app.clone(), id.to_string(), cmd, cols, rows, password)?;
    hub.txs
        .lock()
        .map_err(|err| err.to_string())?
        .insert(id.to_string(), tx);
    Ok(())
}

fn term_close_id(hub: &Hub, id: &str) {
    let tx = hub
        .txs
        .lock()
        .ok()
        .and_then(|mut txs| txs.remove(id));
    if let Some(tx) = tx {
        let _ = tx.send(Cmd::Close);
    }
}

fn send(hub: &Hub, id: &str, cmd: Cmd) -> Result<(), String> {
    let txs = hub.txs.lock().map_err(|err| err.to_string())?;
    let Some(tx) = txs.get(id) else {
        return Ok(());
    };
    tx.send(cmd).map_err(|_| "会话已经结束".to_string())
}

fn spawn_pty(
    app: AppHandle,
    id: String,
    cmd: CommandBuilder,
    cols: u16,
    rows: u16,
    password: Option<String>,
) -> Result<std::sync::mpsc::Sender<Cmd>, String> {
    let cols = cols.max(2);
    let rows = rows.max(2);
    let system = native_pty_system();
    let pair = system
        .openpty(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|err| err.to_string())?;
    let child = pair
        .slave
        .spawn_command(cmd)
        .map_err(|err| format!("无法启动会话: {err}"))?;
    drop(pair.slave);
    let mut reader = pair
        .master
        .try_clone_reader()
        .map_err(|err| err.to_string())?;
    let mut writer = pair.master.take_writer().map_err(|err| err.to_string())?;

    let (tx, rx) = std::sync::mpsc::channel();
    let prompt_tx = tx.clone();
    let app_reader = app.clone();
    let id_reader = id.clone();
    std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        let mut password = password;
        let mut tail = String::new();
        loop {
            match reader.read(&mut buf) {
                Ok(0) | Err(_) => {
                    let _ = app_reader.emit(&format!("term-exit-{id_reader}"), ());
                    break;
                }
                Ok(size) => {
                    if password.is_some() {
                        tail.push_str(&String::from_utf8_lossy(&buf[..size]));
                        if tail.len() > 160 {
                            tail = tail.split_off(tail.len() - 160);
                        }
                        if tail.to_ascii_lowercase().contains("password:") {
                            if let Some(secret) = password.take() {
                                let _ = prompt_tx.send(Cmd::Data(format!("{secret}\r").into_bytes()));
                            }
                        }
                    }
                    let payload = base64::engine::general_purpose::STANDARD.encode(&buf[..size]);
                    let _ = app_reader.emit(&format!("term-data-{id_reader}"), payload);
                }
            }
        }
    });

    std::thread::spawn(move || {
        let master = pair.master;
        let mut child = child;
        while let Ok(cmd) = rx.recv() {
            match cmd {
                Cmd::Data(bytes) => {
                    if writer.write_all(&bytes).is_err() {
                        break;
                    }
                    let _ = writer.flush();
                }
                Cmd::Resize(cols, rows) => {
                    if cols >= 2 && rows >= 2 {
                        let _ = master.resize(PtySize {
                            rows,
                            cols,
                            pixel_width: 0,
                            pixel_height: 0,
                        });
                    }
                }
                Cmd::Close => {
                    let _ = child.kill();
                    break;
                }
            }
        }
    });

    Ok(tx)
}

fn expand_tilde(path: &str) -> String {
    let Some(rest) = path.strip_prefix("~/") else {
        if path == "~" {
            return dirs::home_dir()
                .map(|home| home.to_string_lossy().to_string())
                .unwrap_or_else(|| path.to_string());
        }
        return path.to_string();
    };
    match dirs::home_dir() {
        Some(home) => format!("{}/{rest}", home.to_string_lossy()),
        None => path.to_string(),
    }
}
