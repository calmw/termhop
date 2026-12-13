use std::fs;
use std::path::PathBuf;
use std::time::SystemTime;

use chrono::{DateTime, Local};
use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DirListing {
    pub path: String,
    pub parent: Option<String>,
    pub entries: Vec<DirEntry>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DirEntry {
    pub name: String,
    pub path: String,
    pub kind: String,
    pub size: u64,
    pub modified: String,
}

#[tauri::command]
pub async fn list_dir(path: Option<String>) -> Result<DirListing, String> {
    tauri::async_runtime::spawn_blocking(move || read_dir_listing(path))
        .await
        .map_err(|err| format!("无法读取目录: {err}"))?
}

fn read_dir_listing(path: Option<String>) -> Result<DirListing, String> {
    let current = match path.filter(|value| !value.trim().is_empty()) {
        Some(value) => expand_tilde(value.trim()),
        None => home_dir()?,
    };
    let meta = fs::metadata(&current).map_err(|err| format!("无法打开目录: {err}"))?;
    if !meta.is_dir() {
        return Err("这不是文件夹".into());
    }

    let mut entries = Vec::new();
    let read = fs::read_dir(&current).map_err(|err| format!("无法读取目录: {err}"))?;
    for item in read {
        let item = match item {
            Ok(item) => item,
            Err(_) => continue,
        };
        let file_type = match item.file_type() {
            Ok(file_type) => file_type,
            Err(_) => continue,
        };
        // 跟随符号链接，指向文件夹的链接才能双击进入。
        let meta = fs::metadata(item.path()).ok().or_else(|| item.metadata().ok());
        let is_dir = meta.as_ref().map(|meta| meta.is_dir()).unwrap_or_else(|| file_type.is_dir());
        let modified = meta
            .as_ref()
            .and_then(|meta| meta.modified().ok())
            .map(format_time)
            .unwrap_or_default();
        let size = if is_dir {
            0
        } else {
            meta.map(|meta| meta.len()).unwrap_or(0)
        };
        entries.push(DirEntry {
            name: item.file_name().to_string_lossy().to_string(),
            path: item.path().to_string_lossy().to_string(),
            kind: if is_dir { "folder".into() } else { "file".into() },
            size,
            modified,
        });
    }

    entries.sort_by(|left, right| {
        right
            .kind
            .cmp(&left.kind)
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
    });

    let parent = current.parent().map(|path| path.to_string_lossy().to_string());
    Ok(DirListing {
        path: current.to_string_lossy().to_string(),
        parent,
        entries,
    })
}

fn home_dir() -> Result<PathBuf, String> {
    dirs::home_dir().ok_or_else(|| "找不到用户主目录".into())
}

fn expand_tilde(value: &str) -> PathBuf {
    if value == "~" {
        return home_dir().unwrap_or_else(|_| PathBuf::from(value));
    }
    if let Some(rest) = value.strip_prefix("~/") {
        if let Ok(home) = home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(value)
}

fn format_time(time: SystemTime) -> String {
    DateTime::<Local>::from(time)
        .format("%Y-%m-%d %H:%M")
        .to_string()
}
