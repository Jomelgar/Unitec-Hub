use std::fs;
use std::io::Write;
use std::path::PathBuf;

use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::error::CmdError;

pub const CANVAS_TOKEN: &str = "canvas-token";
pub const PORTAL_SESSION: &str = "portal-session";
pub const CANVAS_SESSION: &str = "canvas-session";
pub const REGISTRO_SESSION: &str = "registro-session";

const KEYRING_SERVICE: &str = "edu.unitec.hub";

#[derive(Clone, Serialize)]
pub struct TokenState {
    pub has_token: bool,
    pub storage: Option<String>,
}

#[cfg(desktop)]
mod keychain {
    use super::KEYRING_SERVICE;

    pub fn get(name: &str) -> Result<Option<String>, String> {
        let entry = keyring::Entry::new(KEYRING_SERVICE, name).map_err(|e| e.to_string())?;
        match entry.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn set(name: &str, secret: &str) -> Result<(), String> {
        let entry = keyring::Entry::new(KEYRING_SERVICE, name).map_err(|e| e.to_string())?;
        entry.set_password(secret).map_err(|e| e.to_string())
    }

    pub fn delete(name: &str) -> Result<(), String> {
        let entry = keyring::Entry::new(KEYRING_SERVICE, name).map_err(|e| e.to_string())?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

#[cfg(mobile)]
mod keychain {
    pub fn get(_name: &str) -> Result<Option<String>, String> {
        Ok(None)
    }

    pub fn set(_name: &str, _secret: &str) -> Result<(), String> {
        Err("sin llavero del sistema en esta plataforma".into())
    }

    pub fn delete(_name: &str) -> Result<(), String> {
        Ok(())
    }
}

fn secret_file(app: &AppHandle, name: &str) -> Result<PathBuf, CmdError> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| CmdError::internal(format!("No se encontró la carpeta de datos: {e}")))?;
    fs::create_dir_all(&dir)
        .map_err(|e| CmdError::internal(format!("No se pudo crear la carpeta de datos: {e}")))?;
    Ok(dir.join(name))
}

fn read_file(app: &AppHandle, name: &str) -> Option<String> {
    let path = secret_file(app, name).ok()?;
    fs::read_to_string(path)
        .ok()
        .map(|value| value.trim().to_string())
}

fn write_file(app: &AppHandle, name: &str, secret: &str) -> Result<(), CmdError> {
    let path = secret_file(app, name)?;
    let mut options = fs::OpenOptions::new();
    options.create(true).write(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(&path)
        .map_err(|e| CmdError::internal(format!("No se pudo guardar el dato: {e}")))?;
    file.write_all(secret.as_bytes())
        .map_err(|e| CmdError::internal(format!("No se pudo guardar el dato: {e}")))
}

fn remove_file(app: &AppHandle, name: &str) {
    if let Ok(path) = secret_file(app, name) {
        let _ = fs::remove_file(path);
    }
}

pub fn save_secret(app: &AppHandle, name: &str, secret: &str) -> Result<(), CmdError> {
    match keychain::set(name, secret) {
        Ok(()) => {
            remove_file(app, name);
            Ok(())
        }
        Err(_) => write_file(app, name, secret),
    }
}

pub fn load_secret(app: &AppHandle, name: &str) -> Option<(String, &'static str)> {
    if let Ok(Some(secret)) = keychain::get(name) {
        if !secret.is_empty() {
            return Some((secret, "keyring"));
        }
    }
    read_file(app, name)
        .filter(|secret| !secret.is_empty())
        .map(|secret| (secret, "file"))
}

pub fn secret_state(app: &AppHandle, name: &str) -> TokenState {
    match load_secret(app, name) {
        Some((_, storage)) => TokenState {
            has_token: true,
            storage: Some(storage.to_string()),
        },
        None => TokenState {
            has_token: false,
            storage: None,
        },
    }
}

pub fn delete_secret(app: &AppHandle, name: &str) {
    let _ = keychain::delete(name);
    remove_file(app, name);
}
