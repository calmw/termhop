use portable_pty::CommandBuilder;
use serde::{Deserialize, Serialize};

use crate::db::{self, Db};
use crate::sshutil;
use crate::term::{self, Hub};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Forward {
    pub id: String,
    pub host_id: String,
    pub label: String,
    pub kind: String,
    pub bind_port: u16,
    pub target_host: String,
    pub target_port: u16,
    pub running: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForwardInput {
    pub id: Option<String>,
    pub host_id: String,
    pub label: String,
    pub kind: String,
    pub bind_port: u16,
    pub target_host: String,
    pub target_port: u16,
}

#[tauri::command]
pub fn forwards_list(db: tauri::State<Db>, hub: tauri::State<Hub>) -> Result<Vec<Forward>, String> {
    Ok(db::list_forwards(&db)?
        .into_iter()
        .map(|row| Forward {
            running: term::session_alive(&hub, &row.id),
            id: row.id,
            host_id: row.host_id,
            label: row.label,
            kind: row.kind,
            bind_port: row.bind_port,
            target_host: row.target_host,
            target_port: row.target_port,
        })
        .collect())
}

#[tauri::command]
pub fn forwards_save(db: tauri::State<Db>, input: ForwardInput) -> Result<Forward, String> {
    if input.bind_port == 0 {
        return Err("请填写本地端口".into());
    }
    let kind = match input.kind.as_str() {
        "remote" => "remote",
        "dynamic" => "dynamic",
        _ => "local",
    };
    if kind != "dynamic" && (input.target_host.trim().is_empty() || input.target_port == 0) {
        return Err("请填写目标地址和端口".into());
    }
    let row = db::save_forward(&db, &input.host_id, input.id.as_deref(), &input.label, kind, input.bind_port, input.target_host.trim(), input.target_port)?;
    Ok(Forward {
        running: false,
        id: row.id,
        host_id: row.host_id,
        label: row.label,
        kind: row.kind,
        bind_port: row.bind_port,
        target_host: row.target_host,
        target_port: row.target_port,
    })
}

#[tauri::command]
pub fn forwards_delete(db: tauri::State<Db>, hub: tauri::State<Hub>, id: String) -> Result<(), String> {
    let _ = term::term_close(hub, id.clone());
    db::delete_forward(&db, &id)
}

#[tauri::command]
pub fn forwards_start(app: tauri::AppHandle, db: tauri::State<Db>, hub: tauri::State<Hub>, id: String) -> Result<(), String> {
    let forward = db::list_forwards(&db)?.into_iter().find(|row| row.id == id).ok_or("找不到这条转发")?;
    let host = db::host_for_connect(&db, &forward.host_id)?;
    sshutil::require_unlocked(&host)?;
    let spec = match forward.kind.as_str() {
        "remote" => format!("-R"),
        "dynamic" => format!("-D"),
        _ => format!("-L"),
    };
    let binding = if forward.kind == "dynamic" {
        format!("127.0.0.1:{}", forward.bind_port)
    } else if forward.kind == "remote" {
        format!("127.0.0.1:{}:{}:{}", forward.bind_port, forward.target_host, forward.target_port)
    } else {
        format!("127.0.0.1:{}:{}:{}", forward.bind_port, forward.target_host, forward.target_port)
    };
    let (args, fill) = sshutil::plan(&host);
    let mut cmd = CommandBuilder::new("ssh");
    cmd.arg("-N");
    cmd.arg("-p");
    cmd.arg(host.port.to_string());
    sshutil::push_args(&mut cmd, &args);
    cmd.arg(spec);
    cmd.arg(binding);
    cmd.arg(sshutil::destination(&host));
    term::open_filled(&app, &hub, &forward.id, cmd, 80, 24, fill)?;
    Ok(())
}

#[tauri::command]
pub fn forwards_stop(hub: tauri::State<Hub>, id: String) -> Result<(), String> {
    term::term_close(hub, id)
}
