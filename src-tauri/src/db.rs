use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use tauri::State;
use uuid::Uuid;

pub struct Db(pub Mutex<Connection>);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Host {
    pub id: String,
    pub label: String,
    pub hostname: String,
    pub port: u16,
    pub username: String,
    pub group_name: String,
    pub color: String,
    pub key_path: String,
    pub auth_method: String,
    pub password: String,
    pub forward_agent: bool,
    pub totp_secret: String,
    pub secret_locked: bool,
    pub created_at: i64,
    pub last_connected_at: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostInput {
    pub id: Option<String>,
    pub label: String,
    pub hostname: String,
    pub port: u16,
    pub username: String,
    pub group_name: String,
    pub color: String,
    pub key_path: String,
    pub auth_method: String,
    pub password: String,
    pub forward_agent: bool,
    pub totp_secret: String,
}

pub fn open() -> Result<Db, String> {
    let path = database_path()?;
    let conn = Connection::open(&path).map_err(|err| err.to_string())?;
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS hosts (
            id TEXT PRIMARY KEY,
            label TEXT NOT NULL,
            hostname TEXT NOT NULL,
            port INTEGER NOT NULL,
            username TEXT NOT NULL,
            group_name TEXT NOT NULL,
            color TEXT NOT NULL,
            key_path TEXT NOT NULL DEFAULT '',
            created_at INTEGER NOT NULL,
            last_connected_at INTEGER NOT NULL DEFAULT 0
        );",
    )
    .map_err(|err| err.to_string())?;
    ensure_column(
        &conn,
        "auth_method",
        "ALTER TABLE hosts ADD COLUMN auth_method TEXT NOT NULL DEFAULT 'key'",
    )?;
    ensure_column(
        &conn,
        "password",
        "ALTER TABLE hosts ADD COLUMN password TEXT NOT NULL DEFAULT ''",
    )?;
    ensure_column(
        &conn,
        "forward_agent",
        "ALTER TABLE hosts ADD COLUMN forward_agent INTEGER NOT NULL DEFAULT 0",
    )?;
    ensure_column(
        &conn,
        "totp_secret",
        "ALTER TABLE hosts ADD COLUMN totp_secret TEXT NOT NULL DEFAULT ''",
    )?;
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS vault (
            id INTEGER PRIMARY KEY CHECK (id = 1),
            salt BLOB NOT NULL,
            verifier TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS snippets (
            id TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            body TEXT NOT NULL,
            created_at INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS forwards (
            id TEXT PRIMARY KEY,
            host_id TEXT NOT NULL,
            label TEXT NOT NULL,
            kind TEXT NOT NULL,
            bind_port INTEGER NOT NULL,
            target_host TEXT NOT NULL,
            target_port INTEGER NOT NULL
        );",
    )
    .map_err(|err| err.to_string())?;
    Ok(Db(Mutex::new(conn)))
}

pub fn touch_connected(db: &Db, id: &str) -> Result<(), String> {
    let conn = db.0.lock().map_err(|err| err.to_string())?;
    conn.execute(
        "UPDATE hosts SET last_connected_at = ?1 WHERE id = ?2",
        params![now(), id],
    )
    .map_err(|err| err.to_string())?;
    Ok(())
}

pub fn list_hosts(db: &Db) -> Result<Vec<Host>, String> {
    let conn = db.0.lock().map_err(|err| err.to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT id, label, hostname, port, username, group_name, color, key_path, auth_method, password, created_at, last_connected_at, forward_agent, totp_secret
             FROM hosts
             ORDER BY last_connected_at DESC, label COLLATE NOCASE",
        )
        .map_err(|err| err.to_string())?;
    let rows = stmt
        .query_map([], map_host)
        .map_err(|err| err.to_string())?;
    let mut hosts = rows.collect::<Result<Vec<_>, _>>().map_err(|err| err.to_string())?;
    for host in &mut hosts {
        reveal_host(host)?;
    }
    Ok(hosts)
}

pub fn host_for_connect(db: &Db, id: &str) -> Result<Host, String> {
    let conn = db.0.lock().map_err(|err| err.to_string())?;
    let mut host = load_host(&conn, id)?;
    reveal_host(&mut host)?;
    Ok(host)
}

#[tauri::command]
pub fn hosts_list(db: State<Db>) -> Result<Vec<Host>, String> {
    list_hosts(db.inner())
}

#[tauri::command]
pub fn hosts_save(db: State<Db>, input: HostInput) -> Result<Host, String> {
    let hostname = input.hostname.trim().to_string();
    if hostname.is_empty() {
        return Err("请填写地址".into());
    }
    let port = if input.port == 0 { 22 } else { input.port };
    let label = {
        let trimmed = input.label.trim();
        if trimmed.is_empty() {
            hostname.clone()
        } else {
            trimmed.to_string()
        }
    };
    let username = {
        let trimmed = input.username.trim();
        if trimmed.is_empty() {
            std::env::var("USER").unwrap_or_else(|_| "root".into())
        } else {
            trimmed.to_string()
        }
    };
    let group_name = {
        let trimmed = input.group_name.trim();
        if trimmed.is_empty() {
            "个人".to_string()
        } else {
            trimmed.to_string()
        }
    };
    let color = if input.color.trim().is_empty() {
        "orange".to_string()
    } else {
        input.color.trim().to_string()
    };
    let auth_method = match input.auth_method.as_str() {
        "password" => "password",
        "agent" => "agent",
        _ => "key",
    };
    let key_path = if auth_method == "password" {
        String::new()
    } else {
        input.key_path.trim().to_string()
    };
    let forward_agent = input.forward_agent && auth_method != "password";
    let existing = match input.id.as_deref().filter(|id| !id.is_empty()) {
        Some(id) => Some(load_raw(db.inner(), id)?),
        None => None,
    };
    let password = store_secret(
        db.inner(),
        existing.as_ref().map(|host| host.password.as_str()).unwrap_or(""),
        if auth_method == "password" { &input.password } else { "" },
        auth_method != "password",
    )?;
    let totp_secret = store_secret(
        db.inner(),
        existing.as_ref().map(|host| host.totp_secret.as_str()).unwrap_or(""),
        input.totp_secret.trim(),
        false,
    )?;
    let conn = db.0.lock().map_err(|err| err.to_string())?;

    if let Some(id) = input.id.filter(|id| !id.is_empty()) {
        conn.execute(
            "UPDATE hosts
             SET label = ?1, hostname = ?2, port = ?3, username = ?4, group_name = ?5, color = ?6, key_path = ?7, auth_method = ?8, password = ?9, forward_agent = ?10, totp_secret = ?11
             WHERE id = ?12",
            params![label, hostname, port, username, group_name, color, key_path, auth_method, password, forward_agent, totp_secret, id],
        )
        .map_err(|err| err.to_string())?;
        let mut host = load_host(&conn, &id)?;
        drop(conn);
        reveal_host(&mut host)?;
        return Ok(host);
    }

    let id = Uuid::new_v4().to_string();
    let created_at = now();
    conn.execute(
        "INSERT INTO hosts (id, label, hostname, port, username, group_name, color, key_path, auth_method, password, forward_agent, totp_secret, created_at, last_connected_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, 0)",
        params![id, label, hostname, port, username, group_name, color, key_path, auth_method, password, forward_agent, totp_secret, created_at],
    )
    .map_err(|err| err.to_string())?;
    let mut host = load_host(&conn, &id)?;
    drop(conn);
    reveal_host(&mut host)?;
    Ok(host)
}

#[tauri::command]
pub fn hosts_delete(db: State<Db>, id: String) -> Result<(), String> {
    let conn = db.0.lock().map_err(|err| err.to_string())?;
    conn.execute("DELETE FROM hosts WHERE id = ?1", params![id])
        .map_err(|err| err.to_string())?;
    Ok(())
}

fn load_host(conn: &Connection, id: &str) -> Result<Host, String> {
    conn.query_row(
        "SELECT id, label, hostname, port, username, group_name, color, key_path, auth_method, password, created_at, last_connected_at, forward_agent, totp_secret
         FROM hosts WHERE id = ?1",
        params![id],
        map_host,
    )
    .map_err(|err| err.to_string())
}

fn map_host(row: &rusqlite::Row) -> rusqlite::Result<Host> {
    Ok(Host {
        id: row.get(0)?,
        label: row.get(1)?,
        hostname: row.get(2)?,
        port: row.get(3)?,
        username: row.get(4)?,
        group_name: row.get(5)?,
        color: row.get(6)?,
        key_path: row.get(7)?,
        auth_method: row.get(8)?,
        password: row.get(9)?,
        created_at: row.get(10)?,
        last_connected_at: row.get(11)?,
        forward_agent: row.get::<_, i64>(12)? != 0,
        totp_secret: row.get(13)?,
        secret_locked: false,
    })
}

fn ensure_column(conn: &Connection, name: &str, alter: &str) -> Result<(), String> {
    let mut stmt = conn
        .prepare("PRAGMA table_info(hosts)")
        .map_err(|err| err.to_string())?;
    let names = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|err| err.to_string())?;
    for column in names {
        if column.map_err(|err| err.to_string())? == name {
            return Ok(());
        }
    }
    conn.execute(alter, [])
        .map_err(|err| err.to_string())?;
    Ok(())
}

fn load_raw(db: &Db, id: &str) -> Result<Host, String> {
    let conn = db.0.lock().map_err(|err| err.to_string())?;
    load_host(&conn, id)
}

fn reveal_host(host: &mut Host) -> Result<(), String> {
    match crate::vault::reveal(&host.password)? {
        crate::vault::Secret::Open(value) => host.password = value,
        crate::vault::Secret::Locked => {
            host.password.clear();
            host.secret_locked = true;
        }
    }
    match crate::vault::reveal(&host.totp_secret)? {
        crate::vault::Secret::Open(value) => host.totp_secret = value,
        crate::vault::Secret::Locked => {
            host.totp_secret.clear();
            host.secret_locked = true;
        }
    }
    Ok(())
}

fn store_secret(db: &Db, existing: &str, incoming: &str, clear: bool) -> Result<String, String> {
    if clear {
        return Ok(String::new());
    }
    if crate::vault::configured(db)? {
        if let crate::vault::Secret::Locked = crate::vault::reveal(existing)? {
            if incoming.is_empty() {
                return Ok(existing.to_string());
            }
            return Err("凭据库已锁定".into());
        }
    }
    crate::vault::protect(db, incoming)
}

pub fn vault_configured(db: &Db) -> Result<bool, String> {
    let conn = db.0.lock().map_err(|err| err.to_string())?;
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM vault", [], |row| row.get(0))
        .map_err(|err| err.to_string())?;
    Ok(count > 0)
}

pub fn vault_save(db: &Db, salt: &[u8], verifier: &str) -> Result<(), String> {
    let conn = db.0.lock().map_err(|err| err.to_string())?;
    conn.execute("INSERT INTO vault (id, salt, verifier) VALUES (1, ?1, ?2)", params![salt, verifier])
        .map_err(|err| err.to_string())?;
    Ok(())
}

pub fn vault_load(db: &Db) -> Result<(Vec<u8>, String), String> {
    let conn = db.0.lock().map_err(|err| err.to_string())?;
    conn.query_row("SELECT salt, verifier FROM vault WHERE id = 1", [], |row| Ok((row.get(0)?, row.get(1)?)))
        .map_err(|_| "还没有设置主密码".to_string())
}

pub fn reencrypt_secrets(db: &Db, mut seal: impl FnMut(&str) -> Result<String, String>) -> Result<(), String> {
    let conn = db.0.lock().map_err(|err| err.to_string())?;
    let mut stmt = conn
        .prepare("SELECT id, password, totp_secret FROM hosts")
        .map_err(|err| err.to_string())?;
    let rows = stmt
        .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?)))
        .map_err(|err| err.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|err| err.to_string())?;
    drop(stmt);
    for (id, password, totp) in rows {
        conn.execute(
            "UPDATE hosts SET password = ?1, totp_secret = ?2 WHERE id = ?3",
            params![seal(&password)?, seal(&totp)?, id],
        )
        .map_err(|err| err.to_string())?;
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snippet {
    pub id: String,
    pub title: String,
    pub body: String,
}

#[tauri::command]
pub fn snippets_list(db: State<Db>) -> Result<Vec<Snippet>, String> {
    let conn = db.0.lock().map_err(|err| err.to_string())?;
    let mut stmt = conn
        .prepare("SELECT id, title, body FROM snippets ORDER BY created_at DESC")
        .map_err(|err| err.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok(Snippet {
                id: row.get(0)?,
                title: row.get(1)?,
                body: row.get(2)?,
            })
        })
        .map_err(|err| err.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|err| err.to_string())
}

#[tauri::command]
pub fn snippets_save(db: State<Db>, title: String, body: String) -> Result<Snippet, String> {
    let body = body.trim().to_string();
    if body.is_empty() {
        return Err("片段内容是空的".into());
    }
    let title = {
        let trimmed = title.trim();
        if trimmed.is_empty() { body.lines().next().unwrap_or("snippet").to_string() } else { trimmed.to_string() }
    };
    let id = Uuid::new_v4().to_string();
    let conn = db.0.lock().map_err(|err| err.to_string())?;
    conn.execute(
        "INSERT INTO snippets (id, title, body, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![id, title, body, now()],
    )
    .map_err(|err| err.to_string())?;
    Ok(Snippet { id, title, body })
}

#[tauri::command]
pub fn snippets_delete(db: State<Db>, id: String) -> Result<(), String> {
    let conn = db.0.lock().map_err(|err| err.to_string())?;
    conn.execute("DELETE FROM snippets WHERE id = ?1", params![id]).map_err(|err| err.to_string())?;
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ForwardRow {
    pub id: String,
    pub host_id: String,
    pub label: String,
    pub kind: String,
    pub bind_port: u16,
    pub target_host: String,
    pub target_port: u16,
}

pub fn list_forwards(db: &Db) -> Result<Vec<ForwardRow>, String> {
    let conn = db.0.lock().map_err(|err| err.to_string())?;
    let mut stmt = conn
        .prepare("SELECT id, host_id, label, kind, bind_port, target_host, target_port FROM forwards ORDER BY label COLLATE NOCASE")
        .map_err(|err| err.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok(ForwardRow {
                id: row.get(0)?,
                host_id: row.get(1)?,
                label: row.get(2)?,
                kind: row.get(3)?,
                bind_port: row.get(4)?,
                target_host: row.get(5)?,
                target_port: row.get(6)?,
            })
        })
        .map_err(|err| err.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|err| err.to_string())
}

pub fn save_forward(
    db: &Db,
    host_id: &str,
    id: Option<&str>,
    label: &str,
    kind: &str,
    bind_port: u16,
    target_host: &str,
    target_port: u16,
) -> Result<ForwardRow, String> {
    let label = if label.trim().is_empty() { format!("{kind} {bind_port}") } else { label.trim().to_string() };
    let conn = db.0.lock().map_err(|err| err.to_string())?;
    let id = if let Some(id) = id.filter(|id| !id.is_empty()) {
        conn.execute(
            "UPDATE forwards SET host_id = ?1, label = ?2, kind = ?3, bind_port = ?4, target_host = ?5, target_port = ?6 WHERE id = ?7",
            params![host_id, label, kind, bind_port, target_host, target_port, id],
        )
        .map_err(|err| err.to_string())?;
        id.to_string()
    } else {
        let id = Uuid::new_v4().to_string();
        conn.execute(
            "INSERT INTO forwards (id, host_id, label, kind, bind_port, target_host, target_port) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![id, host_id, label, kind, bind_port, target_host, target_port],
        )
        .map_err(|err| err.to_string())?;
        id
    };
    Ok(ForwardRow {
        id,
        host_id: host_id.to_string(),
        label,
        kind: kind.to_string(),
        bind_port,
        target_host: target_host.to_string(),
        target_port,
    })
}

pub fn delete_forward(db: &Db, id: &str) -> Result<(), String> {
    let conn = db.0.lock().map_err(|err| err.to_string())?;
    conn.execute("DELETE FROM forwards WHERE id = ?1", params![id]).map_err(|err| err.to_string())?;
    Ok(())
}

fn database_path() -> Result<PathBuf, String> {
    let base = dirs::data_dir().ok_or("找不到本机数据目录")?;
    let dir = base.join("TermHop");
    std::fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
    Ok(dir.join("termhop.db"))
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}
