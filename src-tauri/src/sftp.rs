use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, PtySize};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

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
    pub mode: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteListing {
    pub path: String,
    pub entries: Vec<RemoteEntry>,
}

#[tauri::command]
pub async fn sftp_list(db: tauri::State<'_, Db>, host_id: String, path: String, ticket: u64) -> Result<RemoteListing, String> {
    let host = connect_host(&db, &host_id)?;
    let remote = normalize_remote_path(&path);
    let command = format!("ls -la {}", quote(&remote));
    kept(host, ticket, command, true, move |output| {
        let entries = parse_ls(&output, &remote);
        Ok(RemoteListing { path: remote, entries })
    })
    .await
    .map_err(explain_op)
}

#[tauri::command]
pub async fn sftp_mkdir(db: tauri::State<'_, Db>, host_id: String, path: String, ticket: u64) -> Result<(), String> {
    let host = connect_host(&db, &host_id)?;
    let command = format!("mkdir {}", quote(&sftp_path(&path)));
    kept(host, ticket, command, false, |_| Ok(())).await.map_err(explain_op)
}

#[tauri::command]
pub async fn sftp_rename(db: tauri::State<'_, Db>, host_id: String, from: String, to: String, ticket: u64) -> Result<(), String> {
    let host = connect_host(&db, &host_id)?;
    let command = format!("rename {} {}", quote(&sftp_path(&from)), quote(&sftp_path(&to)));
    kept(host, ticket, command, false, |_| Ok(())).await.map_err(explain_op)
}

#[tauri::command]
pub async fn sftp_remove(db: tauri::State<'_, Db>, host_id: String, path: String, kind: String, ticket: u64) -> Result<(), String> {
    let host = connect_host(&db, &host_id)?;
    tauri::async_runtime::spawn_blocking(move || remove_path(&host, ticket, &path, &kind))
        .await
        .map_err(|err| format!("操作中断: {err}"))?
}

#[tauri::command]
pub async fn sftp_upload(app: AppHandle, db: tauri::State<'_, Db>, host_id: String, local_path: String, remote_dir: String, ticket: u64) -> Result<(), String> {
    let host = connect_host(&db, &host_id)?;
    let name = std::path::Path::new(&local_path)
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .ok_or("无法识别本地文件名")?;
    let remote = join_remote(&remote_dir, &name);
    if unsafe_path(&local_path) || unsafe_path(&remote) {
        return Err("路径里有不能使用的字符".into());
    }
    // The transfer waits on SSH for the whole file. Running that on the window
    // thread freezes the UI, including the progress bar, until it returns.
    tauri::async_runtime::spawn_blocking(move || {
        TRANSFER_STOP.store(false, Ordering::SeqCst);
        let folder = std::path::Path::new(&local_path).is_dir();
        let mut ask = ConflictAsk { app: &app, folder, policy: None };
        upload_into(&app, &host, ticket, std::path::Path::new(&local_path), &remote_dir, &mut ask)
    })
        .await
        .map_err(|err| format!("传输任务中断: {err}"))?
}

#[tauri::command]
pub async fn sftp_chmod(db: tauri::State<'_, Db>, host_id: String, path: String, mode: String, ticket: u64) -> Result<(), String> {
    if !is_octal_mode(&mode) {
        return Err("权限需要是 3 位或 4 位八进制，例如 644".into());
    }
    let host = connect_host(&db, &host_id)?;
    let command = format!("chmod {mode} {}", quote(&sftp_path(&path)));
    kept(host, ticket, command, false, |_| Ok(())).await.map_err(explain_op)
}

#[tauri::command]
pub fn sftp_disconnect(host_id: String, ticket: u64) {
    retire_session(&host_id, ticket);
}

#[tauri::command]
pub async fn sftp_download(app: AppHandle, db: tauri::State<'_, Db>, host_id: String, remote_path: String, local_dir: String, kind: String, ticket: u64) -> Result<(), String> {
    let host = connect_host(&db, &host_id)?;
    if unsafe_path(&remote_path) || unsafe_path(&local_dir) {
        return Err("路径里有不能使用的字符".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        TRANSFER_STOP.store(false, Ordering::SeqCst);
        let mut ask = ConflictAsk { app: &app, folder: kind == "folder", policy: None };
        download_into(&app, &host, ticket, &remote_path, std::path::Path::new(&local_dir), &kind, &mut ask)
    })
        .await
        .map_err(|err| format!("传输任务中断: {err}"))?
}

#[tauri::command]
pub fn sftp_resolve_conflict(choice: String) {
    if let Ok(slot) = CONFLICT_TX.lock() {
        if let Some(tx) = slot.as_ref() {
            let _ = tx.send(choice);
        }
    }
}

struct TransferStop {
    killer: Box<dyn ChildKiller + Send + Sync>,
    pid: Option<u32>,
}

static TRANSFER_STOP: AtomicBool = AtomicBool::new(false);
static TRANSFER_KILLER: Mutex<Option<TransferStop>> = Mutex::new(None);
static CONFLICT_TX: Mutex<Option<std::sync::mpsc::Sender<String>>> = Mutex::new(None);

fn begin_transfer(child: &dyn ChildKiller, pid: Option<u32>) -> bool {
    let mut slot = TRANSFER_KILLER.lock().expect("transfer killer");
    *slot = Some(TransferStop { killer: child.clone_killer(), pid });
    let stop = TRANSFER_STOP.load(Ordering::SeqCst);
    if stop {
        halt(slot.as_mut());
    }
    stop
}

fn end_transfer() {
    TRANSFER_STOP.store(false, Ordering::SeqCst);
    *TRANSFER_KILLER.lock().expect("transfer killer") = None;
}

fn transfer_stopped() -> bool {
    TRANSFER_STOP.load(Ordering::SeqCst)
}

fn halt(slot: Option<&mut TransferStop>) {
    let Some(stop) = slot else { return };
    let _ = stop.killer.kill();
    #[cfg(unix)]
    if let Some(pid) = stop.pid {
        let _ = std::process::Command::new("/bin/kill").args(["-9", &pid.to_string()]).output();
    }
}

#[tauri::command]
pub fn sftp_cancel_transfer() {
    TRANSFER_STOP.store(true, Ordering::SeqCst);
    if let Ok(mut slot) = TRANSFER_KILLER.lock() {
        halt(slot.as_mut());
    }
}

fn connect_host(db: &Db, host_id: &str) -> Result<Host, String> {
    let host = db::host_for_connect(db, host_id)?;
    sshutil::require_unlocked(&host)?;
    Ok(host)
}

fn transfer(app: &AppHandle, host: &Host, direction: &str, name: &str, command: &str) -> Result<(), String> {
    let watch = TransferWatch { app, direction, name };
    let transcript = run_session(host, &[command.to_string()], Some(&watch))?;
    if let Some(message) = command_failed(&transcript) {
        return Err(explain_op(message));
    }
    Ok(())
}

fn transfer_command(action: &str, recursive: bool, from: &str, to: &str) -> String {
    if recursive {
        format!("{action} -R {} {}", quote(from), quote(to))
    } else {
        format!("{action} {} {}", quote(from), quote(to))
    }
}

struct ConflictAsk<'a> {
    app: &'a AppHandle,
    folder: bool,
    policy: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ConflictEvent {
    name: String,
    path: String,
    folder: bool,
}

fn decide_conflict(ask: &mut ConflictAsk, name: &str, path: &str) -> Result<bool, String> {
    if ask.policy.as_deref() == Some("overwriteAll") {
        return Ok(true);
    }
    if ask.policy.as_deref() == Some("skipAll") {
        return Ok(false);
    }
    let (tx, rx) = std::sync::mpsc::channel();
    if let Ok(mut slot) = CONFLICT_TX.lock() {
        *slot = Some(tx);
    }
    let _ = ask.app.emit(
        "sftp-conflict",
        ConflictEvent { name: name.to_string(), path: path.to_string(), folder: ask.folder },
    );
    loop {
        if transfer_stopped() {
            clear_conflict();
            return Err("传输已取消".into());
        }
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(choice) => {
                clear_conflict();
                return match choice.as_str() {
                    "overwrite" => Ok(true),
                    "skip" => Ok(false),
                    "overwriteAll" => {
                        ask.policy = Some("overwriteAll".into());
                        Ok(true)
                    }
                    "skipAll" => {
                        ask.policy = Some("skipAll".into());
                        Ok(false)
                    }
                    _ => Err("传输已取消".into()),
                };
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => {
                clear_conflict();
                return Err("传输已取消".into());
            }
        }
    }
}

fn clear_conflict() {
    if let Ok(mut slot) = CONFLICT_TX.lock() {
        *slot = None;
    }
}

fn remote_children(host: &Host, ticket: u64, dir: &str) -> Result<std::collections::HashMap<String, String>, String> {
    match run_kept(host, ticket, &format!("ls -la {}", quote(&sftp_path(dir))), false) {
        Ok(output) => Ok(parse_ls(&output, dir).into_iter().map(|entry| (entry.name, entry.kind)).collect()),
        Err(err) => {
            let lower = err.to_ascii_lowercase();
            if lower.contains("no such file") || lower.contains("not found") {
                Ok(std::collections::HashMap::new())
            } else {
                Err(explain_op(err))
            }
        }
    }
}

fn local_kind(path: &std::path::Path) -> Option<&'static str> {
    match std::fs::metadata(path) {
        Ok(meta) if meta.is_dir() => Some("folder"),
        Ok(_) => Some("file"),
        Err(_) => None,
    }
}

fn local_children(path: &std::path::Path) -> Result<Vec<std::path::PathBuf>, String> {
    let mut items = Vec::new();
    for item in std::fs::read_dir(path).map_err(|err| format!("无法读取本地文件: {err}"))? {
        items.push(item.map_err(|err| format!("无法读取本地文件: {err}"))?.path());
    }
    items.sort();
    Ok(items)
}

fn upload_into(
    app: &AppHandle,
    host: &Host,
    ticket: u64,
    local: &std::path::Path,
    parent_remote: &str,
    ask: &mut ConflictAsk,
) -> Result<(), String> {
    if transfer_stopped() {
        return Err("传输已取消".into());
    }
    let name = local
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .ok_or("无法识别本地文件名")?;
    let remote = join_remote(parent_remote, &name);
    let meta = std::fs::metadata(local).map_err(|err| format!("无法读取本地文件: {err}"))?;
    let existing = remote_children(host, ticket, parent_remote)?.get(&name).cloned();
    upload_known(app, host, ticket, local, parent_remote, &name, &remote, meta.is_dir(), existing, ask)
}

fn upload_known(
    app: &AppHandle,
    host: &Host,
    ticket: u64,
    local: &std::path::Path,
    _parent_remote: &str,
    name: &str,
    remote: &str,
    directory: bool,
    existing: Option<String>,
    ask: &mut ConflictAsk,
) -> Result<(), String> {
    if transfer_stopped() {
        return Err("传输已取消".into());
    }
    let meta_dir = directory;
    if meta_dir {
        if matches!(existing.as_deref(), Some("file") | Some("link")) {
            if !decide_conflict(ask, name, remote)? {
                return Ok(());
            }
            run_kept(host, ticket, &format!("rm {}", quote(&sftp_path(remote))), false).map_err(explain_op)?;
        }
        if existing.as_deref() != Some("folder") {
            if let Err(err) = run_kept(host, ticket, &format!("mkdir {}", quote(&sftp_path(remote))), false) {
                if remote_children(host, ticket, remote).is_err() {
                    return Err(explain_op(err));
                }
            }
        }
        let siblings = remote_children(host, ticket, remote)?;
        for child in local_children(local)? {
            let child_name = child
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .ok_or("无法识别本地文件名")?;
            let child_remote = join_remote(remote, &child_name);
            let child_dir = std::fs::metadata(&child).map_err(|err| format!("无法读取本地文件: {err}"))?.is_dir();
            let child_existing = siblings.get(&child_name).cloned();
            upload_known(app, host, ticket, &child, remote, &child_name, &child_remote, child_dir, child_existing, ask)?;
        }
        return Ok(());
    }
    if existing.as_deref() == Some("folder") {
        if decide_conflict(ask, &name, &remote)? {
            return Err("无法用文件覆盖文件夹".into());
        }
        return Ok(());
    }
    if existing.is_some() && !decide_conflict(ask, &name, &remote)? {
        return Ok(());
    }
    let command = transfer_command("put", false, &local.to_string_lossy(), &remote);
    transfer(app, host, "upload", &name, &command)
}

fn download_into(
    app: &AppHandle,
    host: &Host,
    ticket: u64,
    remote_path: &str,
    local_parent: &std::path::Path,
    kind: &str,
    ask: &mut ConflictAsk,
) -> Result<(), String> {
    if transfer_stopped() {
        return Err("传输已取消".into());
    }
    let name = remote_path.rsplit('/').next().filter(|name| !name.is_empty()).unwrap_or("download").to_string();
    let local = local_parent.join(&name);
    if unsafe_path(&local.to_string_lossy()) {
        return Err("路径里有不能使用的字符".into());
    }
    let existing = local_kind(&local);
    if kind == "folder" {
        if existing == Some("file") {
            if !decide_conflict(ask, &name, &local.to_string_lossy())? {
                return Ok(());
            }
            std::fs::remove_file(&local).map_err(|err| format!("无法写入临时文件: {err}"))?;
        }
        if local_kind(&local) != Some("folder") {
            std::fs::create_dir_all(&local).map_err(|err| format!("无法读取本地文件: {err}"))?;
        }
        let output = run_kept(host, ticket, &format!("ls -la {}", quote(&sftp_path(remote_path))), false).map_err(explain_op)?;
        for child in parse_ls(&output, remote_path) {
            download_into(app, host, ticket, &child.path, &local, &child.kind, ask)?;
        }
        return Ok(());
    }
    if existing == Some("folder") {
        if decide_conflict(ask, &name, &local.to_string_lossy())? {
            return Err("无法用文件覆盖文件夹".into());
        }
        return Ok(());
    }
    if existing.is_some() && !decide_conflict(ask, &name, &local.to_string_lossy())? {
        return Ok(());
    }
    let command = transfer_command("get", false, remote_path, &local.to_string_lossy());
    transfer(app, host, "download", &name, &command)
}

struct TransferWatch<'a> {
    app: &'a AppHandle,
    direction: &'a str,
    name: &'a str,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct TransferEvent {
    direction: String,
    name: String,
    percent: u8,
    transferred: String,
    rate: String,
    eta: String,
    stalled: bool,
    files: u32,
    phase: String,
}

struct Slot {
    /// Commands that started with a smaller ticket belong to a host the user already closed.
    retired: u64,
    session: Option<LiveSession>,
}

impl Default for Slot {
    fn default() -> Self {
        Self { retired: 0, session: None }
    }
}

struct LiveSession {
    master: Box<dyn portable_pty::MasterPty + Send>,
    child: Box<dyn portable_pty::Child + Send + Sync>,
    writer: Box<dyn Write + Send>,
    rx: std::sync::mpsc::Receiver<Vec<u8>>,
    signature: String,
    dead: bool,
}

struct SftpProc {
    master: Option<Box<dyn portable_pty::MasterPty + Send>>,
    child: Option<Box<dyn portable_pty::Child + Send + Sync>>,
    writer: Option<Box<dyn Write + Send>>,
    rx: Option<std::sync::mpsc::Receiver<Vec<u8>>>,
    fill: sshutil::Fill,
}

static SESSIONS: LazyLock<Mutex<HashMap<String, Slot>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn unsafe_path(path: &str) -> bool {
    path.contains('\n') || path.contains('\r') || path.contains('\0')
}

fn sftp_path(path: &str) -> String {
    if path.starts_with('-') {
        format!("./{path}")
    } else {
        path.to_string()
    }
}

fn explain_op(err: String) -> String {
    if err == "主机已关闭"
        || err == "sftp 连接已断开"
        || err == "sftp 没有在时限内就绪"
        || err == "路径里有不能使用的字符"
        || err == "这把私钥需要口令"
        || err == "这台主机要求输入密码"
        || err == "这台主机要求输入验证码"
        || err == "主机指纹需要确认"
        || err == "操作中断"
        || err.starts_with("操作中断:")
        || err.starts_with("无法启动 sftp:")
    {
        return err;
    }
    let lower = err.to_ascii_lowercase();
    if lower.contains("permission") || lower.contains("denied") {
        return "没有操作权限".into();
    }
    if lower.contains("no such file") || lower.contains("not found") {
        return "找不到这个路径".into();
    }
    if err == "没有操作权限" || err == "找不到这个路径" || err == "操作没有完成" {
        return err;
    }
    "操作没有完成".into()
}

async fn kept<T: Send + 'static>(
    host: Host,
    ticket: u64,
    command: String,
    retry: bool,
    done: impl FnOnce(String) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    if command.contains('\n') || command.contains('\r') || command.contains('\0') {
        return Err("路径里有不能使用的字符".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let output = run_kept(&host, ticket, &command, retry)?;
        done(output)
    })
    .await
    .map_err(|err| format!("操作中断: {err}"))?
}

fn session_closed(host_id: &str, ticket: u64) -> bool {
    let pool = SESSIONS.lock().expect("sftp sessions");
    pool.get(host_id).is_some_and(|slot| ticket < slot.retired)
}

fn remove_path(host: &Host, ticket: u64, path: &str, kind: &str) -> Result<(), String> {
    if session_closed(&host.id, ticket) {
        return Err("主机已关闭".into());
    }
    let result = if kind == "folder" {
        // 一个 ssh 命令删整棵目录。逐个文件走 sftp 时，每个文件都要等一次远程往返。
        delete_folder(host, path)
    } else {
        remove_file(host, ticket, path)
    };
    match result {
        Ok(()) => Ok(()),
        Err(err) if err != "主机已关闭" && remote_missing(host, ticket, path) => Ok(()),
        Err(err) => Err(err),
    }
}

/// 删除命令有时已经删掉了目标，但退出状态没能读到。路径已经不在时，按删除成功处理。
fn remote_missing(host: &Host, ticket: u64, path: &str) -> bool {
    match run_kept(host, ticket, &format!("ls -la {}", quote(&sftp_path(path))), false) {
        Ok(_) => false,
        Err(err) => {
            let lower = err.to_ascii_lowercase();
            lower.contains("no such file") || lower.contains("not found")
        }
    }
}

fn delete_folder(host: &Host, path: &str) -> Result<(), String> {
    if !deletable_path(path) {
        return Err("删除失败".into());
    }
    if unsafe_path(path) {
        return Err("路径里有不能使用的字符".into());
    }
    run_ssh(host, &format!("rm -rf -- {}", shell_quote(path)))
}

fn deletable_path(path: &str) -> bool {
    let path = path.trim();
    if path.is_empty() || path.contains('\n') || path.contains('\0') {
        return false;
    }
    let trimmed = path.trim_end_matches('/');
    !trimmed.is_empty() && trimmed != "." && trimmed != ".." && trimmed != "~"
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// 用一次 ssh 跑完远程命令。密码和验证码走终端应答，和打开终端时一样。
fn run_ssh(host: &Host, remote: &str) -> Result<(), String> {
    let (args, fill) = sshutil::plan(host);
    let mut cmd = CommandBuilder::new("ssh");
    cmd.arg("-p");
    cmd.arg(host.port.to_string());
    cmd.arg("-o");
    cmd.arg("ConnectTimeout=20");
    sshutil::push_args(&mut cmd, &args);
    cmd.arg(sshutil::destination(host));
    cmd.arg(remote);
    let system = native_pty_system();
    let pair = system
        .openpty(PtySize { rows: 24, cols: 120, pixel_width: 0, pixel_height: 0 })
        .map_err(|err| err.to_string())?;
    let mut child = pair.slave.spawn_command(cmd).map_err(|_| "删除失败".to_string())?;
    drop(pair.slave);
    let mut reader = pair.master.try_clone_reader().map_err(|err| err.to_string())?;
    let mut writer = pair.master.take_writer().map_err(|err| err.to_string())?;
    let _keep_pty = pair.master;
    let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let mut buf = [0_u8; 8192];
        loop {
            match reader.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(count) => {
                    if tx.send(buf[..count].to_vec()).is_err() {
                        break;
                    }
                }
            }
        }
    });
    let mut transcript = String::new();
    let mut password_sent = false;
    let mut totp_sent = false;
    let started = Instant::now();
    loop {
        if started.elapsed() > Duration::from_secs(30 * 60) {
            let _ = child.kill();
            return Err("删除超时".into());
        }
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(chunk) => {
                transcript.push_str(&String::from_utf8_lossy(&chunk));
                let lower = transcript.to_ascii_lowercase();
                if !password_sent {
                    if lower.contains("password:") {
                        if let Some(password) = &fill.password {
                            let _ = writer.write_all(format!("{password}\r").as_bytes());
                            let _ = writer.flush();
                            password_sent = true;
                        } else {
                            let _ = child.kill();
                            return Err("这台主机要求输入密码".into());
                        }
                    }
                }
                if lower.contains("passphrase") {
                    let _ = child.kill();
                    return Err("这把私钥需要口令".into());
                }
                if lower.contains("are you sure you want to continue connecting") {
                    let _ = child.kill();
                    return Err("主机指纹需要确认".into());
                }
                if !totp_sent {
                    if lower.contains("verification code") || lower.contains("one-time") || lower.contains("authenticator") {
                        if let Some(secret) = &fill.totp {
                            if let Ok(code) = crate::vault::totp_now(secret) {
                                let _ = writer.write_all(format!("{code}\r").as_bytes());
                                let _ = writer.flush();
                                totp_sent = true;
                            }
                        } else {
                            let _ = child.kill();
                            return Err("这台主机要求输入验证码".into());
                        }
                    }
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                while let Ok(chunk) = rx.recv_timeout(Duration::from_millis(50)) {
                    transcript.push_str(&String::from_utf8_lossy(&chunk));
                }
                return if status.success() { Ok(()) } else { Err(explain_remove(transcript)) };
            }
            Ok(None) => {}
            Err(_) => break,
        }
    }
    // 输出通道先结束时，进程可能还没被回收。等退出状态，避免删成功却报失败。
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline {
        match child.try_wait() {
            Ok(Some(status)) => {
                return if status.success() { Ok(()) } else { Err(explain_remove(transcript)) };
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(40)),
            Err(_) => break,
        }
    }
    Err("删除失败".into())
}

fn remove_file(host: &Host, ticket: u64, path: &str) -> Result<(), String> {
    run_kept(host, ticket, &format!("rm {}", quote(&sftp_path(path))), false).map_err(explain_remove)?;
    Ok(())
}

fn explain_remove(err: String) -> String {
    if err == "主机已关闭"
        || err == "sftp 连接已断开"
        || err == "sftp 没有在时限内就绪"
        || err == "路径里有不能使用的字符"
        || err == "这把私钥需要口令"
        || err == "这台主机要求输入密码"
        || err == "这台主机要求输入验证码"
        || err == "主机指纹需要确认"
        || err == "删除超时"
    {
        return err;
    }
    let lower = err.to_ascii_lowercase();
    if lower.contains("permission") || lower.contains("denied") {
        return "没有删除权限".into();
    }
    if lower.contains("no such file") {
        return "要删除的文件已经不在了".into();
    }
    "删除失败".into()
}

fn retire_session(host_id: &str, ticket: u64) {
    let mut pool = SESSIONS.lock().expect("sftp sessions");
    let slot = pool.entry(host_id.to_string()).or_default();
    slot.retired = slot.retired.max(ticket.saturating_add(1));
    slot.session = None;
}

fn run_kept(host: &Host, ticket: u64, command: &str, retry: bool) -> Result<String, String> {
    let mut attempts = if retry { 2 } else { 1 };
    let mut last = String::new();
    while attempts > 0 {
        attempts -= 1;
        let mut pool = SESSIONS.lock().expect("sftp sessions");
        let slot = pool.entry(host.id.clone()).or_default();
        if ticket < slot.retired {
            return Err("主机已关闭".into());
        }
        let reusable = slot.session.as_mut().is_some_and(|session| session.usable(host));
        if !reusable {
            match LiveSession::open(host) {
                Ok(session) => slot.session = Some(session),
                Err(err) => return Err(err),
            }
        }
        let result = match slot.session.as_mut() {
            Some(session) => session.exec(command),
            None => Err("sftp 连接已断开".into()),
        };
        match result {
            Ok(transcript) => {
                if let Some(message) = command_failed(&transcript) {
                    return Err(message);
                }
                return Ok(transcript);
            }
            Err(err) => {
                slot.session = None;
                drop(pool);
                if attempts == 0 || !is_transport_error(&err) {
                    return Err(err);
                }
                last = err;
            }
        }
    }
    Err(last)
}

fn is_transport_error(err: &str) -> bool {
    let lower = err.to_ascii_lowercase();
    err == "sftp 连接已断开"
        || err == "sftp 没有在时限内就绪"
        || lower.contains("broken pipe")
        || lower.contains("connection reset")
        || lower.contains("connection closed")
        || lower.contains("connection aborted")
}

fn host_signature(host: &Host) -> String {
    format!(
        "{}|{}|{}|{}|{}|{}",
        host.hostname, host.port, host.username, host.auth_method, host.key_path, host.forward_agent
    )
}

impl LiveSession {
    fn open(host: &Host) -> Result<Self, String> {
        let mut proc = start_sftp(host, false, true)?;
        let mut transcript = String::new();
        wait_prompt(
            proc.rx.as_ref().expect("sftp reader"),
            proc.writer.as_mut().expect("sftp writer"),
            &mut transcript,
            &proc.fill,
            Duration::from_secs(60),
            false,
        )?;
        drain_pending(proc.rx.as_ref().expect("sftp reader"));
        Ok(Self {
            master: proc.master.take().expect("sftp pty"),
            child: proc.child.take().expect("sftp process"),
            writer: proc.writer.take().expect("sftp writer"),
            rx: proc.rx.take().expect("sftp reader"),
            signature: host_signature(host),
            dead: false,
        })
    }

    fn usable(&mut self, host: &Host) -> bool {
        if self.dead || self.signature != host_signature(host) {
            return false;
        }
        match self.child.try_wait() {
            Ok(None) => true,
            _ => {
                self.dead = true;
                false
            }
        }
    }

    fn exec(&mut self, command: &str) -> Result<String, String> {
        if self.dead {
            return Err("sftp 连接已断开".into());
        }
        let mut transcript = String::new();
        self.writer
            .write_all(format!("{command}\r").as_bytes())
            .map_err(|_| "sftp 连接已断开".to_string())?;
        self.writer.flush().map_err(|_| "sftp 连接已断开".to_string())?;
        match wait_prompt(
            &self.rx,
            &mut self.writer,
            &mut transcript,
            &Fill { password: None, totp: None },
            Duration::from_secs(60),
            false,
        ) {
            Ok(text) => {
                drain_pending(&self.rx);
                Ok(text)
            }
            Err(err) => {
                self.dead = true;
                Err(err)
            }
        }
    }
}

impl Drop for LiveSession {
    fn drop(&mut self) {
        let _ = &self.master;
        let _ = self.child.kill();
    }
}

impl Drop for SftpProc {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
        }
    }
}

fn start_sftp(host: &Host, wide: bool, keepalive: bool) -> Result<SftpProc, String> {
    let (args, fill) = sshutil::plan(host);
    let mut cmd = CommandBuilder::new("sftp");
    cmd.arg("-P");
    cmd.arg(host.port.to_string());
    // One SFTP stream already pipelines reads. A larger window keeps that pipe
    // full on a slow link; splitting one file across connections does not.
    if wide {
        cmd.arg("-B");
        cmd.arg("65536");
        cmd.arg("-R");
        cmd.arg("128");
    }
    if keepalive {
        cmd.arg("-o");
        cmd.arg("ServerAliveInterval=15");
        cmd.arg("-o");
        cmd.arg("ServerAliveCountMax=3");
    }
    sshutil::push_args(&mut cmd, &args);
    cmd.arg(sshutil::destination(host));
    // 月份按客户端语言输出。中文环境下会变成「12月」，列表就会被解析成空的。
    cmd.env("LANG", "C.UTF-8");
    cmd.env("LC_ALL", "C.UTF-8");
    cmd.env("LC_TIME", "C.UTF-8");
    let system = native_pty_system();
    let pair = system
        .openpty(PtySize { rows: 24, cols: 4096, pixel_width: 0, pixel_height: 0 })
        .map_err(|err| err.to_string())?;
    let child = pair.slave.spawn_command(cmd).map_err(|err| format!("无法启动 sftp: {err}"))?;
    drop(pair.slave);
    let mut reader = pair.master.try_clone_reader().map_err(|err| err.to_string())?;
    let writer = pair.master.take_writer().map_err(|err| err.to_string())?;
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
    Ok(SftpProc {
        master: Some(pair.master),
        child: Some(child),
        writer: Some(writer),
        rx: Some(rx),
        fill,
    })
}

fn run_session(host: &Host, commands: &[String], watch: Option<&TransferWatch<'_>>) -> Result<String, String> {
    let mut proc = start_sftp(host, watch.is_some(), false)?;
    let _transfer_guard = if watch.is_some() {
        let child = proc.child.as_ref().expect("sftp process");
        if begin_transfer(child.as_ref(), child.process_id()) {
            let _ = proc.child.as_mut().expect("sftp process").kill();
            end_transfer();
            return Err("传输已取消".into());
        }
        Some(TransferGuard)
    } else {
        None
    };
    let rx = proc.rx.as_ref().expect("sftp reader");
    let writer = proc.writer.as_mut().expect("sftp writer");
    let mut transcript = String::new();
    wait_prompt(rx, writer, &mut transcript, &proc.fill, Duration::from_secs(60), watch.is_some())?;
    // The login prompt can still be queued after we matched it. A transfer would
    // otherwise treat that leftover "sftp>" as "command finished" and kill the download.
    drain_pending(rx);
    let mut last = String::new();
    for command in commands {
        transcript.clear();
        if let Some(watch) = watch {
            emit_progress(watch, watch.name, 0, "", "", "", false, 1, "connecting");
        }
        writer.write_all(format!("{command}\r").as_bytes()).map_err(|err| err.to_string())?;
        writer.flush().map_err(|err| err.to_string())?;
        last = if let Some(watch) = watch {
            wait_transfer(rx, writer, &mut transcript, watch)?
        } else {
            wait_prompt(rx, writer, &mut transcript, &Fill { password: None, totp: None }, Duration::from_secs(60), false)?
        };
    }
    let _ = writer.write_all(b"bye\r");
    if watch.is_none() && (last.to_ascii_lowercase().contains("no such file") || last.to_ascii_lowercase().contains("failure") || last.to_ascii_lowercase().contains("permission denied")) {
        return Err(last.lines().find(|line| !line.trim().is_empty()).unwrap_or("sftp 失败").trim().to_string());
    }
    Ok(last)
}

struct TransferGuard;

impl Drop for TransferGuard {
    fn drop(&mut self) {
        end_transfer();
    }
}

fn wait_prompt(
    rx: &std::sync::mpsc::Receiver<Vec<u8>>,
    writer: &mut impl Write,
    transcript: &mut String,
    fill: &sshutil::Fill,
    timeout: Duration,
    cancellable: bool,
) -> Result<String, String> {
    let start = Instant::now();
    let mut password_sent = false;
    let mut totp_sent = false;
    while start.elapsed() < timeout {
        if cancellable && transfer_stopped() {
            return Err("传输已取消".into());
        }
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(chunk) => {
                transcript.push_str(&String::from_utf8_lossy(&chunk));
                let lower = transcript.to_ascii_lowercase();
                if !password_sent && lower.contains("password:") {
                    if let Some(password) = &fill.password {
                        writer.write_all(format!("{password}\r").as_bytes()).map_err(|err| err.to_string())?;
                        writer.flush().map_err(|err| err.to_string())?;
                        password_sent = true;
                    } else {
                        return Err("这台主机要求输入密码".into());
                    }
                }
                if lower.contains("passphrase") {
                    return Err("这把私钥需要口令".into());
                }
                if lower.contains("are you sure you want to continue connecting") {
                    return Err("主机指纹需要确认".into());
                }
                if !totp_sent && (lower.contains("verification code") || lower.contains("one-time") || lower.contains("authenticator")) {
                    if let Some(secret) = &fill.totp {
                        let code = crate::vault::totp_now(secret)?;
                        writer.write_all(format!("{code}\r").as_bytes()).map_err(|err| err.to_string())?;
                        writer.flush().map_err(|err| err.to_string())?;
                        totp_sent = true;
                    } else {
                        return Err("这台主机要求输入验证码".into());
                    }
                }
                if prompt_ready(transcript) {
                    return Ok(transcript.clone());
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                if cancellable && transfer_stopped() {
                    return Err("传输已取消".into());
                }
                break;
            }
        }
    }
    if cancellable && transfer_stopped() {
        return Err("传输已取消".into());
    }
    Err(ready_error(transcript, fill))
}

fn ready_error(transcript: &str, fill: &Fill) -> String {
    let mut useful = String::new();
    for line in transcript.split(['\n', '\r']) {
        let line = strip_ansi(line);
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower.contains("password:") || lower.contains("passphrase") {
            continue;
        }
        if let Some(password) = &fill.password {
            if !password.is_empty() && trimmed.contains(password) {
                continue;
            }
        }
        useful = trimmed.to_string();
    }
    let lower = useful.to_ascii_lowercase();
    let looks_failed = lower.contains("denied")
        || lower.contains("refused")
        || lower.contains("timed out")
        || lower.contains("timeout")
        || lower.contains("closed")
        || lower.contains("no route")
        || lower.contains("could not resolve")
        || lower.contains("host key")
        || lower.contains("permission");
    if useful.is_empty() || lower.contains("sftp>") || !looks_failed {
        return "sftp 没有在时限内就绪".into();
    }
    useful
}

fn drain_pending(rx: &std::sync::mpsc::Receiver<Vec<u8>>) {
    let deadline = Instant::now() + Duration::from_millis(80);
    while Instant::now() < deadline {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        match rx.recv_timeout(left.min(Duration::from_millis(20))) {
            Ok(_) => {}
            Err(_) => break,
        }
    }
}

fn wait_transfer(
    rx: &std::sync::mpsc::Receiver<Vec<u8>>,
    writer: &mut impl Write,
    transcript: &mut String,
    watch: &TransferWatch<'_>,
) -> Result<String, String> {
    let started = Instant::now();
    let mut moved = Instant::now();
    let mut seen = String::new();
    let mut files = 1u32;
    let mut current_name = String::new();
    let overall = Duration::from_secs(24 * 60 * 60);
    let stall = Duration::from_secs(120);
    let mut answered = 0usize;
    while started.elapsed() < overall {
        if transfer_stopped() {
            return Err("传输已取消".into());
        }
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(chunk) => {
                transcript.push_str(&String::from_utf8_lossy(&chunk));
                let questions = overwrite_questions(transcript);
                if questions > answered {
                    writer.write_all(b"y\r").map_err(|err| err.to_string())?;
                    writer.flush().map_err(|err| err.to_string())?;
                    answered = questions;
                    moved = Instant::now();
                }
                if let Some(progress) = parse_progress(transcript) {
                    let signature = format!("{}|{}|{}", progress.name, progress.percent, progress.transferred);
                    if signature != seen {
                        seen = signature;
                        if progress.name != current_name {
                            if !current_name.is_empty() {
                                files += 1;
                            }
                            current_name = progress.name.clone();
                        }
                        if !progress.stalled {
                            moved = Instant::now();
                        }
                        emit_progress(
                            watch,
                            &progress.name,
                            progress.percent,
                            &progress.transferred,
                            &progress.rate,
                            &progress.eta,
                            progress.stalled,
                            files,
                            "transfer",
                        );
                    }
                } else if seen.is_empty() {
                    moved = Instant::now();
                }
                if transfer_finished(transcript) {
                    return Ok(transcript.clone());
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if moved.elapsed() > stall {
                    return Err("传输停滞，已停止".into());
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                if transfer_stopped() {
                    return Err("传输已取消".into());
                }
                break;
            }
        }
    }
    if transfer_stopped() {
        return Err("传输已取消".into());
    }
    if started.elapsed() >= overall {
        return Err("传输超时".into());
    }
    Err("sftp 在传输过程中断开了".into())
}

fn emit_progress(watch: &TransferWatch<'_>, name: &str, percent: u8, transferred: &str, rate: &str, eta: &str, stalled: bool, files: u32, phase: &str) {
    let _ = watch.app.emit(
        "sftp-progress",
        TransferEvent {
            direction: watch.direction.to_string(),
            name: name.to_string(),
            percent,
            transferred: transferred.to_string(),
            rate: rate.to_string(),
            eta: eta.to_string(),
            stalled,
            files,
            phase: phase.to_string(),
        },
    );
}

struct Progress {
    name: String,
    percent: u8,
    transferred: String,
    rate: String,
    eta: String,
    stalled: bool,
}

fn parse_progress(transcript: &str) -> Option<Progress> {
    let clean = strip_ansi(transcript);
    let line = clean.rsplit(['\r', '\n']).find(|part| part.contains('%'))?;
    parse_progress_line(line.trim())
}

fn parse_progress_line(line: &str) -> Option<Progress> {
    let rate_at = line.rfind("/s")?;
    let before_rate = line[..rate_at].trim_end();
    let rate_start = before_rate.rfind(char::is_whitespace)? + 1;
    let rate = &before_rate[rate_start..];
    if rate.is_empty() || rate.contains('%') {
        return None;
    }
    let before = before_rate[..rate_start].trim_end();
    let size_start = before.rfind(char::is_whitespace)? + 1;
    let transferred = &before[size_start..];
    let before = before[..size_start].trim_end();
    let pct_start = before.rfind(char::is_whitespace).map(|index| index + 1).unwrap_or(0);
    let pct_token = &before[pct_start..];
    let percent = pct_token.strip_suffix('%')?.parse::<u8>().ok()?;
    if percent > 100 {
        return None;
    }
    let name = before[..pct_start].trim();
    if name.is_empty() || name.starts_with("put ") || name.starts_with("get ") || name.starts_with("sftp>") {
        return None;
    }
    let tail = line[rate_at + 2..].trim();
    let stalled = tail.contains("stalled");
    let eta = if stalled { String::new() } else { tail.trim_end_matches("ETA").trim().to_string() };
    Some(Progress {
        name: name.to_string(),
        percent,
        transferred: transferred.to_string(),
        rate: format!("{rate}/s"),
        eta,
        stalled,
    })
}

fn overwrite_questions(transcript: &str) -> usize {
    strip_ansi(transcript).to_ascii_lowercase().matches("overwrite?").count()
}

fn transfer_finished(transcript: &str) -> bool {
    let clean = strip_ansi(transcript);
    let mut lines = clean.split(['\n', '\r']).map(str::trim).filter(|line| !line.is_empty());
    let Some(first) = lines.next() else {
        return false;
    };
    // A transcript that is only the login prompt has not finished a transfer.
    if first == "sftp>" && lines.next().is_none() {
        return false;
    }
    clean.split(['\n', '\r']).rev().find(|line| !line.trim().is_empty()).is_some_and(|line| line.trim() == "sftp>")
}

fn prompt_ready(transcript: &str) -> bool {
    let clean = strip_ansi(transcript);
    clean
        .split(['\n', '\r'])
        .rev()
        .find(|line| !line.trim().is_empty())
        .is_some_and(|line| line.trim() == "sftp>")
}

fn looks_like_ls(line: &str) -> bool {
    let mut chars = line.trim_start().chars();
    let Some(kind) = chars.next() else { return false };
    if !matches!(kind, 'd' | '-' | 'l' | 'b' | 'c' | 'p' | 's') {
        return false;
    }
    let rest: String = chars.take(9).collect();
    rest.len() == 9 && rest.chars().all(|ch| matches!(ch, 'r' | 'w' | 'x' | 's' | 'S' | 't' | 'T' | '-'))
}

fn command_failed(transcript: &str) -> Option<String> {
    let failed = |line: &str| {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        if trimmed.is_empty() || lower == "sftp>" || lower.starts_with("put ") || lower.starts_with("get ") || lower.starts_with("sftp> put") || lower.starts_with("sftp> get") {
            return false;
        }
        if looks_like_ls(trimmed) {
            return false;
        }
        if lower.contains('%') && lower.contains("/s") {
            return false;
        }
        lower.contains("no such file")
            || lower.contains("failure")
            || lower.contains("permission denied")
            || lower.contains("not a regular file")
            || lower.contains("not a directory")
            || lower.contains("not found")
            || lower.contains("couldn't")
            || lower.contains("unable to")
            || lower.starts_with("can't ")
    };
    transcript.split(['\n', '\r']).find(|line| failed(line)).map(|line| line.trim().trim_start_matches("sftp>").trim().to_string())
}

fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for next in chars.by_ref() {
                    if next.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        if ch == '\u{8}' {
            out.pop();
            continue;
        }
        out.push(ch);
    }
    out
}

fn parse_ls(text: &str, dir: &str) -> Vec<RemoteEntry> {
    let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let mut entries = Vec::new();
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        let shown = line.trim_start();
        if shown.is_empty() || shown.starts_with("sftp>") || shown.starts_with("ls ") {
            continue;
        }
        let Some(kind_char) = shown.chars().next() else { continue };
        if kind_char != 'd' && kind_char != '-' && kind_char != 'l' {
            continue;
        }
        let Some((name, size, modified, mode)) = parse_ls_line(shown, &months) else { continue };
        if name.is_empty() || name == "." || name == ".." {
            continue;
        }
        entries.push(RemoteEntry {
            path: join_remote(dir, &name),
            name,
            kind: if kind_char == 'd' { "folder" } else if kind_char == 'l' { "link" } else { "file" }.into(),
            size,
            modified,
            mode,
        });
    }
    entries
}

fn parse_ls_line(line: &str, months: &[&str]) -> Option<(String, u64, String, String)> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    let month_at = tokens.iter().position(|token| months.contains(token))?;
    if month_at + 3 >= tokens.len() {
        return None;
    }
    let month = tokens[month_at];
    let day = tokens[month_at + 1];
    let clock = tokens[month_at + 2];
    let month_pos = find_token(line, month)?;
    let after_month = month_pos + month.len();
    let day_pos = find_token_from(line, day, after_month)?;
    let after_day = day_pos + day.len();
    let clock_pos = find_token_from(line, clock, after_day)?;
    let name_at = clock_pos + clock.len();
    let raw = line.get(name_at..)?.strip_prefix(' ').unwrap_or(line.get(name_at..)?);
    let raw = raw.split(" -> ").next().unwrap_or(raw).trim_end_matches('/');
    let name = raw.rsplit('/').find(|part| !part.is_empty()).unwrap_or(raw);
    let size = tokens.get(month_at.saturating_sub(1)).and_then(|token| token.parse().ok()).unwrap_or(0);
    let modified = tokens[month_at..month_at + 3].join(" ");
    Some((name.to_string(), size, modified, mode_octal(tokens.first().copied().unwrap_or(""))))
}

fn find_token(line: &str, token: &str) -> Option<usize> {
    find_token_from(line, token, 0)
}

fn find_token_from(line: &str, token: &str, from: usize) -> Option<usize> {
    let slice = line.get(from..)?;
    let mut search = 0;
    while let Some(at) = slice[search..].find(token) {
        let index = search + at;
        let before_ok = index == 0 || slice[..index].chars().next_back().is_some_and(char::is_whitespace);
        let after = index + token.len();
        let after_ok = after >= slice.len() || slice[after..].chars().next().is_some_and(char::is_whitespace);
        if before_ok && after_ok {
            return Some(from + index);
        }
        search = index + token.len().max(1);
    }
    None
}

fn join_remote(dir: &str, name: &str) -> String {
    let name = name.trim().trim_matches('/');
    if name.is_empty() || name == "." || name == ".." {
        return normalize_remote_path(dir);
    }
    if dir == "." || dir.is_empty() {
        return name.to_string();
    }
    let dir = dir.trim_end_matches('/');
    if dir.is_empty() {
        return format!("/{name}");
    }
    format!("{dir}/{name}")
}

fn normalize_remote_path(path: &str) -> String {
    let trimmed = path.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == "~" {
        return ".".into();
    }
    if let Some(rest) = trimmed.strip_prefix("~/") {
        return normalize_remote_path(rest);
    }
    let absolute = trimmed.starts_with('/');
    let mut parts = Vec::new();
    for part in trimmed.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            if parts.pop().is_none() && !absolute {
                parts.push("..");
            }
            continue;
        }
        parts.push(part);
    }
    if absolute {
        if parts.is_empty() { "/".into() } else { format!("/{}", parts.join("/")) }
    } else if parts.is_empty() {
        ".".into()
    } else {
        parts.join("/")
    }
}

fn quote(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        if ch == '\\' || ch == '"' {
            out.push('\\');
        }
        out.push(ch);
    }
    out.push('"');
    out
}

fn is_octal_mode(mode: &str) -> bool {
    let chars: Vec<char> = mode.chars().collect();
    (chars.len() == 3 || chars.len() == 4) && chars.iter().all(|ch| ('0'..='7').contains(ch))
}

fn mode_octal(token: &str) -> String {
    let chars: Vec<char> = token.chars().skip(1).take(9).collect();
    if chars.len() < 9 {
        return "644".into();
    }
    let mut special = 0;
    let mut octal = String::new();
    for (index, group) in chars.chunks(3).enumerate() {
        let mut value = 0;
        if group.first().is_some_and(|ch| *ch == 'r') {
            value += 4;
        }
        if group.get(1).is_some_and(|ch| *ch == 'w') {
            value += 2;
        }
        let exec = group.get(2).copied().unwrap_or('-');
        if matches!(exec, 'x' | 's' | 't') {
            value += 1;
        }
        if matches!(exec, 's' | 'S' | 't' | 'T') {
            special += match index {
                0 => 4,
                1 => 2,
                _ => 1,
            };
        }
        octal.push(char::from_digit(value, 8).unwrap_or('0'));
    }
    if special == 0 { octal } else { format!("{special}{octal}") }
}

#[cfg(test)]
mod tests {
    use super::{command_failed, overwrite_questions, parse_ls, parse_progress, prompt_ready, quote, transfer_command, transfer_finished};

    #[test]
    fn strips_directory_prefix_from_ls_names() {
        let text = "\
drwxr-xr-x 5 root root 4096 Dec 11 12:00 /data/.
drwxr-xr-x 3 root root 4096 Dec 13 14:22 /data/..
drwxr-xr-x 2 root root 4096 Dec 11 12:00 /data/chain
-rw-r--r-- 1 root root 41943040 Dec 11 12:00 /data/chain.zip
";
        let entries = parse_ls(text, "/data");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].name, "chain");
        assert_eq!(entries[0].path, "/data/chain");
        assert_eq!(entries[0].kind, "folder");
        assert_eq!(entries[1].name, "chain.zip");
        assert_eq!(entries[1].path, "/data/chain.zip");
        assert_eq!(entries[1].kind, "file");
        assert_eq!(entries[0].mode, "755");
        assert_eq!(entries[1].mode, "644");
    }

    #[test]
    fn reads_sftp_progress_meter() {
        let text = "put \"/tmp/a.bin\" \"/data/a.bin\"\r\n\u{1b}[K\rmy report.pdf          12%   48KB   1.2MB/s 00:03 ETA";
        let progress = parse_progress(text).expect("progress");
        assert_eq!(progress.name, "my report.pdf");
        assert_eq!(progress.percent, 12);
        assert_eq!(progress.transferred, "48KB");
        assert_eq!(progress.rate, "1.2MB/s");
        assert_eq!(progress.eta, "00:03");
        assert!(!progress.stalled);

        let later = format!("{text}\ra.bin                     100%   10MB   8.0MB/s 00:00 ETA\nsftp> ");
        let progress = parse_progress(&later).expect("latest");
        assert_eq!(progress.name, "a.bin");
        assert_eq!(progress.percent, 100);
        assert!(transfer_finished(&later));
        assert!(!transfer_finished("sftp> "));
        assert!(transfer_finished("get \"/data/a.bin\" \"/tmp/a.bin\"\r\nsftp> "));
        assert!(transfer_finished("sftp>\r\nsftp> "));

        let stalled = "notes.txt    4%   1KB   0B/s - stalled -";
        let progress = parse_progress(stalled).expect("stalled");
        assert!(progress.stalled);
        assert!(progress.eta.is_empty());
    }

    #[test]
    fn transfer_command_recurses_for_directories() {
        assert_eq!(transfer_command("put", false, "/tmp/a.bin", "/data/a.bin"), "put \"/tmp/a.bin\" \"/data/a.bin\"");
        assert_eq!(transfer_command("get", true, "/data/logs", "/tmp/logs"), "get -R \"/data/logs\" \"/tmp/logs\"");
    }

    #[test]
    fn reports_the_sftp_error_line() {
        let text = "put \"/tmp/a\" \"/data/a\"\r\nremote open \"/data/a\": Failure\nsftp> ";
        assert_eq!(command_failed(text).as_deref(), Some("remote open \"/data/a\": Failure"));
        assert!(command_failed("a.bin  10%  1KB  1KB/s 00:01 ETA\nsftp> ").is_none());
        assert_eq!(overwrite_questions("File \"/tmp/a\" exists. Overwrite?"), 1);
        assert_eq!(overwrite_questions("overwrite-me.txt  10%  1KB  1KB/s 00:01 ETA"), 0);
    }

    #[test]
    fn keeps_spaces_inside_listed_names() {
        let text = "-rw-r--r-- 1 root root 12 Dec 11 12:00 /data/my  file.txt\n-rw-r--r-- 1 root root 4 Dec 11 12:00 /data/a  b\n";
        let entries = parse_ls(text, "/data");
        assert_eq!(entries[0].name, "my  file.txt");
        assert_eq!(entries[1].name, "a  b");
    }

    #[test]
    fn listing_names_are_not_command_failures() {
        let text = "sftp> ls -la \"/data\"\r\n-rw-r--r-- 1 root root 12 Dec 11 12:00 /data/failure.txt\r\nsftp> ";
        assert!(command_failed(text).is_none());
        assert!(prompt_ready("ls output\r\nsftp> "));
        assert!(!prompt_ready("-rw-r--r-- 1 root root 1 Dec 11 12:00 sftp>"));
        assert_eq!(quote("a\"b\\c"), "\"a\\\"b\\\\c\"");
    }
}
