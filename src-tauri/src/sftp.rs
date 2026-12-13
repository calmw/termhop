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
}

#[tauri::command]
pub async fn sftp_mkdir(db: tauri::State<'_, Db>, host_id: String, path: String, ticket: u64) -> Result<(), String> {
    let host = connect_host(&db, &host_id)?;
    let command = format!("mkdir {}", quote(&path));
    kept(host, ticket, command, false, |_| Ok(())).await
}

#[tauri::command]
pub async fn sftp_rename(db: tauri::State<'_, Db>, host_id: String, from: String, to: String, ticket: u64) -> Result<(), String> {
    let host = connect_host(&db, &host_id)?;
    let command = format!("rename {} {}", quote(&from), quote(&to));
    kept(host, ticket, command, false, |_| Ok(())).await
}

#[tauri::command]
pub async fn sftp_remove(db: tauri::State<'_, Db>, host_id: String, path: String, kind: String, ticket: u64) -> Result<(), String> {
    let host = connect_host(&db, &host_id)?;
    let verb = if kind == "folder" { "rmdir" } else { "rm" };
    let command = format!("{verb} {}", quote(&path));
    kept(host, ticket, command, false, |_| Ok(())).await
}

#[tauri::command]
pub async fn sftp_upload(app: AppHandle, db: tauri::State<'_, Db>, host_id: String, local_path: String, remote_dir: String) -> Result<(), String> {
    let host = connect_host(&db, &host_id)?;
    let name = std::path::Path::new(&local_path)
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .ok_or("无法识别本地文件名")?;
    let remote = join_remote(&remote_dir, &name);
    let meta = std::fs::metadata(&local_path).map_err(|err| format!("无法读取本地文件: {err}"))?;
    let command = transfer_command("put", meta.is_dir(), &local_path, &remote);
    // The transfer waits on SSH for the whole file. Running that on the window
    // thread freezes the UI, including the progress bar, until it returns.
    tauri::async_runtime::spawn_blocking(move || transfer(&app, &host, "upload", &name, &command))
        .await
        .map_err(|err| format!("传输任务中断: {err}"))?
}

#[tauri::command]
pub async fn sftp_chmod(db: tauri::State<'_, Db>, host_id: String, path: String, mode: String, ticket: u64) -> Result<(), String> {
    if !is_octal_mode(&mode) {
        return Err("权限需要是 3 位或 4 位八进制，例如 644".into());
    }
    let host = connect_host(&db, &host_id)?;
    let command = format!("chmod {mode} {}", quote(&path));
    kept(host, ticket, command, false, |_| Ok(())).await
}

#[tauri::command]
pub fn sftp_disconnect(host_id: String, ticket: u64) {
    retire_session(&host_id, ticket);
}

#[tauri::command]
pub async fn sftp_download(app: AppHandle, db: tauri::State<'_, Db>, host_id: String, remote_path: String, local_dir: String, kind: String) -> Result<(), String> {
    let host = connect_host(&db, &host_id)?;
    let name = remote_path.rsplit('/').next().filter(|name| !name.is_empty()).unwrap_or("download").to_string();
    let local = std::path::Path::new(&local_dir).join(&name);
    let command = transfer_command("get", kind == "folder", &remote_path, &local.to_string_lossy());
    tauri::async_runtime::spawn_blocking(move || transfer(&app, &host, "download", &name, &command))
        .await
        .map_err(|err| format!("传输任务中断: {err}"))?
}

struct TransferStop {
    killer: Box<dyn ChildKiller + Send + Sync>,
    pid: Option<u32>,
}

static TRANSFER_STOP: AtomicBool = AtomicBool::new(false);
static TRANSFER_KILLER: Mutex<Option<TransferStop>> = Mutex::new(None);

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
        return Err(message);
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

async fn kept<T: Send + 'static>(
    host: Host,
    ticket: u64,
    command: String,
    retry: bool,
    done: impl FnOnce(String) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let output = run_kept(&host, ticket, &command, retry)?;
        done(output)
    })
    .await
    .map_err(|err| format!("操作中断: {err}"))?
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
    let system = native_pty_system();
    let pair = system
        .openpty(PtySize { rows: 24, cols: 120, pixel_width: 0, pixel_height: 0 })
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
        TRANSFER_STOP.store(false, Ordering::SeqCst);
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
                if !password_sent {
                    if let Some(password) = &fill.password {
                        if lower.contains("password:") {
                            writer.write_all(format!("{password}\r").as_bytes()).map_err(|err| err.to_string())?;
                            writer.flush().map_err(|err| err.to_string())?;
                            password_sent = true;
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
                        }
                    }
                }
                if transcript.contains("sftp>") {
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

fn command_failed(transcript: &str) -> Option<String> {
    let failed = |line: &str| {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        if trimmed.is_empty() || lower == "sftp>" || lower.starts_with("put ") || lower.starts_with("get ") || lower.starts_with("sftp> put") || lower.starts_with("sftp> get") {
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
            || lower.contains("couldn't")
            || lower.contains("unable to")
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
        let raw = tokens[month_at + 3..].join(" ");
        let raw = raw.split(" -> ").next().unwrap_or(&raw).trim().trim_end_matches('/');
        let name = raw.rsplit('/').find(|part| !part.is_empty()).unwrap_or(raw);
        if name.is_empty() || name == "." || name == ".." {
            continue;
        }
        let size = tokens.get(month_at.saturating_sub(1)).and_then(|token| token.parse().ok()).unwrap_or(0);
        let modified = tokens[month_at..month_at + 3].join(" ");
        entries.push(RemoteEntry {
            path: join_remote(dir, name),
            name: name.to_string(),
            kind: if kind_char == 'd' { "folder" } else { "file" }.into(),
            size,
            modified,
            mode: mode_octal(tokens.first().copied().unwrap_or("")),
        });
    }
    entries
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
    format!("\"{}\"", value.replace('"', "\\\""))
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
    use super::{command_failed, overwrite_questions, parse_ls, parse_progress, transfer_command, transfer_finished};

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
}
