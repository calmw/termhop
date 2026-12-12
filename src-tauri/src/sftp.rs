use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use serde::Serialize;
use uuid::Uuid;

use crate::db::{self, Db, Host};
use crate::sshutil::{self, Fill};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteEntry {
    pub name: String,
    pub path: String,
    pub kind: String,
    pub size: u64,
    pub modified: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteListing {
    pub path: String,
    pub entries: Vec<RemoteEntry>,
}

#[tauri::command]
pub fn sftp_list(db: tauri::State<Db>, host_id: String, path: String) -> Result<RemoteListing, String> {
    let host = connect_host(&db, &host_id)?;
    let remote = if path.trim().is_empty() { ".".to_string() } else { path };
    let output = run(&host, &[format!("ls -la {}", quote(&remote))])?;
    Ok(RemoteListing {
        path: remote.clone(),
        entries: parse_ls(&output, &remote),
    })
}

#[tauri::command]
pub fn sftp_mkdir(db: tauri::State<Db>, host_id: String, path: String) -> Result<(), String> {
    let host = connect_host(&db, &host_id)?;
    run(&host, &[format!("mkdir {}", quote(&path))])?;
    Ok(())
}

#[tauri::command]
pub fn sftp_rename(db: tauri::State<Db>, host_id: String, from: String, to: String) -> Result<(), String> {
    let host = connect_host(&db, &host_id)?;
    run(&host, &[format!("rename {} {}", quote(&from), quote(&to))])?;
    Ok(())
}

#[tauri::command]
pub fn sftp_remove(db: tauri::State<Db>, host_id: String, path: String, kind: String) -> Result<(), String> {
    let host = connect_host(&db, &host_id)?;
    let command = if kind == "folder" { "rmdir" } else { "rm" };
    run(&host, &[format!("{command} {}", quote(&path))])?;
    Ok(())
}

#[tauri::command]
pub fn sftp_upload(db: tauri::State<Db>, host_id: String, local_path: String, remote_dir: String) -> Result<(), String> {
    let host = connect_host(&db, &host_id)?;
    let name = std::path::Path::new(&local_path)
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .ok_or("无法识别本地文件名")?;
    let remote = join_remote(&remote_dir, &name);
    run(&host, &[format!("put {} {}", quote(&local_path), quote(&remote))])?;
    Ok(())
}

const MAX_EDIT_BYTES: usize = 1024 * 1024;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteFile {
    pub path: String,
    pub content: String,
}

#[tauri::command]
pub fn sftp_read(db: tauri::State<Db>, host_id: String, path: String) -> Result<RemoteFile, String> {
    let host = connect_host(&db, &host_id)?;
    let local = temp_path();
    let result = (|| {
        run(&host, &[format!("get {} {}", quote(&path), quote(&local.to_string_lossy()))])?;
        let bytes = std::fs::read(&local).map_err(|err| format!("无法读取临时文件: {err}"))?;
        Ok(RemoteFile { path, content: decode_editable(&bytes)? })
    })();
    let _ = std::fs::remove_file(&local);
    result
}

#[tauri::command]
pub fn sftp_write(db: tauri::State<Db>, host_id: String, path: String, content: String) -> Result<(), String> {
    if content.len() > MAX_EDIT_BYTES {
        return Err("文件超过 1 MB，不能在这里编辑".into());
    }
    let host = connect_host(&db, &host_id)?;
    let local = temp_path();
    let result = (|| {
        write_private(&local, content.as_bytes())?;
        run(&host, &[format!("put {} {}", quote(&local.to_string_lossy()), quote(&path))])?;
        Ok(())
    })();
    let _ = std::fs::remove_file(&local);
    result
}

#[tauri::command]
pub fn sftp_download(db: tauri::State<Db>, host_id: String, remote_path: String, local_dir: String) -> Result<(), String> {
    let host = connect_host(&db, &host_id)?;
    let name = remote_path.rsplit('/').next().filter(|name| !name.is_empty()).unwrap_or("download");
    let local = std::path::Path::new(&local_dir).join(name);
    run(&host, &[format!("get {} {}", quote(&remote_path), quote(&local.to_string_lossy()))])?;
    Ok(())
}

fn connect_host(db: &Db, host_id: &str) -> Result<Host, String> {
    let host = db::host_for_connect(db, host_id)?;
    sshutil::require_unlocked(&host)?;
    Ok(host)
}

fn run(host: &Host, commands: &[String]) -> Result<String, String> {
    let (args, fill) = sshutil::plan(host);
    let mut cmd = CommandBuilder::new("sftp");
    cmd.arg("-P");
    cmd.arg(host.port.to_string());
    sshutil::push_args(&mut cmd, &args);
    cmd.arg(sshutil::destination(host));
    let system = native_pty_system();
    let pair = system
        .openpty(PtySize { rows: 24, cols: 120, pixel_width: 0, pixel_height: 0 })
        .map_err(|err| err.to_string())?;
    let mut child = pair.slave.spawn_command(cmd).map_err(|err| format!("无法启动 sftp: {err}"))?;
    drop(pair.slave);
    let mut reader = pair.master.try_clone_reader().map_err(|err| err.to_string())?;
    let mut writer = pair.master.take_writer().map_err(|err| err.to_string())?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        loop {
            match reader.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(size) => {
                    if tx.send(buf[..size].to_vec()).is_err() {
                        break;
                    }
                }
            }
        }
    });
    let mut transcript = String::new();
    wait_prompt(&rx, &mut writer, &mut transcript, &fill, Duration::from_secs(20))?;
    let mut last = String::new();
    for command in commands {
        transcript.clear();
        writer.write_all(format!("{command}\r").as_bytes()).map_err(|err| err.to_string())?;
        writer.flush().map_err(|err| err.to_string())?;
        last = wait_prompt(&rx, &mut writer, &mut transcript, &Fill { password: None, totp: None }, Duration::from_secs(60))?;
    }
    let _ = writer.write_all(b"bye\r");
    let _ = child.kill();
    if last.to_ascii_lowercase().contains("no such file") || last.to_ascii_lowercase().contains("failure") || last.to_ascii_lowercase().contains("permission denied") {
        return Err(last.lines().find(|line| !line.trim().is_empty()).unwrap_or("sftp 失败").trim().to_string());
    }
    Ok(last)
}

fn wait_prompt(
    rx: &std::sync::mpsc::Receiver<Vec<u8>>,
    writer: &mut impl Write,
    transcript: &mut String,
    fill: &sshutil::Fill,
    timeout: Duration,
) -> Result<String, String> {
    let start = Instant::now();
    let mut password_sent = false;
    let mut totp_sent = false;
    while start.elapsed() < timeout {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(chunk) => {
                transcript.push_str(&String::from_utf8_lossy(&chunk));
                let lower = transcript.to_ascii_lowercase();
                if !password_sent {
                    if let Some(password) = &fill.password {
                        if lower.contains("password:") {
                            writer.write_all(format!("{password}\r").as_bytes()).map_err(|err| err.to_string())?;
                            writer.flush().map_err(|err| err.to_string())?;
                            password_sent = true;
                            continue;
                        }
                    }
                }
                if !totp_sent {
                    if let Some(secret) = &fill.totp {
                        if lower.contains("verification code") || lower.contains("one-time") || lower.contains("authenticator") {
                            let code = crate::vault::totp_now(secret)?;
                            writer.write_all(format!("{code}\r").as_bytes()).map_err(|err| err.to_string())?;
                            writer.flush().map_err(|err| err.to_string())?;
                            totp_sent = true;
                            continue;
                        }
                    }
                }
                if transcript.contains("sftp>") {
                    return Ok(transcript.clone());
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    Err("sftp 没有在时限内就绪".into())
}

fn parse_ls(text: &str, dir: &str) -> Vec<RemoteEntry> {
    let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let mut entries = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("sftp>") || line.starts_with("ls ") {
            continue;
        }
        let Some(kind_char) = line.chars().next() else { continue };
        if kind_char != 'd' && kind_char != '-' && kind_char != 'l' {
            continue;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        let Some(month_at) = tokens.iter().position(|token| months.contains(token)) else { continue };
        if month_at + 3 >= tokens.len() {
            continue;
        }
        let name = tokens[month_at + 3..].join(" ");
        let name = name.split(" -> ").next().unwrap_or(&name).to_string();
        if name == "." || name == ".." || name.is_empty() {
            continue;
        }
        let size = tokens.get(month_at.saturating_sub(1)).and_then(|token| token.parse().ok()).unwrap_or(0);
        let modified = tokens[month_at..month_at + 3].join(" ");
        entries.push(RemoteEntry {
            path: join_remote(dir, &name),
            name,
            kind: if kind_char == 'd' { "folder" } else { "file" }.into(),
            size,
            modified,
        });
    }
    entries
}

fn join_remote(dir: &str, name: &str) -> String {
    if dir == "." || dir.is_empty() {
        return name.to_string();
    }
    format!("{}/{}", dir.trim_end_matches('/'), name)
}

fn quote(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\\\""))
}

fn temp_path() -> PathBuf {
    std::env::temp_dir().join(format!("termhop-{}", Uuid::new_v4()))
}

fn decode_editable(bytes: &[u8]) -> Result<String, String> {
    if bytes.len() > MAX_EDIT_BYTES {
        return Err("文件超过 1 MB，不能在这里编辑".into());
    }
    if bytes.contains(&0) {
        return Err("这不是文本文件".into());
    }
    String::from_utf8(bytes.to_vec()).map_err(|_| "文件不是 UTF-8 文本".to_string())
}

fn write_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path).map_err(|err| format!("无法写入临时文件: {err}"))?;
    file.write_all(bytes).map_err(|err| format!("无法写入临时文件: {err}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::decode_editable;

    #[test]
    fn accepts_utf8_text() {
        assert_eq!(decode_editable("你好\n".as_bytes()).unwrap(), "你好\n");
    }

    #[test]
    fn rejects_binary() {
        assert!(decode_editable(b"hi\0there").is_err());
    }
}
