use std::sync::Mutex;

use aes_gcm::aead::Aead;
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use argon2::{Algorithm, Argon2, Params, Version};
use base64::Engine;
use hmac::{Hmac, Mac};
use rand::RngCore;
use sha1::Sha1;

use tauri::Manager;

use crate::db::{self, Db};

const VERIFIER: &str = "termhop-vault-ok";
const PREFIX: &str = "v1:";

static KEY: Mutex<Option<[u8; 32]>> = Mutex::new(None);

pub struct Vault;

impl Default for Vault {
    fn default() -> Self {
        Self
    }
}

pub enum Secret {
    Open(String),
    Locked,
}

pub fn is_sealed(stored: &str) -> bool {
    stored.starts_with(PREFIX)
}

fn key_of(_vault: &Vault) -> Option<[u8; 32]> {
    KEY.lock().ok().and_then(|guard| *guard)
}

fn set_key(key: Option<[u8; 32]>) -> Result<(), String> {
    let mut slot = KEY.lock().map_err(|err| err.to_string())?;
    *slot = key;
    Ok(())
}

pub fn configured(db: &Db) -> Result<bool, String> {
    db::vault_configured(db)
}

pub fn reveal(stored: &str) -> Result<Secret, String> {
    if !is_sealed(stored) {
        return Ok(Secret::Open(stored.to_string()));
    }
    let Some(key) = KEY.lock().ok().and_then(|guard| *guard) else {
        return Ok(Secret::Locked);
    };
    Ok(Secret::Open(open_with(&key, stored)?))
}

pub fn protect(db: &Db, plain: &str) -> Result<String, String> {
    if !configured(db)? {
        return Ok(plain.to_string());
    }
    let Some(key) = KEY.lock().ok().and_then(|guard| *guard) else {
        return Err("凭据库已锁定".into());
    };
    if plain.is_empty() {
        return Ok(String::new());
    }
    seal_with(&key, plain)
}

#[tauri::command]
pub fn vault_status(db: tauri::State<Db>, vault: tauri::State<Vault>) -> Result<VaultStatus, String> {
    Ok(VaultStatus {
        configured: configured(&db)?,
        unlocked: key_of(&vault).is_some(),
    })
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultStatus {
    pub configured: bool,
    pub unlocked: bool,
}

#[tauri::command]
pub fn vault_setup(db: tauri::State<Db>, _vault: tauri::State<Vault>, password: String, confirm: String) -> Result<(), String> {
    if configured(&db)? {
        return Err("凭据库已经设置".into());
    }
    check_password(&password, &confirm)?;
    let salt = random_bytes(16);
    let key = derive(&password, &salt)?;
    let verifier = seal_with(&key, VERIFIER)?;
    set_key(Some(key))?;
    let saved = db::vault_save(&db, &salt, &verifier).and_then(|_| db::reencrypt_secrets(&db, |plain| {
        if plain.is_empty() || is_sealed(plain) {
            Ok(plain.to_string())
        } else {
            seal_with(&key, plain)
        }
    }));
    if let Err(err) = saved {
        set_key(None)?;
        return Err(err);
    }
    Ok(())
}

#[tauri::command]
pub fn vault_unlock(db: tauri::State<Db>, _vault: tauri::State<Vault>, password: String) -> Result<(), String> {
    let (salt, verifier) = db::vault_load(&db)?;
    let key = derive(&password, &salt)?;
    let opened = open_with(&key, &verifier)?;
    if opened != VERIFIER {
        return Err("主密码不正确".into());
    }
    set_key(Some(key))
}

#[tauri::command]
pub fn vault_lock(_vault: tauri::State<Vault>) -> Result<(), String> {
    set_key(None)
}

#[tauri::command]
pub fn vault_touch_enable(app: tauri::AppHandle, vault: tauri::State<Vault>) -> Result<(), String> {
    let key = key_of(&vault).ok_or("凭据库已锁定")?;
    touch(&app, "store", Some(&key))?;
    Ok(())
}

#[tauri::command]
pub fn vault_touch_unlock(app: tauri::AppHandle, db: tauri::State<Db>, _vault: tauri::State<Vault>) -> Result<(), String> {
    if !configured(&db)? {
        return Err("还没有设置主密码".into());
    }
    let bytes = touch(&app, "load", None)?;
    if bytes.len() != 32 {
        return Err("Touch ID 没有读到密钥".into());
    }
    let mut key = [0u8; 32];
    key.copy_from_slice(&bytes);
    let (_, verifier) = db::vault_load(&db)?;
    let opened = open_with(&key, &verifier)?;
    if opened != VERIFIER {
        return Err("Touch ID 里的密钥已经失效".into());
    }
    set_key(Some(key))
}

fn check_password(password: &str, confirm: &str) -> Result<(), String> {
    if password.chars().count() < 8 {
        return Err("主密码至少 8 位".into());
    }
    if password != confirm {
        return Err("两次输入的主密码不一致".into());
    }
    Ok(())
}

fn derive(password: &str, salt: &[u8]) -> Result<[u8; 32], String> {
    let params = Params::new(19_456, 2, 1, Some(32)).map_err(|err| err.to_string())?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut key = [0u8; 32];
    argon
        .hash_password_into(password.as_bytes(), salt, &mut key)
        .map_err(|err| err.to_string())?;
    Ok(key)
}

fn seal_with(key: &[u8; 32], plain: &str) -> Result<String, String> {
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|err| err.to_string())?;
    let mut nonce_bytes = [0u8; 12];
    rand::rngs::OsRng.fill_bytes(&mut nonce_bytes);
    let cipher_text = cipher
        .encrypt(Nonce::from_slice(&nonce_bytes), plain.as_bytes())
        .map_err(|_| "无法加密凭据".to_string())?;
    let mut packed = nonce_bytes.to_vec();
    packed.extend(cipher_text);
    Ok(format!("{PREFIX}{}", base64::engine::general_purpose::STANDARD.encode(packed)))
}

fn open_with(key: &[u8; 32], stored: &str) -> Result<String, String> {
    let packed = stored.strip_prefix(PREFIX).ok_or("凭据格式不对")?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(packed)
        .map_err(|_| "凭据格式不对".to_string())?;
    if bytes.len() < 13 {
        return Err("凭据格式不对".into());
    }
    let (nonce, cipher_text) = bytes.split_at(12);
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|err| err.to_string())?;
    let plain = cipher
        .decrypt(Nonce::from_slice(nonce), cipher_text)
        .map_err(|_| "主密码不正确".to_string())?;
    String::from_utf8(plain).map_err(|_| "凭据格式不对".to_string())
}

fn random_bytes(len: usize) -> Vec<u8> {
    let mut bytes = vec![0u8; len];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    bytes
}

fn touch(app: &tauri::AppHandle, action: &str, key: Option<&[u8; 32]>) -> Result<Vec<u8>, String> {
    let script = touchid_script(app)?;
    let mut command = std::process::Command::new("swift");
    command.arg(&script).arg(action).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    let mut child = command.spawn().map_err(|_| "这台 Mac 上找不到 swift，无法使用 Touch ID".to_string())?;
    if let Some(key) = key {
        use std::io::Write;
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(key).map_err(|err| err.to_string())?;
        }
    }
    let output = child.wait_with_output().map_err(|err| err.to_string())?;
    if !output.status.success() {
        let message = String::from_utf8_lossy(&output.stderr);
        if message.contains("unavailable") {
            return Err("这台 Mac 没有可用的 Touch ID".into());
        }
        if message.contains("denied") {
            return Err("Touch ID 已取消".into());
        }
        return Err("Touch ID 没有完成".into());
    }
    Ok(output.stdout)
}

fn touchid_script(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    if let Ok(dir) = app.path().resource_dir() {
        let bundled = dir.join("touchid.swift");
        if bundled.exists() {
            return Ok(bundled);
        }
    }
    let dev = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("touchid.swift");
    if dev.exists() {
        return Ok(dev);
    }
    Err("找不到 Touch ID 脚本".into())
}

pub fn totp_now(secret: &str) -> Result<String, String> {
    let key = base32_decode(secret.trim())?;
    if key.is_empty() {
        return Err("一次性密钥是空的".into());
    }
    let counter = (std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|err| err.to_string())?
        .as_secs()
        / 30)
        .to_be_bytes();
    let mut mac = <Hmac<Sha1> as Mac>::new_from_slice(&key).map_err(|_| "一次性密钥无效".to_string())?;
    mac.update(&counter);
    let digest = mac.finalize().into_bytes();
    let offset = (digest[19] & 0x0f) as usize;
    let binary = u32::from_be_bytes([digest[offset], digest[offset + 1], digest[offset + 2], digest[offset + 3]]) & 0x7fff_ffff;
    Ok(format!("{:06}", binary % 1_000_000))
}

fn base32_decode(input: &str) -> Result<Vec<u8>, String> {
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut buffer = 0u32;
    let mut bits = 0;
    let mut out = Vec::new();
    for byte in input.bytes() {
        if byte == b' ' || byte == b'-' || byte == b'=' {
            continue;
        }
        let value = alphabet.iter().position(|item| *item == byte.to_ascii_uppercase()).ok_or("一次性密钥不是 Base32")?;
        buffer = (buffer << 5) | value as u32;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::{base32_decode, open_with, seal_with};

    #[test]
    fn seal_roundtrip() {
        let key = [7u8; 32];
        let sealed = seal_with(&key, "secret").unwrap();
        assert!(sealed.starts_with("v1:"));
        assert_eq!(open_with(&key, &sealed).unwrap(), "secret");
    }

    #[test]
    fn base32_known_vector() {
        let decoded = base32_decode("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ").unwrap();
        assert_eq!(decoded, b"12345678901234567890");
    }
}
