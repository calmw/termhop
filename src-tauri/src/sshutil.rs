use portable_pty::CommandBuilder;

use crate::db::Host;

pub struct Fill {
    pub password: Option<String>,
    pub totp: Option<String>,
}

pub fn plan(host: &Host) -> (Vec<String>, Fill) {
    let mut args = vec![
        "-o".into(),
        "StrictHostKeyChecking=accept-new".into(),
    ];
    let mut fill = Fill { password: None, totp: None };
    if !host.totp_secret.is_empty() {
        fill.totp = Some(host.totp_secret.clone());
    }
    if host.auth_method == "password" {
        args.push("-o".into());
        args.push("PreferredAuthentications=password,keyboard-interactive".into());
        args.push("-o".into());
        args.push("PubkeyAuthentication=no".into());
        if !host.password.is_empty() {
            fill.password = Some(host.password.clone());
        }
    } else if host.auth_method == "agent" {
        let key_path = expand_tilde(host.key_path.trim());
        if !key_path.is_empty() {
            args.push("-i".into());
            args.push(key_path);
        }
        args.push("-o".into());
        args.push("PreferredAuthentications=publickey".into());
        if host.forward_agent {
            args.push("-A".into());
        }
    } else {
        let key_path = expand_tilde(host.key_path.trim());
        if !key_path.is_empty() {
            args.push("-i".into());
            args.push(key_path);
            args.push("-o".into());
            args.push("IdentitiesOnly=yes".into());
        }
        args.push("-o".into());
        args.push("PreferredAuthentications=publickey".into());
        if host.forward_agent {
            args.push("-A".into());
        }
    }
    (args, fill)
}

pub fn destination(host: &Host) -> String {
    format!("{}@{}", host.username, host.hostname)
}

pub fn push_args(cmd: &mut CommandBuilder, args: &[String]) {
    for arg in args {
        cmd.arg(arg);
    }
}

pub fn expand_tilde(path: &str) -> String {
    let Some(rest) = path.strip_prefix("~/") else {
        if path == "~" {
            return dirs::home_dir()
                .map(|home| home.to_string_lossy().to_string())
                .unwrap_or_else(|| path.to_string());
        }
        return path.to_string();
    };
    match dirs::home_dir() {
        Some(home) => format!("{}/{rest}", home.to_string_lossy()),
        None => path.to_string(),
    }
}

pub fn require_unlocked(host: &Host) -> Result<(), String> {
    if host.secret_locked {
        return Err("凭据库已锁定".into());
    }
    Ok(())
}
