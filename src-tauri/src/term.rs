use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::Mutex;

use base64::Engine;
use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use tauri::{AppHandle, Emitter, State};

use crate::db::{self, Db};
use crate::sshutil::{self, Fill};

pub(crate) enum PipeCmd {
    Data(Vec<u8>),
    Resize(u16, u16),
    Close,
}

#[derive(Default)]
pub struct Hub {
    txs: Mutex<HashMap<String, std::sync::mpsc::Sender<PipeCmd>>>,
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
    open_session(&app, &hub, &id, cmd, cols, rows, Fill { password: None, totp: None })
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
    let host = db::host_for_connect(&db, &host_id)?;
    sshutil::require_unlocked(&host)?;
    let (args, fill) = sshutil::plan(&host);
    let mut cmd = CommandBuilder::new("ssh");
    cmd.arg("-tt");
    cmd.arg("-p");
    cmd.arg(host.port.to_string());
    sshutil::push_args(&mut cmd, &args);
    cmd.arg(sshutil::destination(&host));
    cmd.env("TERM", "xterm-256color");
    open_session(&app, &hub, &id, cmd, cols, rows, fill)?;
    let _ = db::touch_connected(&db, &host_id);
    Ok(())
}

#[tauri::command]
pub fn term_write(hub: State<Hub>, id: String, data: String) -> Result<(), String> {
    send(&hub, &id, PipeCmd::Data(data.into_bytes()))
}

#[tauri::command]
pub fn term_resize(hub: State<Hub>, id: String, cols: u16, rows: u16) -> Result<(), String> {
    if cols < 2 || rows < 2 {
        return Ok(());
    }
    send(&hub, &id, PipeCmd::Resize(cols, rows))
}

#[tauri::command]
pub fn term_close(hub: State<Hub>, id: String) -> Result<(), String> {
    let tx = {
        let mut txs = hub.txs.lock().map_err(|err| err.to_string())?;
        txs.remove(&id)
    };
    if let Some(tx) = tx {
        let _ = tx.send(PipeCmd::Close);
    }
    Ok(())
}

pub(crate) fn session_alive(hub: &Hub, id: &str) -> bool {
    hub.txs.lock().ok().and_then(|txs| txs.get(id).map(|_| true)).unwrap_or(false)
}

pub(crate) fn open_filled(
    app: &AppHandle,
    hub: &Hub,
    id: &str,
    cmd: CommandBuilder,
    cols: u16,
    rows: u16,
    fill: Fill,
) -> Result<(), String> {
    open_session(app, hub, id, cmd, cols, rows, fill)
}

pub(crate) fn adopt(hub: &Hub, id: &str, tx: std::sync::mpsc::Sender<PipeCmd>) -> Result<(), String> {
    term_close_id(hub, id);
    hub.txs.lock().map_err(|err| err.to_string())?.insert(id.to_string(), tx);
    Ok(())
}

fn open_session(
    app: &AppHandle,
    hub: &Hub,
    id: &str,
    mut cmd: CommandBuilder,
    cols: u16,
    rows: u16,
    fill: Fill,
) -> Result<(), String> {
    ensure_utf8_locale(&mut cmd);
    term_close_id(hub, id);
    let tx = spawn_pty(app.clone(), id.to_string(), cmd, cols, rows, fill)?;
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
        let _ = tx.send(PipeCmd::Close);
    }
}

fn send(hub: &Hub, id: &str, cmd: PipeCmd) -> Result<(), String> {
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
    fill: Fill,
) -> Result<std::sync::mpsc::Sender<PipeCmd>, String> {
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
        let mut fill = fill;
        let mut tail = String::new();
        loop {
            match reader.read(&mut buf) {
                Ok(0) | Err(_) => {
                    let _ = app_reader.emit(&format!("term-exit-{id_reader}"), ());
                    break;
                }
                Ok(size) => {
                    if fill.password.is_some() || fill.totp.is_some() {
                        tail.push_str(&String::from_utf8_lossy(&buf[..size]));
                        if tail.len() > 240 {
                            tail = tail.split_off(tail.len() - 240);
                        }
                        let lower = tail.to_ascii_lowercase();
                        if fill.password.is_some() && lower.contains("password:") {
                            if let Some(secret) = fill.password.take() {
                                let _ = prompt_tx.send(PipeCmd::Data(format!("{secret}\r").into_bytes()));
                            }
                        } else if fill.totp.is_some()
                            && (lower.contains("verification code") || lower.contains("one-time") || lower.contains("authenticator"))
                        {
                            if let Some(secret) = fill.totp.take() {
                                if let Ok(code) = crate::vault::totp_now(&secret) {
                                    let _ = prompt_tx.send(PipeCmd::Data(format!("{code}\r").into_bytes()));
                                }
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
                PipeCmd::Data(bytes) => {
                    if writer.write_all(&bytes).is_err() {
                        break;
                    }
                    let _ = writer.flush();
                }
                PipeCmd::Resize(cols, rows) => {
                    if cols >= 2 && rows >= 2 {
                        let _ = master.resize(PtySize {
                            rows,
                            cols,
                            pixel_width: 0,
                            pixel_height: 0,
                        });
                    }
                }
                PipeCmd::Close => {
                    let _ = child.kill();
                    break;
                }
            }
        }
    });

    Ok(tx)
}

fn ensure_utf8_locale(cmd: &mut CommandBuilder) {
    if effective_locale_is_utf8() {
        return;
    }
    let lang = preferred_utf8_locale();
    cmd.env("LANG", &lang);
    cmd.env("LC_CTYPE", &lang);
    if std::env::var("LC_ALL")
        .ok()
        .is_some_and(|value| !value.is_empty() && !is_utf8_locale(&value))
    {
        cmd.env("LC_ALL", &lang);
    }
}

fn effective_locale_is_utf8() -> bool {
    for key in ["LC_ALL", "LC_CTYPE", "LANG"] {
        if let Ok(value) = std::env::var(key) {
            if value.is_empty() {
                continue;
            }
            return is_utf8_locale(&value);
        }
    }
    false
}

fn is_utf8_locale(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    lower.contains("utf-8") || lower.contains("utf8")
}

fn preferred_utf8_locale() -> String {
    static CACHED: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    CACHED
        .get_or_init(|| {
            let mut candidates = Vec::new();
            if let Some(apple) = apple_locale() {
                candidates.push(locale_with_utf8(&apple));
            }
            candidates.push("C.UTF-8".into());
            candidates.push("en_US.UTF-8".into());
            let available = available_locales();
            candidates
                .into_iter()
                .find(|name| available.iter().any(|have| have == name))
                .unwrap_or_else(|| "en_US.UTF-8".into())
        })
        .clone()
}

fn locale_with_utf8(raw: &str) -> String {
    if is_utf8_locale(raw) {
        return raw.to_string();
    }
    let parts: Vec<&str> = raw.split(['_', '-']).filter(|part| !part.is_empty()).collect();
    let lang = parts.first().copied().unwrap_or("en");
    let region = parts.iter().rev().find(|part| {
        part.len() == 2 && part.chars().all(|ch| ch.is_ascii_alphabetic())
    });
    match region {
        Some(region) => format!("{lang}_{}.UTF-8", region.to_ascii_uppercase()),
        None => format!("{lang}.UTF-8"),
    }
}

fn apple_locale() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let output = std::process::Command::new("defaults")
            .args(["read", "-g", "AppleLocale"])
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let locale = String::from_utf8(output.stdout).ok()?;
        let locale = locale.trim();
        if locale.is_empty() {
            None
        } else {
            Some(locale.to_string())
        }
    }
    #[cfg(not(target_os = "macos"))]
    None
}

fn available_locales() -> Vec<String> {
    let Ok(output) = std::process::Command::new("locale").arg("-a").output() else {
        return Vec::new();
    };
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::locale_with_utf8;

    #[test]
    fn maps_apple_locale_to_utf8() {
        assert_eq!(locale_with_utf8("zh_CN"), "zh_CN.UTF-8");
        assert_eq!(locale_with_utf8("zh_Hans_CN"), "zh_CN.UTF-8");
        assert_eq!(locale_with_utf8("en_US.UTF-8"), "en_US.UTF-8");
    }
}

