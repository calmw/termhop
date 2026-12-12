use std::io::{Read, Write};
use std::time::Duration;

use base64::Engine;
use serde::Serialize;
use tauri::Emitter;

use crate::term::{self, Hub};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SerialDevice {
    pub path: String,
    pub name: String,
}

#[tauri::command]
pub fn serial_list() -> Result<Vec<SerialDevice>, String> {
    let ports = serialport::available_ports().map_err(|err| err.to_string())?;
    let mut devices: Vec<SerialDevice> = ports
        .into_iter()
        .map(|port| {
            let name = port.port_name.rsplit('/').next().unwrap_or(&port.port_name).to_string();
            SerialDevice { path: port.port_name, name }
        })
        .filter(|device| device.name.starts_with("cu.") || device.name.starts_with("tty.") || device.path.starts_with("COM"))
        .collect();
    devices.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(devices)
}

#[tauri::command]
pub fn term_open_serial(app: tauri::AppHandle, hub: tauri::State<Hub>, id: String, path: String, baud: u32) -> Result<(), String> {
    let baud = if baud == 0 { 115_200 } else { baud };
    let mut port = serialport::new(&path, baud)
        .timeout(Duration::from_millis(80))
        .open()
        .map_err(|err| format!("无法打开串口: {err}"))?;
    let mut reader = port.try_clone().map_err(|err| format!("无法打开串口: {err}"))?;
    let (tx, rx) = std::sync::mpsc::channel();
    let app_reader = app.clone();
    let id_reader = id.clone();
    std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        loop {
            match reader.read(&mut buf) {
                Ok(0) => continue,
                Ok(size) => {
                    let payload = base64::engine::general_purpose::STANDARD.encode(&buf[..size]);
                    let _ = app_reader.emit(&format!("term-data-{id_reader}"), payload);
                }
                Err(err) if err.kind() == std::io::ErrorKind::TimedOut => continue,
                Err(_) => {
                    let _ = app_reader.emit(&format!("term-exit-{id_reader}"), ());
                    break;
                }
            }
        }
    });
    std::thread::spawn(move || {
        while let Ok(cmd) = rx.recv() {
            match cmd {
                term::PipeCmd::Data(bytes) => {
                    if port.write_all(&bytes).is_err() {
                        break;
                    }
                    let _ = port.flush();
                }
                term::PipeCmd::Resize(_, _) => {}
                term::PipeCmd::Close => break,
            }
        }
    });
    term::adopt(&hub, &id, tx)?;
    Ok(())
}
