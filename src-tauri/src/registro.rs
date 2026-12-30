use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::Duration;

use reqwest::header::{ACCEPT, COOKIE, ORIGIN, REFERER, SET_COOKIE};
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::webview::cookie::Cookie;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_opener::OpenerExt;
use zeroize::Zeroize;

use crate::error::CmdError;
use crate::portal::validate_external_url;
use crate::secrets;
use crate::services::OpenedWindow;

const BASE_URL: &str = "https://registro.unitec.edu/";
const BASE_DOMAIN: &str = "registro.unitec.edu";
const WEBVIEW_LABEL: &str = "svc-registro";

pub const CAMPUSES: &[(&str, &str)] = &[
    ("1", "Unitec Tegucigalpa"),
    ("2", "Unitec San Pedro Sula"),
    ("3", "Ceutec Tegucigalpa"),
    ("4", "Ceutec La Ceiba"),
    ("5", "Universidad Virtual"),
    ("6", "Ceutec San Pedro Sula"),
    ("1.1", "Unitec Teledocencia"),
    ("3.1", "Ceutec Teledocencia"),
];

fn http() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::limited(8))
            .user_agent("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36 UNITEC-Hub/0.1")
            .build()
            .expect("cliente HTTP válido")
    })
}

fn unauthorized_error() -> CmdError {
    CmdError::new(
        "unauthorized",
        "Tu sesión de Registro expiró o no es válida. Vuelve a iniciar sesión para continuar.",
    )
}

fn network_error(error: reqwest::Error) -> CmdError {
    CmdError::new(
        "network",
        format!("No se pudo conectar con Registro. Revisa tu conexión. ({error})"),
    )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RegistroCookie {
    name: String,
    value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SessionData {
    cookies: Vec<RegistroCookie>,
    account: String,
    campus: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistroStudent {
    pub cuenta: String,
    pub nombre: String,
    pub carrera: Option<String>,
    pub campus: Option<String>,
    pub email: Option<String>,
    pub celular: Option<String>,
    pub modalidad: Option<String>,
    pub periodo_matricula: Option<String>,
    pub periodo_academico: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistroAcademic {
    pub indice_general: f64,
    pub indice_graduacion: f64,
    pub plan_uv: f64,
    pub apb_mat_uv: f64,
    pub plan_clases: f64,
    pub apb_mat_clases: f64,
    pub por_cursar_clases: f64,
    pub por_cursar_uv: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistroMenuItem {
    pub id: u64,
    pub parent_id: u64,
    pub name: String,
    pub route: String,
    pub icon: String,
    pub order: i64,
    pub new_window: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistroPanel {
    pub student: RegistroStudent,
    pub academic: Option<RegistroAcademic>,
    pub menu: Vec<RegistroMenuItem>,
    pub warnings: Vec<String>,
}

struct RegistroClient {
    cookies: Vec<RegistroCookie>,
    token: Option<String>,
}

impl RegistroClient {
    fn new(cookies: Vec<RegistroCookie>) -> Self {
        Self {
            cookies,
            token: None,
        }
    }

    fn cookie_header(&self) -> String {
        self.cookies
            .iter()
            .map(|cookie| format!("{}={}", cookie.name, cookie.value))
            .collect::<Vec<_>>()
            .join("; ")
    }

    fn apply_set_cookies(&mut self, response: &reqwest::Response) {
        for header in response.headers().get_all(SET_COOKIE) {
            let Ok(raw) = header.to_str() else {
                continue;
            };
            let mut parts = raw.split(';');
            let Some(first) = parts.next() else {
                continue;
            };
            let Some((name, value)) = first.trim().split_once('=') else {
                continue;
            };
            let name = name.trim();
            let value = value.trim();
            if name.is_empty() {
                continue;
            }
            let mut remove = value.is_empty();
            for attribute in parts {
                let lower = attribute.trim().to_ascii_lowercase();
                if lower == "max-age=0" || lower.starts_with("max-age=-") {
                    remove = true;
                }
            }
            if remove {
                self.cookies.retain(|cookie| cookie.name != name);
            } else if let Some(existing) = self.cookies.iter_mut().find(|c| c.name == name) {
                existing.value = value.to_string();
            } else {
                self.cookies.push(RegistroCookie {
                    name: name.to_string(),
                    value: value.to_string(),
                });
            }
        }
    }

    async fn refresh_context(&mut self) -> Result<Option<HashMap<String, String>>, CmdError> {
        let mut request = http()
            .get(format!("{BASE_URL}api/autenticacion/usuario"))
            .header(ACCEPT, "application/json");
        if !self.cookies.is_empty() {
            request = request.header(COOKIE, self.cookie_header());
        }
        let response = request.send().await.map_err(network_error)?;
        self.apply_set_cookies(&response);
        if let Some(token) = response
            .headers()
            .get("X-XSRF-TOKEN")
            .and_then(|value| value.to_str().ok())
        {
            self.token = Some(token.to_string());
        }
        let status = response.status();
        if status == StatusCode::UNAUTHORIZED {
            return Ok(None);
        }
        if !status.is_success() {
            return Err(CmdError::new(
                "registro_error",
                format!("Registro respondió con un error ({status})."),
            ));
        }
        let body: Value = response.json().await.map_err(|error| {
            CmdError::new(
                "registro_error",
                format!("Registro devolvió una respuesta inesperada. ({error})"),
            )
        })?;
        let claims = body
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(|claim| {
                        Some((
                            claim.get("type")?.as_str()?.to_string(),
                            claim.get("value")?.as_str()?.to_string(),
                        ))
                    })
                    .collect::<HashMap<_, _>>()
            })
            .unwrap_or_default();
        Ok(Some(claims))
    }

    async fn ensure_authenticated(&mut self) -> Result<HashMap<String, String>, CmdError> {
        self.refresh_context().await?.ok_or_else(unauthorized_error)
    }

    async fn post_json(&mut self, path: &str, payload: Value) -> Result<Value, CmdError> {
        for attempt in 0..2 {
            if self.token.is_none() {
                if self.refresh_context().await?.is_none() {
                    return Err(unauthorized_error());
                }
            }
            let token = self.token.clone().unwrap_or_default();
            let response = http()
                .post(format!("{BASE_URL}{path}"))
                .header(COOKIE, self.cookie_header())
                .header("X-XSRF-TOKEN", token)
                .header(ORIGIN, "https://registro.unitec.edu")
                .header(REFERER, BASE_URL)
                .header(ACCEPT, "application/json")
                .json(&payload)
                .send()
                .await
                .map_err(network_error)?;
            let status = response.status();
            self.apply_set_cookies(&response);
            if let Some(token) = response
                .headers()
                .get("X-XSRF-TOKEN")
                .and_then(|value| value.to_str().ok())
            {
                self.token = Some(token.to_string());
            }
            if status == StatusCode::UNAUTHORIZED {
                return Err(unauthorized_error());
            }
            if status == StatusCode::FORBIDDEN {
                return Err(CmdError::new(
                    "forbidden",
                    "Tu cuenta no tiene acceso a esta opción de Registro en este momento.",
                ));
            }
            if status == StatusCode::BAD_REQUEST && attempt == 0 {
                self.token = None;
                let _ = self.refresh_context().await?;
                continue;
            }
            if !status.is_success() {
                return Err(CmdError::new(
                    "registro_error",
                    format!("Registro respondió con un error ({status})."),
                ));
            }
            let body: Value = response.json().await.map_err(|error| {
                CmdError::new(
                    "registro_error",
                    format!("Registro devolvió una respuesta inesperada. ({error})"),
                )
            })?;
            let exito = body.get("exito").and_then(Value::as_bool).unwrap_or(false);
            if !exito {
                let message = text(&body, "mensaje")
                    .unwrap_or_else(|| "Registro rechazó la solicitud.".to_string());
                return Err(CmdError::new("api_error", message));
            }
            return Ok(body.get("datos").cloned().unwrap_or(Value::Null));
        }
        Err(CmdError::new(
            "registro_error",
            "No se pudo completar la solicitud a Registro.",
        ))
    }
}

fn array(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or(&[])
}

fn text(value: &Value, key: &str) -> Option<String> {
    match value.get(key) {
        Some(Value::String(text)) => {
            let trimmed = text.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        }
        Some(Value::Number(number)) => Some(number.to_string()),
        _ => None,
    }
}

fn number(value: &Value, key: &str) -> Option<f64> {
    value.get(key).and_then(|value| {
        value.as_f64().or_else(|| {
            value
                .as_str()
                .and_then(|text| text.trim().parse::<f64>().ok())
        })
    })
}

fn flag(value: &Value, key: &str) -> bool {
    match value.get(key) {
        Some(Value::Bool(value)) => *value,
        Some(Value::Number(value)) => value.as_i64().unwrap_or(0) != 0,
        Some(Value::String(value)) => matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "true" | "1" | "si" | "sí"
        ),
        _ => false,
    }
}

fn fmt_num(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        format!("{value}")
    }
}

fn validate_account(raw: &str) -> Result<String, CmdError> {
    let value = raw.trim();
    if value.len() < 4
        || value.len() > 20
        || !value.chars().all(|character| character.is_ascii_digit())
    {
        return Err(CmdError::new(
            "bad_request",
            "El número de cuenta debe tener solo dígitos (por ejemplo, 20231234).",
        ));
    }
    Ok(value.to_string())
}

fn validate_campus(raw: &str) -> Result<String, CmdError> {
    let value = raw.trim();
    if CAMPUSES.iter().any(|(id, _)| *id == value) {
        Ok(value.to_string())
    } else {
        Err(CmdError::new(
            "bad_request",
            "Selecciona un campus válido para Registro.",
        ))
    }
}

fn validate_password(password: &str) -> Result<(), CmdError> {
    if password.is_empty() || password.len() > 128 || password.chars().any(|c| c.is_control()) {
        return Err(CmdError::new(
            "bad_request",
            "Escribe tu contraseña de Registro. No se guarda en la app.",
        ));
    }
    Ok(())
}

fn map_student(alumno: &Value, fallback_account: &str) -> RegistroStudent {
    let periodo_matricula = match (
        text(alumno, "anioMatricula"),
        text(alumno, "semestreMatricula"),
    ) {
        (Some(year), Some(semester)) => Some(format!("{year}-{semester}")),
        (Some(year), None) => Some(year),
        _ => None,
    };
    let periodo_academico = match (
        text(alumno, "anioAcademico"),
        text(alumno, "semestreAcademico"),
    ) {
        (Some(year), Some(semester)) => Some(format!("{year}-{semester}")),
        (Some(year), None) => Some(year),
        _ => None,
    };
    RegistroStudent {
        cuenta: text(alumno, "cuenta").unwrap_or_else(|| fallback_account.to_string()),
        nombre: text(alumno, "nombre").unwrap_or_else(|| "Estudiante".to_string()),
        carrera: text(alumno, "nombreCarrera"),
        campus: text(alumno, "nombreCampus"),
        email: text(alumno, "correoInstitucional"),
        celular: text(alumno, "celular").or_else(|| text(alumno, "telefonoActual")),
        modalidad: text(alumno, "nombreModalidad"),
        periodo_matricula,
        periodo_academico,
    }
}

fn map_menu(value: &Value) -> Vec<RegistroMenuItem> {
    let mut items: Vec<RegistroMenuItem> = array(value)
        .iter()
        .filter_map(|item| {
            let id = item.get("idMenu").and_then(Value::as_u64)?;
            Some(RegistroMenuItem {
                id,
                parent_id: item.get("idPadre").and_then(Value::as_u64).unwrap_or(0),
                name: text(item, "nombre").unwrap_or_default(),
                route: text(item, "ruta").unwrap_or_default(),
                icon: text(item, "icono").unwrap_or_default(),
                order: item.get("orden").and_then(Value::as_i64).unwrap_or(0),
                new_window: flag(item, "nuevaVentana"),
            })
        })
        .collect();
    items.sort_by_key(|item| item.order);
    items
}

fn map_academic(value: &Value) -> Option<RegistroAcademic> {
    let row = array(value).first()?;
    Some(RegistroAcademic {
        indice_general: number(row, "indiceGeneral").unwrap_or(0.0),
        indice_graduacion: number(row, "indiceGraduacion").unwrap_or(0.0),
        plan_uv: number(row, "planUV").unwrap_or(0.0),
        apb_mat_uv: number(row, "apbMatUV").unwrap_or(0.0),
        plan_clases: number(row, "planClases").unwrap_or(0.0),
        apb_mat_clases: number(row, "apbMatClases").unwrap_or(0.0),
        por_cursar_clases: number(row, "porCursarClases").unwrap_or(0.0),
        por_cursar_uv: number(row, "porCursarUV").unwrap_or(0.0),
    })
}

async fn perform_login(
    account: &str,
    password: &str,
    campus: &str,
) -> Result<(RegistroClient, HashMap<String, String>), CmdError> {
    let mut client = RegistroClient::new(Vec::new());
    let _ = client.refresh_context().await?;
    let token = client.token.clone().ok_or_else(|| {
        CmdError::new(
            "registro_error",
            "No se pudo obtener el token de seguridad de Registro.",
        )
    })?;
    let payload = json!({
        "cuenta": account,
        "contrasena": password,
        "campus": campus,
    });
    let response = http()
        .post(format!("{BASE_URL}api/autenticacion/login"))
        .header(COOKIE, client.cookie_header())
        .header("X-XSRF-TOKEN", token)
        .header(ORIGIN, "https://registro.unitec.edu")
        .header(REFERER, format!("{BASE_URL}login"))
        .header(ACCEPT, "application/json")
        .json(&payload)
        .send()
        .await
        .map_err(network_error)?;
    let status = response.status();
    client.apply_set_cookies(&response);
    if status == StatusCode::FORBIDDEN {
        return Err(CmdError::new(
            "login_failed",
            "Registro rechazó el intento. Revisa tu cuenta, contraseña y campus.",
        ));
    }
    if status == StatusCode::BAD_REQUEST {
        return Err(CmdError::new(
            "login_failed",
            "Registro rechazó los datos enviados. Revisa tu cuenta, contraseña y campus.",
        ));
    }
    if !status.is_success() {
        return Err(CmdError::new(
            "registro_error",
            format!("Registro respondió con un error ({status})."),
        ));
    }
    let body: Value = response.json().await.map_err(|error| {
        CmdError::new(
            "registro_error",
            format!("Registro devolvió una respuesta inesperada. ({error})"),
        )
    })?;
    let exito = body.get("exito").and_then(Value::as_bool).unwrap_or(false);
    if !exito {
        let message = text(&body, "mensaje")
            .unwrap_or_else(|| "Usuario y/o contraseña incorrecta.".to_string());
        return Err(CmdError::new("login_failed", message));
    }
    if let Some(first) = array(body.get("datos").unwrap_or(&Value::Null)).first() {
        if first.get("autenticado").and_then(Value::as_bool) == Some(false) {
            let message = text(first, "mensaje")
                .or_else(|| text(&body, "mensaje"))
                .unwrap_or_else(|| "No se pudo iniciar sesión en Registro.".to_string());
            return Err(CmdError::new("login_failed", message));
        }
    }
    let claims = client.refresh_context().await?.ok_or_else(|| {
        CmdError::new(
            "login_failed",
            "Registro no aceptó la sesión. Revisa tu cuenta, contraseña y campus.",
        )
    })?;
    Ok((client, claims))
}

async fn build_panel(
    client: &mut RegistroClient,
    account: &str,
    campus: &str,
) -> Result<RegistroPanel, CmdError> {
    let mut warnings = Vec::new();
    let info = client
        .post_json("api/autenticacion/infoAlumno", json!({}))
        .await?;
    let alumno = array(&info).first().cloned().unwrap_or(Value::Null);
    let student = map_student(&alumno, account);
    let _ = campus;

    let menu = match client
        .post_json("api/aplicacion/obtenerMenu", json!({}))
        .await
    {
        Ok(value) => map_menu(&value),
        Err(error) if error.code == "unauthorized" => return Err(error),
        Err(error) => {
            warnings.push(format!(
                "No se pudo cargar el menú de Registro: {}",
                error.message
            ));
            Vec::new()
        }
    };
    let academic = match client
        .post_json(
            "api/informacionAcademica/listarInformacionAcademica",
            json!({}),
        )
        .await
    {
        Ok(value) => map_academic(&value),
        Err(error) if error.code == "unauthorized" => return Err(error),
        Err(error) => {
            warnings.push(format!(
                "No se pudo cargar tu resumen académico: {}",
                error.message
            ));
            None
        }
    };

    Ok(RegistroPanel {
        student,
        academic,
        menu,
        warnings,
    })
}

fn load_session_client(app: &AppHandle) -> Result<(SessionData, RegistroClient), CmdError> {
    let (raw, _) = secrets::load_secret(app, secrets::REGISTRO_SESSION).ok_or_else(|| {
        CmdError::new(
            "no_session",
            "Conecta tu cuenta de Registro para ver esta sección.",
        )
    })?;
    let data: SessionData = serde_json::from_str(&raw).map_err(|_| {
        CmdError::new(
            "no_session",
            "La sesión guardada de Registro no es válida. Vuelve a conectar tu cuenta.",
        )
    })?;
    let client = RegistroClient::new(data.cookies.clone());
    Ok((data, client))
}

fn save_session(app: &AppHandle, data: &SessionData) -> Result<(), CmdError> {
    let raw = serde_json::to_string(data)
        .map_err(|error| CmdError::internal(format!("No se pudo guardar la sesión: {error}")))?;
    secrets::save_secret(app, secrets::REGISTRO_SESSION, &raw)
}

fn valid_cookie_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '_' | '-'))
}

fn webview_cookies(cookies: &[RegistroCookie]) -> Vec<Cookie<'static>> {
    cookies
        .iter()
        .filter(|cookie| valid_cookie_name(&cookie.name) && !cookie.value.is_empty())
        .map(|cookie| {
            Cookie::build((cookie.name.clone(), cookie.value.clone()))
                .domain(BASE_DOMAIN)
                .path("/")
                .secure(true)
                .http_only(true)
                .build()
        })
        .collect()
}

fn sanitize_title(title: &str) -> String {
    let clean: String = title.chars().filter(|c| !c.is_control()).collect();
    let clean = clean.trim();
    if clean.is_empty() {
        "Registro".to_string()
    } else {
        clean.chars().take(60).collect()
    }
}

fn create_or_update_window(
    app: &AppHandle,
    target: tauri::Url,
    title: &str,
    cookies: Vec<Cookie<'static>>,
) -> Result<bool, CmdError> {
    let apply_cookies = !cookies.is_empty();
    let title = sanitize_title(title);
    if let Some(window) = app.get_webview_window(WEBVIEW_LABEL) {
        for cookie in &cookies {
            let _ = window.set_cookie(cookie.clone());
        }
        window.navigate(target).map_err(|error| {
            CmdError::new("window_error", format!("No se pudo navegar: {error}"))
        })?;
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return Ok(true);
    }
    #[allow(unused_mut)]
    let mut builder =
        WebviewWindowBuilder::new(app, WEBVIEW_LABEL, WebviewUrl::External(target.clone()))
            .title(title);
    #[cfg(desktop)]
    {
        builder = builder
            .inner_size(1180.0, 820.0)
            .min_inner_size(380.0, 520.0)
            .center();
    }
    let window = builder.build().map_err(|error| {
        CmdError::new(
            "window_error",
            format!("No se pudo abrir la ventana de Registro: {error}"),
        )
    })?;
    if apply_cookies {
        for cookie in &cookies {
            let _ = window.set_cookie(cookie.clone());
        }
        window.navigate(target).map_err(|error| {
            CmdError::new("window_error", format!("No se pudo navegar: {error}"))
        })?;
    }
    Ok(false)
}

fn clear_webview_cookies(app: &AppHandle) {
    let Ok(url) = "https://registro.unitec.edu/".parse::<tauri::Url>() else {
        return;
    };
    if let Some(window) = app.get_webview_window(WEBVIEW_LABEL) {
        if let Ok(cookies) = window.cookies_for_url(url) {
            for cookie in cookies {
                let _ = window.delete_cookie(cookie);
            }
        }
    }
}

fn valid_internal_route(raw: &str) -> Option<String> {
    let route = raw.trim().trim_start_matches('/');
    if route.is_empty()
        || route.len() > 100
        || route.contains("..")
        || route.contains("//")
        || !route.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '/' | '-' | '_')
        })
    {
        return None;
    }
    Some(route.to_string())
}

#[tauri::command]
pub async fn registro_login_with_credentials(
    app: AppHandle,
    cuenta: String,
    contrasena: String,
    campus: String,
) -> Result<RegistroPanel, CmdError> {
    let account = validate_account(&cuenta)?;
    let campus = validate_campus(&campus)?;
    validate_password(&contrasena)?;
    let mut password = contrasena;
    let login_result = perform_login(&account, &password, &campus).await;
    password.zeroize();
    let (mut client, claims) = login_result?;
    let data = SessionData {
        cookies: client.cookies.clone(),
        account: claims
            .get("Cuenta")
            .cloned()
            .unwrap_or_else(|| account.clone()),
        campus: claims
            .get("Campus")
            .cloned()
            .unwrap_or_else(|| campus.clone()),
    };
    save_session(&app, &data)?;
    build_panel(&mut client, &data.account, &data.campus).await
}

#[tauri::command]
pub async fn registro_panel(app: AppHandle) -> Result<RegistroPanel, CmdError> {
    let (data, mut client) = load_session_client(&app)?;
    let _ = client.ensure_authenticated().await?;
    build_panel(&mut client, &data.account, &data.campus).await
}

#[tauri::command]
pub async fn registro_import_session(app: AppHandle) -> Result<RegistroPanel, CmdError> {
    let window = app.get_webview_window(WEBVIEW_LABEL).ok_or_else(|| {
        CmdError::new(
            "no_window",
            "Abre Registro e inicia sesión en esa ventana; después vuelve aquí para conectar la sesión.",
        )
    })?;
    let url = "https://registro.unitec.edu/"
        .parse::<tauri::Url>()
        .map_err(|_| CmdError::internal("URL de Registro inválida."))?;
    let cookies = window.cookies_for_url(url).map_err(|error| {
        CmdError::new(
            "cookie_error",
            format!("No se pudo leer la sesión de la ventana de Registro: {error}"),
        )
    })?;
    let stored: Vec<RegistroCookie> = cookies
        .iter()
        .map(|cookie| RegistroCookie {
            name: cookie.name().to_string(),
            value: cookie.value().to_string(),
        })
        .collect();
    if stored.is_empty() {
        return Err(CmdError::new(
            "no_session",
            "No encontramos una sesión iniciada en la ventana de Registro. Inicia sesión allí y vuelve a intentar.",
        ));
    }
    let mut client = RegistroClient::new(stored);
    let claims = client.ensure_authenticated().await?;
    let data = SessionData {
        cookies: client.cookies.clone(),
        account: claims.get("Cuenta").cloned().unwrap_or_default(),
        campus: claims.get("Campus").cloned().unwrap_or_default(),
    };
    save_session(&app, &data)?;
    build_panel(&mut client, &data.account, &data.campus).await
}

#[tauri::command]
pub async fn registro_forget(app: AppHandle) -> Result<(), CmdError> {
    secrets::delete_secret(&app, secrets::REGISTRO_SESSION);
    clear_webview_cookies(&app);
    Ok(())
}

#[tauri::command]
pub async fn registro_logout(app: AppHandle) -> Result<(), CmdError> {
    if let Ok((_data, mut client)) = load_session_client(&app) {
        let _ = client.ensure_authenticated().await;
        if client.token.is_some() {
            let _ = client
                .post_json("api/autenticacion/logout", json!({}))
                .await;
        }
    }
    secrets::delete_secret(&app, secrets::REGISTRO_SESSION);
    clear_webview_cookies(&app);
    Ok(())
}

#[tauri::command]
pub async fn registro_open_route(
    app: AppHandle,
    route: String,
    title: String,
) -> Result<OpenedWindow, CmdError> {
    let route = route.trim().to_string();
    let window_title = sanitize_title(&title);
    if route.starts_with("http://") || route.starts_with("https://") {
        let parsed = validate_external_url(&route)?;
        app.opener()
            .open_url(parsed.to_string(), None::<&str>)
            .map_err(|error| {
                CmdError::new(
                    "open_error",
                    format!("No se pudo abrir el navegador predeterminado: {error}"),
                )
            })?;
        return Ok(OpenedWindow {
            label: "externo".into(),
            url: route,
            reused: false,
            title: window_title,
        });
    }
    let path = valid_internal_route(&route)
        .ok_or_else(|| CmdError::new("bad_request", "Ruta de Registro inválida."))?;
    let target = format!("{BASE_URL}{path}")
        .parse::<tauri::Url>()
        .map_err(|_| CmdError::internal("URL de Registro inválida."))?;
    let cookies = secrets::load_secret(&app, secrets::REGISTRO_SESSION)
        .and_then(|(raw, _)| serde_json::from_str::<SessionData>(&raw).ok())
        .map(|data| webview_cookies(&data.cookies))
        .unwrap_or_default();
    let reused = create_or_update_window(&app, target.clone(), &window_title, cookies)?;
    Ok(OpenedWindow {
        label: WEBVIEW_LABEL.into(),
        url: target.to_string(),
        reused,
        title: window_title,
    })
}

async fn page_estado_cuenta(client: &mut RegistroClient) -> Result<Value, CmdError> {
    let transacciones_val = client
        .post_json("api/estadoCuenta/ObtenerEstadoCuenta", json!({}))
        .await?;
    let servicios_val = client
        .post_json("api/estadoCuenta/ObtenerEstadoCuentaServicios", json!({}))
        .await?;
    let saldo_val = client
        .post_json("api/estadoCuenta/ObtenerSaldoFavorDisponible", json!({}))
        .await?;
    let proforma_val = client
        .post_json("api/estadoCuenta/VerificarProformaActiva", json!({}))
        .await?;

    let transacciones: Vec<Value> = array(&transacciones_val)
        .iter()
        .map(|row| {
            json!({
                "fecha": text(row, "fechaFormateada").or_else(|| text(row, "fecha")).unwrap_or_default(),
                "tipo": text(row, "tipoTransaccion").unwrap_or_default(),
                "documento": text(row, "documento").unwrap_or_default(),
                "descripcion": text(row, "descripcionTransaccion").unwrap_or_default(),
                "debito": number(row, "debito").unwrap_or(0.0),
                "credito": number(row, "credito").unwrap_or(0.0),
                "caja": text(row, "caja").unwrap_or_default(),
            })
        })
        .collect();
    let servicios: Vec<Value> = array(&servicios_val)
        .iter()
        .map(|row| {
            json!({
                "fecha": text(row, "fecha").unwrap_or_default(),
                "tipoDocumento": text(row, "tipo_Documento").unwrap_or_default(),
                "documento": text(row, "documento").unwrap_or_default(),
                "caja": text(row, "descripcion_Caja").unwrap_or_default(),
                "transaccion": text(row, "no_Transaccion").unwrap_or_default(),
                "tipoServicio": text(row, "descripcion_Tipo_Servicio").unwrap_or_default(),
                "descripcion": text(row, "descripcion_Servicio").unwrap_or_default(),
                "monto": number(row, "monto").unwrap_or(0.0),
            })
        })
        .collect();

    Ok(json!({
        "saldoFavor": array(&saldo_val).first().and_then(|row| number(row, "saldoFavorDisponible")).unwrap_or(0.0),
        "proformaActiva": array(&proforma_val).first().map(|row| flag(row, "resultado")).unwrap_or(false),
        "transacciones": transacciones,
        "servicios": servicios,
    }))
}

async fn page_detalle_costos(client: &mut RegistroClient) -> Result<Value, CmdError> {
    let acciones_val = client
        .post_json("api/detalleCostos/ObtenerCostoAccionesMatricula", json!({}))
        .await?;
    let cuotas_val = client
        .post_json("api/detalleCostos/ObtenerCuotasGeneradas", json!({}))
        .await?;
    let movimientos_val = client
        .post_json(
            "api/detalleCostos/ObtenerAccionesProformaAlumnoPeriodo",
            json!({}),
        )
        .await?;
    let last_val = client
        .post_json(
            "api/detalleCostos/ObtenerAnioSemestreModuloLastMatricula",
            json!({}),
        )
        .await?;

    let acciones: Vec<Value> = array(&acciones_val)
        .iter()
        .map(|row| {
            json!({
                "documento": text(row, "nroDocumento").unwrap_or_default(),
                "tipoDocumento": text(row, "descTipoDocumento").unwrap_or_default(),
                "nroAccion": text(row, "nroAccion").unwrap_or_default(),
                "codigo": text(row, "codigo").unwrap_or_default(),
                "descripcion": text(row, "descripcion").unwrap_or_default(),
                "valor": number(row, "valor").unwrap_or(0.0),
                "porcentajeDescuento": number(row, "porcentajeDescuento"),
                "valorDescuento": number(row, "valorDescuento"),
                "valorPagar": number(row, "valorPagar").unwrap_or(0.0),
                "estado": text(row, "estado").unwrap_or_default(),
            })
        })
        .collect();
    let cuotas: Vec<Value> = array(&cuotas_val)
        .iter()
        .map(|row| {
            json!({
                "documento": text(row, "nroDocumento").unwrap_or_default(),
                "tipoDocumento": text(row, "descTipoDocumento").unwrap_or_default(),
                "cuota": text(row, "cuota").unwrap_or_default(),
                "montoCuota": number(row, "montoCuota").unwrap_or(0.0),
                "fechaMaximaPago": text(row, "fechaMaximaPago"),
                "esSubtotal": flag(row, "esSubtotal"),
            })
        })
        .collect();
    let movimientos: Vec<Value> = array(&movimientos_val)
        .iter()
        .map(|row| {
            json!({
                "fecha": text(row, "fecha").unwrap_or_default(),
                "campus": text(row, "campus").unwrap_or_default(),
                "codigo": text(row, "codigo").unwrap_or_default(),
                "descripcion": text(row, "descripcion").unwrap_or_default(),
                "accion": text(row, "accion").unwrap_or_default(),
                "debito": number(row, "debito").unwrap_or(0.0),
                "credito": number(row, "credito").unwrap_or(0.0),
            })
        })
        .collect();
    let periodo = array(&last_val)
        .first()
        .map(|row| {
            let year = text(row, "anio").unwrap_or_default();
            let semester = text(row, "semestre").unwrap_or_default();
            let module = text(row, "modulo").unwrap_or_default();
            let base = if !year.is_empty() && !semester.is_empty() {
                format!("{year}-{semester}")
            } else {
                year
            };
            if module.is_empty() {
                base
            } else {
                format!("{base} · Módulo {module}")
            }
        })
        .unwrap_or_default();

    Ok(json!({
        "periodo": periodo,
        "acciones": acciones,
        "cuotas": cuotas,
        "movimientos": movimientos,
    }))
}

async fn page_historial(client: &mut RegistroClient) -> Result<Value, CmdError> {
    let data = client
        .post_json("api/historialAcademico/listarHistorialAcademico", json!({}))
        .await?;
    let registros: Vec<Value> = array(&data)
        .iter()
        .map(|row| {
            json!({
                "anio": text(row, "anio").unwrap_or_default(),
                "semestre": text(row, "semestre").unwrap_or_default(),
                "modulo": text(row, "modulo").unwrap_or_default(),
                "codigo": text(row, "codigoMateria").unwrap_or_default(),
                "materia": text(row, "nombreMateria").unwrap_or_default(),
                "nota": text(row, "notaFinal").unwrap_or_default(),
                "uv": number(row, "uv").unwrap_or(0.0),
                "estado": text(row, "estado").unwrap_or_default(),
                "tipo": text(row, "descripcionTipo").unwrap_or_default(),
            })
        })
        .collect();
    Ok(json!({ "registros": registros }))
}

async fn page_info_academica(client: &mut RegistroClient) -> Result<Value, CmdError> {
    let resumen_val = client
        .post_json(
            "api/informacionAcademica/listarInformacionAcademica",
            json!({}),
        )
        .await?;
    let materias_val = client
        .post_json(
            "api/informacionAcademica/listarInformacionAcademicaMaterias",
            json!({}),
        )
        .await?;
    let resumen_row = array(&resumen_val).first().cloned().unwrap_or(Value::Null);
    let resumen = json!({
        "indiceGeneral": number(&resumen_row, "indiceGeneral").unwrap_or(0.0),
        "indiceGraduacion": number(&resumen_row, "indiceGraduacion").unwrap_or(0.0),
        "planClases": number(&resumen_row, "planClases").unwrap_or(0.0),
        "apbMatClases": number(&resumen_row, "apbMatClases").unwrap_or(0.0),
        "planUV": number(&resumen_row, "planUV").unwrap_or(0.0),
        "apbMatUV": number(&resumen_row, "apbMatUV").unwrap_or(0.0),
        "porCursarClases": number(&resumen_row, "porCursarClases").unwrap_or(0.0),
        "porCursarUV": number(&resumen_row, "porCursarUV").unwrap_or(0.0),
    });
    let materias: Vec<Value> = array(&materias_val)
        .iter()
        .map(|row| {
            json!({
                "anio": text(row, "anio").unwrap_or_default(),
                "semestre": text(row, "semestre").unwrap_or_default(),
                "modulo": text(row, "modulo").unwrap_or_default(),
                "codigo": text(row, "codigoMateria").unwrap_or_default(),
                "nombre": text(row, "nombreMateria").unwrap_or_default(),
                "uv": number(row, "uv").unwrap_or(0.0),
                "nota": text(row, "nota").unwrap_or_default(),
                "estado": text(row, "estado").unwrap_or_default(),
                "seccion": text(row, "seccion").unwrap_or_default(),
            })
        })
        .collect();
    Ok(json!({ "resumen": resumen, "materias": materias }))
}

async fn page_clases_por_cursar(client: &mut RegistroClient) -> Result<Value, CmdError> {
    let clases_val = client
        .post_json("api/ClasesPorCursar/listarClasesCursar", json!({}))
        .await?;
    let alerta = match client
        .post_json("api/ClasesPorCursar/mostrarMensajeAlert", json!({}))
        .await
    {
        Ok(value) => array(&value)
            .first()
            .map(|row| flag(row, "mostrarMensajeAlerta"))
            .unwrap_or(false),
        Err(_) => false,
    };
    let clases: Vec<Value> = array(&clases_val)
        .iter()
        .map(|row| {
            let mut requisitos = Vec::new();
            for index in 1..=4 {
                if let Some(requirement) = text(row, &format!("requisito{index}")) {
                    requisitos.push(json!({
                        "nombre": requirement,
                        "cumple": flag(row, &format!("cumpleReq{index}")),
                    }));
                }
            }
            if let Some(uv) = number(row, "requisitoUV") {
                if uv > 0.0 {
                    requisitos.push(json!({
                        "nombre": format!("UV requeridas: {}", fmt_num(uv)),
                        "cumple": flag(row, "cumpleReqUV"),
                    }));
                }
            }
            if let Some(index) = number(row, "indiceMinimo") {
                if index > 0.0 {
                    requisitos.push(json!({
                        "nombre": format!("Índice mínimo: {}", fmt_num(index)),
                        "cumple": flag(row, "cumpleReqIndc"),
                    }));
                }
            }
            json!({
                "codigo": text(row, "codigoMateria").unwrap_or_default(),
                "nombre": text(row, "nombreMateria").unwrap_or_default(),
                "estado": flag(row, "estado"),
                "estadoTexto": text(row, "estadoTexto").unwrap_or_default(),
                "requisitos": requisitos,
            })
        })
        .collect();
    Ok(json!({ "alerta": alerta, "clases": clases }))
}

async fn page_vinculacion(client: &mut RegistroClient) -> Result<Value, CmdError> {
    let requisito_val = client
        .post_json("api/requisitosVinculacion/requisitosVinculacion", json!({}))
        .await?;
    let horas_val = client
        .post_json(
            "api/requisitosVinculacion/horasVinculacionAcreditadas",
            json!({}),
        )
        .await?;
    let req = array(&requisito_val)
        .first()
        .cloned()
        .unwrap_or(Value::Null);
    let requisito = json!({
        "nombre": text(&req, "nombre").unwrap_or_default(),
        "carrera": text(&req, "carrera").unwrap_or_default(),
        "centro": text(&req, "centroDeEstudio").unwrap_or_default(),
        "anioIngreso": text(&req, "anioIngreso").unwrap_or_default(),
        "requisitoHoras": number(&req, "requisitoHoras").unwrap_or(0.0),
        "maximoVoluntariado": number(&req, "maximoVoluntariado").unwrap_or(0.0),
    });
    let horas: Vec<Value> = array(&horas_val)
        .iter()
        .map(|row| {
            json!({
                "campus": text(row, "campus").unwrap_or_default(),
                "periodo": text(row, "periodoEntrega").unwrap_or_default(),
                "tipo": text(row, "tipo").unwrap_or_default(),
                "clase": text(row, "clase").unwrap_or_default(),
                "seccion": text(row, "seccion").unwrap_or_default(),
                "modalidad": text(row, "modalidad").unwrap_or_default(),
                "horas": number(row, "horas").unwrap_or(0.0),
                "proyecto": text(row, "proyecto").unwrap_or_default(),
            })
        })
        .collect();
    let total_horas: f64 = array(&horas_val)
        .iter()
        .filter_map(|row| number(row, "horas"))
        .sum();
    Ok(json!({
        "requisito": requisito,
        "horas": horas,
        "totalHoras": total_horas,
    }))
}

async fn page_distinciones(client: &mut RegistroClient) -> Result<Value, CmdError> {
    let data = client
        .post_json(
            "api/DistincionesAcademicas/listarDistincionAcademica",
            json!({}),
        )
        .await?;
    let distinciones: Vec<Value> = array(&data)
        .iter()
        .map(|row| {
            json!({
                "indiceRequerido": text(row, "indiceRequerido").unwrap_or_default(),
                "indiceMaximo": text(row, "indiceMaximo").unwrap_or_default(),
                "codigoCarrera": text(row, "codigoCarrera").unwrap_or_default(),
                "nombreCarrera": text(row, "nombreCarrera").unwrap_or_default(),
            })
        })
        .collect();
    Ok(json!({ "distinciones": distinciones }))
}

async fn page_requisitos_graduacion(client: &mut RegistroClient) -> Result<Value, CmdError> {
    let data = client
        .post_json(
            "api/inscripcionGraduacion/ConsulutaExpedienteRequisitoGraduacion",
            json!({}),
        )
        .await?;
    let row = array(&data).first().cloned().unwrap_or(Value::Null);
    Ok(json!({
        "expediente": {
            "existe": flag(&row, "existe"),
            "completo": flag(&row, "completo"),
            "mensaje": text(&row, "mensaje").unwrap_or_default(),
            "motivo": text(&row, "motivo").unwrap_or_default(),
            "nombre": text(&row, "nombre").unwrap_or_default(),
            "codigoCarrera": text(&row, "codigoCarrera").unwrap_or_default(),
            "nombreCarrera": text(&row, "nombreCarrera").unwrap_or_default(),
        }
    }))
}

#[tauri::command]
pub async fn registro_page(app: AppHandle, page: String) -> Result<Value, CmdError> {
    let (_data, mut client) = load_session_client(&app)?;
    let _ = client.ensure_authenticated().await?;
    match page.as_str() {
        "estado_cuenta" => page_estado_cuenta(&mut client).await,
        "detalle_costos" => page_detalle_costos(&mut client).await,
        "historial" => page_historial(&mut client).await,
        "info_academica" => page_info_academica(&mut client).await,
        "clases_por_cursar" => page_clases_por_cursar(&mut client).await,
        "vinculacion" => page_vinculacion(&mut client).await,
        "distinciones" => page_distinciones(&mut client).await,
        "requisitos_graduacion" => page_requisitos_graduacion(&mut client).await,
        _ => Err(CmdError::new(
            "bad_request",
            "Página de Registro desconocida.",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_registro_inputs() {
        assert_eq!(validate_account(" 20231234 ").unwrap(), "20231234");
        assert!(validate_account("abc").is_err());
        assert_eq!(validate_campus("2").unwrap(), "2");
        assert!(validate_campus("9").is_err());
        assert!(validate_password("").is_err());
        assert!(validate_password("clave segura").is_ok());
    }

    #[test]
    fn maps_menu_sorted_by_order() {
        let value = json!([
            {"idMenu": 2, "idPadre": 0, "nombre": "B", "ruta": "", "icono": "x", "orden": 20, "nuevaVentana": 0},
            {"idMenu": 1, "idPadre": 0, "nombre": "A", "ruta": "Ruta", "icono": "y", "orden": 10, "nuevaVentana": 1}
        ]);
        let items = map_menu(&value);
        assert_eq!(items[0].name, "A");
        assert!(items[0].new_window);
        assert_eq!(items[1].name, "B");
    }

    #[test]
    fn maps_student_and_academic_summary() {
        let alumno = json!({
            "cuenta": "20231234",
            "nombre": "Alumno Prueba",
            "nombreCarrera": "Ingeniería",
            "nombreCampus": "Unitec Sap",
            "correoInstitucional": "alumno@unitec.edu",
            "anioMatricula": "2027",
            "semestreMatricula": "1"
        });
        let student = map_student(&alumno, "0");
        assert_eq!(student.cuenta, "20231234");
        assert_eq!(student.periodo_matricula.as_deref(), Some("2027-1"));
        let academic =
            map_academic(&json!([{"indiceGeneral": 89.57, "planUV": "228", "apbMatUV": 212}]))
                .unwrap();
        assert_eq!(academic.indice_general, 89.57);
        assert_eq!(academic.plan_uv, 228.0);
    }

    #[test]
    fn validates_routes_and_cookie_names() {
        assert_eq!(
            valid_internal_route("/EstadoCuenta").as_deref(),
            Some("EstadoCuenta")
        );
        assert!(valid_internal_route("../admin").is_none());
        assert!(valid_internal_route("http://evil").is_none());
        assert!(valid_cookie_name("auth_token_rw"));
        assert!(!valid_cookie_name(".AspNetCore.Antiforgery.x"));
    }

    #[test]
    fn applies_set_cookie_updates() {
        let mut client = RegistroClient::new(Vec::new());
        client.cookies.push(RegistroCookie {
            name: "auth_token_rw".into(),
            value: "old".into(),
        });
        client.cookies.retain(|c| c.name != "auth_token_rw");
        client.cookies.push(RegistroCookie {
            name: "auth_token_rw".into(),
            value: "new".into(),
        });
        assert_eq!(client.cookie_header(), "auth_token_rw=new");
    }

    #[test]
    #[ignore = "requiere REGISTRO_ACCOUNT, REGISTRO_PASSWORD y REGISTRO_CAMPUS"]
    fn live_registro_flow() {
        let account = std::env::var("REGISTRO_ACCOUNT").expect("REGISTRO_ACCOUNT no definido");
        let mut password =
            std::env::var("REGISTRO_PASSWORD").expect("REGISTRO_PASSWORD no definido");
        let campus = std::env::var("REGISTRO_CAMPUS").unwrap_or_else(|_| "2".to_string());
        let (mut client, claims) =
            tauri::async_runtime::block_on(perform_login(&account, &password, &campus))
                .expect("login de Registro");
        password.zeroize();
        let panel = tauri::async_runtime::block_on(build_panel(&mut client, &account, &campus))
            .expect("panel de Registro");
        assert!(!panel.menu.is_empty());
        let estado = tauri::async_runtime::block_on(page_estado_cuenta(&mut client))
            .expect("estado de cuenta");
        let historial =
            tauri::async_runtime::block_on(page_historial(&mut client)).expect("historial");
        let info = tauri::async_runtime::block_on(page_info_academica(&mut client))
            .expect("información académica");
        println!(
            "registro live ok: menu={} transacciones={} historial={} materias={} campus={}",
            panel.menu.len(),
            estado["transacciones"]
                .as_array()
                .map(Vec::len)
                .unwrap_or(0),
            historial["registros"].as_array().map(Vec::len).unwrap_or(0),
            info["materias"].as_array().map(Vec::len).unwrap_or(0),
            claims.get("Campus").cloned().unwrap_or_default()
        );
    }
}
