use serde::Serialize;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::error::CmdError;

pub struct ServiceDef {
    pub key: &'static str,
    pub title: &'static str,
    pub url: &'static str,
    pub description: &'static str,
}

pub const SERVICES: &[ServiceDef] = &[
    ServiceDef {
        key: "portal",
        title: "Portal UNITEC",
        url: "https://portal.unitec.edu/panelPrincipal.aspx?accion=validarLocal",
        description: "Aplicaciones, perfil, reglamentos y recursos del Portal, dentro de la app.",
    },
    ServiceDef {
        key: "canvas",
        title: "Canvas",
        url: "https://unitechonduras.instructure.com/",
        description: "Cursos, tareas, módulos y anuncios. Vista nativa y acceso web.",
    },
    ServiceDef {
        key: "registro",
        title: "Registro",
        url: "https://registro.unitec.edu/login?ReturnUrl=%2F",
        description: "Servicios financieros, matrícula, información académica y gestión de graduación, dentro de la app.",
    },
];

pub fn service(key: &str) -> Option<&'static ServiceDef> {
    SERVICES.iter().find(|s| s.key == key)
}

#[derive(Serialize)]
pub struct ServiceInfo {
    pub key: &'static str,
    pub title: &'static str,
    pub url: &'static str,
    pub description: &'static str,
}

pub fn catalog() -> Vec<ServiceInfo> {
    SERVICES
        .iter()
        .map(|s| ServiceInfo {
            key: s.key,
            title: s.title,
            url: s.url,
            description: s.description,
        })
        .collect()
}

#[derive(Serialize)]
pub struct OpenedWindow {
    pub label: String,
    pub url: String,
    pub reused: bool,
    pub title: String,
}

fn create_or_focus(app: &AppHandle, label: &str, title: &str, url: &str) -> Result<bool, CmdError> {
    if let Some(window) = app.get_webview_window(label) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return Ok(true);
    }
    let parsed = url
        .parse::<tauri::Url>()
        .map_err(|e| CmdError::new("bad_request", format!("URL inválida: {e}")))?;
    #[allow(unused_mut)]
    let mut builder =
        WebviewWindowBuilder::new(app, label, WebviewUrl::External(parsed)).title(title);
    #[cfg(desktop)]
    {
        builder = builder
            .inner_size(1180.0, 820.0)
            .min_inner_size(380.0, 520.0)
            .center();
    }
    builder.build().map_err(|e| {
        CmdError::new(
            "window_error",
            format!("No se pudo abrir la ventana del servicio: {e}"),
        )
    })?;
    Ok(false)
}

#[tauri::command]
pub fn open_service(app: AppHandle, service: String) -> Result<OpenedWindow, CmdError> {
    let def = self::service(&service)
        .ok_or_else(|| CmdError::new("bad_request", "Servicio desconocido."))?;
    let label = format!("svc-{}", def.key);
    let reused = create_or_focus(&app, &label, def.title, def.url)?;
    Ok(OpenedWindow {
        label,
        url: def.url.to_string(),
        reused,
        title: def.title.to_string(),
    })
}

pub fn validate_canvas_url(raw: &str) -> Result<tauri::Url, CmdError> {
    let parsed = raw
        .parse::<tauri::Url>()
        .map_err(|_| CmdError::new("bad_request", "Enlace de Canvas inválido."))?;
    if parsed.scheme() != "https" || parsed.host_str() != Some("unitechonduras.instructure.com") {
        return Err(CmdError::new(
            "bad_request",
            "Solo se pueden abrir enlaces de unitechonduras.instructure.com.",
        ));
    }
    Ok(parsed)
}

#[tauri::command]
pub fn open_canvas_url(app: AppHandle, url: String) -> Result<OpenedWindow, CmdError> {
    let parsed = validate_canvas_url(&url)?;
    let label = "svc-canvas";
    if let Some(window) = app.get_webview_window(label) {
        window
            .navigate(parsed.clone())
            .map_err(|e| CmdError::new("window_error", format!("No se pudo navegar: {e}")))?;
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return Ok(OpenedWindow {
            label: label.into(),
            url: parsed.to_string(),
            reused: true,
            title: "Canvas".into(),
        });
    }
    create_or_focus(&app, label, "Canvas", parsed.as_str())?;
    Ok(OpenedWindow {
        label: label.into(),
        url: parsed.to_string(),
        reused: false,
        title: "Canvas".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canvas_url_must_be_official() {
        assert!(validate_canvas_url("https://unitechonduras.instructure.com/courses/1").is_ok());
        assert!(validate_canvas_url("http://unitechonduras.instructure.com/courses/1").is_err());
        assert!(validate_canvas_url("https://evil.example/courses/1").is_err());
        assert!(
            validate_canvas_url("https://unitechonduras.instructure.com.evil.example/").is_err()
        );
    }

    #[test]
    fn services_are_unique() {
        for (i, a) in SERVICES.iter().enumerate() {
            for b in &SERVICES[i + 1..] {
                assert_ne!(a.key, b.key);
            }
        }
    }
}
