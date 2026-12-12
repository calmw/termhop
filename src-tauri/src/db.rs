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
            "SELECT id, label, hostname, port, username, group_name, color, key_path, auth_method, password, created_at, last_connected_at
             FROM hosts
             ORDER BY last_connected_at DESC, label COLLATE NOCASE",
        )
        .map_err(|err| err.to_string())?;
    let rows = stmt
        .query_map([], map_host)
        .map_err(|err| err.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|err| err.to_string())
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
    let auth_method = if input.auth_method == "password" {
        "password"
    } else {
        "key"
    };
    let (key_path, password) = if auth_method == "password" {
        (String::new(), input.password)
    } else {
        (input.key_path.trim().to_string(), String::new())
    };
    let conn = db.0.lock().map_err(|err| err.to_string())?;

    if let Some(id) = input.id.filter(|id| !id.is_empty()) {
        conn.execute(
            "UPDATE hosts
             SET label = ?1, hostname = ?2, port = ?3, username = ?4, group_name = ?5, color = ?6, key_path = ?7, auth_method = ?8, password = ?9
             WHERE id = ?10",
            params![label, hostname, port, username, group_name, color, key_path, auth_method, password, id],
        )
        .map_err(|err| err.to_string())?;
        return load_host(&conn, &id);
    }

    let id = Uuid::new_v4().to_string();
    let created_at = now();
    conn.execute(
        "INSERT INTO hosts (id, label, hostname, port, username, group_name, color, key_path, auth_method, password, created_at, last_connected_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 0)",
        params![id, label, hostname, port, username, group_name, color, key_path, auth_method, password, created_at],
    )
    .map_err(|err| err.to_string())?;
    load_host(&conn, &id)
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
        "SELECT id, label, hostname, port, username, group_name, color, key_path, auth_method, password, created_at, last_connected_at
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
