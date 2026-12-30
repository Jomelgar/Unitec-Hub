use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use regex::Regex;
use reqwest::header::{ACCEPT, COOKIE};
use scraper::{ElementRef, Html, Selector};
use serde::Serialize;
use tauri::webview::cookie::Cookie;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_opener::OpenerExt;
use zeroize::Zeroize;

use crate::error::CmdError;
use crate::secrets;
use crate::services::OpenedWindow;

pub const PORTAL_BASE: &str = "https://portal.unitec.edu";
pub const PANEL_URL: &str = "https://portal.unitec.edu/panelPrincipal.aspx?accion=validarLocal";
const PORTAL_HOST: &str = "portal.unitec.edu";
const PORTAL_COOKIE: &str = "ASP.NET_SessionId";
const COMMUNITY_COOKIE: &str = "accesoComunidadUTC";
const WEBVIEW_LABEL: &str = "svc-portal";
const PROFILE_LABEL: &str = "svc-portal-perfil";
const MAX_DOWNLOAD_BYTES: usize = 60 * 1024 * 1024;

const PROFILE_SCRIPT: &str = r#"(function () {
  function go() {
    try {
      if (location.hostname !== 'portal.unitec.edu') return;
      var marker = document.getElementById('ctl10_lbActualizacionUsuario') || document.getElementById('ctl10_lblNombreSaludo');
      if (!marker) return;
      if (sessionStorage.getItem('unitec_hub_profile_sent') === '1') return;
      if (typeof __doPostBack !== 'function') return;
      sessionStorage.setItem('unitec_hub_profile_sent', '1');
      __doPostBack('ctl10$lbActualizacionUsuario', '');
    } catch (e) {}
  }
  if (document.readyState === 'complete') go();
  else window.addEventListener('load', go);
})();"#;

fn http() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::limited(10))
            .user_agent(
                "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36 UNITEC-Hub/0.1",
            )
            .build()
            .expect("cliente HTTP válido")
    })
}

fn cookie_header(session: &str) -> String {
    format!("{PORTAL_COOKIE}={session}")
}

fn unauthorized_error() -> CmdError {
    CmdError::new(
        "unauthorized",
        "Tu sesión del Portal expiró o no es válida. Inicia sesión de nuevo para continuar.",
    )
}

fn is_login_html(html: &str) -> bool {
    html.contains("ctl10_tbUsuario") || html.contains("ctl10_bIngresar")
}

pub fn clean_session_id(raw: &str) -> Result<String, CmdError> {
    let mut value = raw.trim().trim_matches('"').trim_matches('\'').to_string();
    let lower = value.to_ascii_lowercase();
    if let Some(pos) = lower.find("asp.net_sessionid=") {
        value = value[pos + "asp.net_sessionid=".len()..].to_string();
        if let Some(end) = value.find(';') {
            value.truncate(end);
        }
    } else if let Some(pos) = lower.find("sessionid=") {
        value = value[pos + "sessionid=".len()..].to_string();
        if let Some(end) = value.find('&') {
            value.truncate(end);
        }
    }
    let value = value.trim().to_string();
    if value.len() < 16
        || value.len() > 128
        || !value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(CmdError::new(
            "bad_request",
            "El sessionID no tiene el formato esperado. Debe ser el valor de la cookie ASP.NET_SessionId.",
        ));
    }
    Ok(value)
}

#[derive(Debug, Clone, Serialize)]
pub struct PortalApp {
    pub title: String,
    pub subtitle: String,
    pub url: String,
    pub account: String,
    pub reference: String,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PortalLink {
    pub label: String,
    pub url: String,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PortalResource {
    pub label: String,
    pub file_name: String,
    pub url: String,
    pub category: String,
    pub extension: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PortalResourcePage {
    pub key: String,
    pub title: String,
    pub resources: Vec<PortalResource>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PortalPanel {
    pub greeting_name: String,
    pub display_name: String,
    pub email: Option<String>,
    pub campus: Option<String>,
    pub account: Option<String>,
    pub apps: Vec<PortalApp>,
    pub regulations: Vec<PortalLink>,
    pub resource_pages: Vec<PortalResourcePage>,
    pub website_url: Option<String>,
    pub warnings: Vec<String>,
}

struct ParsedPanel {
    panel: PortalPanel,
    hidden: HashMap<String, String>,
    resource_postbacks: Vec<(String, String, String)>,
}

#[derive(Debug, Serialize)]
pub struct DownloadedFile {
    pub file_name: String,
    pub path: String,
}

fn normalize_space(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn select_text(doc: &Html, css: &str) -> Option<String> {
    let selector = Selector::parse(css).ok()?;
    let element = doc.select(&selector).next()?;
    let text = normalize_space(&element.text().collect::<Vec<_>>().join(" "));
    (!text.is_empty()).then_some(text)
}

fn select_text_within(element: &ElementRef<'_>, css: &str) -> Option<String> {
    let selector = Selector::parse(css).ok()?;
    let child = element.select(&selector).next()?;
    let text = normalize_space(&child.text().collect::<Vec<_>>().join(" "));
    (!text.is_empty()).then_some(text)
}

fn decode_cf_email(hex: &str) -> Option<String> {
    let bytes: Vec<u8> = (0..hex.len())
        .step_by(2)
        .filter_map(|i| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok())
        .collect();
    if bytes.len() < 2 {
        return None;
    }
    let key = bytes[0];
    String::from_utf8(bytes[1..].iter().map(|byte| byte ^ key).collect()).ok()
}

fn select_email(doc: &Html) -> Option<String> {
    if let Ok(selector) = Selector::parse("#ctl10_lblCorreo .__cf_email__") {
        if let Some(element) = doc.select(&selector).next() {
            if let Some(email) = element.attr("data-cfemail").and_then(decode_cf_email) {
                return Some(email);
            }
        }
    }
    select_text(doc, "#ctl10_lblCorreo").filter(|text| text.contains('@'))
}

fn infer_app_kind(title: &str, url: &str) -> String {
    let title_lower = title.to_ascii_lowercase();
    let host = url
        .parse::<tauri::Url>()
        .ok()
        .and_then(|parsed| parsed.host_str().map(str::to_owned))
        .unwrap_or_default()
        .to_ascii_lowercase();
    if host.contains("asistencia") || title_lower.contains("asistencia") {
        "asistencia".into()
    } else if host.contains("office")
        || host.contains("microsoft")
        || title_lower.contains("o365")
        || title_lower.contains("correo")
    {
        "correo".into()
    } else if host.contains("registro") || title_lower.contains("registro") {
        "registro".into()
    } else {
        "app".into()
    }
}

fn normalize_app_url(raw: &str) -> String {
    if raw.starts_with("http://") {
        format!("https://{}", &raw["http://".len()..])
    } else {
        raw.to_string()
    }
}

fn extract_hidden_fields(doc: &Html) -> HashMap<String, String> {
    let mut hidden = HashMap::new();
    if let Ok(selector) = Selector::parse("input[type=\"hidden\"]") {
        for element in doc.select(&selector) {
            if let Some(name) = element.attr("name") {
                if !name.is_empty() && name != "__EVENTTARGET" && name != "__EVENTARGUMENT" {
                    hidden.insert(
                        name.to_string(),
                        element.attr("value").unwrap_or("").to_string(),
                    );
                }
            }
        }
    }
    hidden
}

fn parse_panel(html: &str) -> ParsedPanel {
    let doc = Html::parse_document(html);

    let greeting_name =
        select_text(&doc, "#ctl10_lblNombreSaludo").unwrap_or_else(|| "estudiante".into());
    let display_name =
        select_text(&doc, "#ctl10_lblNombreUsuario").unwrap_or_else(|| greeting_name.clone());
    let email = select_email(&doc);
    let campus = select_text(&doc, "#ctl10_lblTipoCampus");
    let website_url = doc
        .select(&Selector::parse("footer a[href^=\"http\"]").expect("selector"))
        .next()
        .and_then(|element| element.attr("href"))
        .map(str::to_owned);

    let hidden = extract_hidden_fields(&doc);

    let call_re =
        Regex::new(r"cambiarValorCampoGalleta\('([^']+)','([^']+)','([^']*)'").expect("regex");
    let open_re = Regex::new(r"abrirPagina\('([^']+)'").expect("regex");
    let mut apps = Vec::new();
    if let Ok(selector) = Selector::parse("a[onclick*=\"cambiarValorCampoGalleta\"]") {
        for card in doc.select(&selector) {
            let Some(onclick) = card.attr("onclick") else {
                continue;
            };
            let mut fields = HashMap::new();
            for captures in call_re.captures_iter(onclick) {
                if &captures[1] == COMMUNITY_COOKIE {
                    fields.insert(captures[2].to_string(), captures[3].to_string());
                }
            }
            let Some(raw_url) = open_re
                .captures(onclick)
                .and_then(|captures| captures.get(1))
                .map(|m| m.as_str())
            else {
                continue;
            };
            let url = normalize_app_url(raw_url);
            let title = select_text_within(&card, "h5").unwrap_or_else(|| "Aplicación".into());
            let subtitle = select_text_within(&card, "p").unwrap_or_default();
            let account = fields.get("cuenta").cloned().unwrap_or_default();
            let reference = fields.get("referencia").cloned().unwrap_or_default();
            let kind = infer_app_kind(&title, &url);
            apps.push(PortalApp {
                title,
                subtitle,
                url,
                account,
                reference,
                kind,
            });
        }
    }
    let account = apps
        .iter()
        .find(|app| app.kind == "asistencia" && !app.account.is_empty())
        .and_then(|app| (!app.account.is_empty()).then(|| app.account.clone()))
        .or_else(|| {
            apps.iter()
                .find(|app| !app.account.is_empty())
                .map(|app| app.account.clone())
        });

    let mut regulations = Vec::new();
    if let Ok(selector) = Selector::parse("#mainnav-menu a[href^=\"http\"]") {
        for link in doc.select(&selector) {
            let Some(href) = link.attr("href") else {
                continue;
            };
            let label = normalize_space(&link.text().collect::<Vec<_>>().join(" "));
            if label.is_empty() {
                continue;
            }
            if regulations
                .iter()
                .any(|existing: &PortalLink| existing.label == label && existing.url == href)
            {
                continue;
            }
            regulations.push(PortalLink {
                label,
                url: href.to_string(),
                description: link.attr("title").map(str::to_owned),
            });
        }
    }

    let postback_re = Regex::new(r"__doPostBack\('([^']*)',\s*'([^']*)'\)").expect("regex");
    let mut resource_postbacks = Vec::new();
    if let Ok(selector) = Selector::parse("#mainnav-menu a[onclick]") {
        for link in doc.select(&selector) {
            let Some(onclick) = link.attr("onclick") else {
                continue;
            };
            let label = normalize_space(&link.text().collect::<Vec<_>>().join(" "));
            if label.is_empty() {
                continue;
            }
            let Some(captures) = postback_re.captures(onclick) else {
                continue;
            };
            if &captures[1] == "navigate" {
                resource_postbacks.push((label, captures[1].to_string(), captures[2].to_string()));
            }
        }
    }

    ParsedPanel {
        panel: PortalPanel {
            greeting_name,
            display_name,
            email,
            campus,
            account,
            apps,
            regulations,
            resource_pages: Vec::new(),
            website_url,
            warnings: Vec::new(),
        },
        hidden,
        resource_postbacks,
    }
}

pub(crate) fn percent_decode(input: &str) -> String {
    fn hex(byte: u8) -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            b'A'..=b'F' => Some(byte - b'A' + 10),
            _ => None,
        }
    }
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let (Some(high), Some(low)) = (hex(bytes[index + 1]), hex(bytes[index + 2])) {
                out.push((high << 4) | low);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn file_name_from_url(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let segment = path.rsplit('/').next().unwrap_or("recurso");
    let decoded = percent_decode(segment)
        .replace(['\\', '/', '\0'], "_")
        .trim()
        .to_string();
    if decoded.is_empty() {
        "recurso".into()
    } else {
        decoded.chars().take(180).collect()
    }
}

fn pretty_label_from_file(file_name: &str) -> String {
    let stem = Path::new(file_name)
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or(file_name);
    normalize_space(&stem.replace(['_', '-'], " "))
}

fn parse_resources_page(html: &str, key: &str, fallback_title: &str) -> PortalResourcePage {
    let doc = Html::parse_document(html);
    let title =
        select_text(&doc, "#ctl10_pAccesos h3").unwrap_or_else(|| fallback_title.to_string());
    let mut resources: Vec<PortalResource> = Vec::new();
    let mut category = "Logos y plantillas".to_string();
    if let Ok(container_selector) = Selector::parse("#ctl10_pAccesos") {
        if let Some(container) = doc.select(&container_selector).next() {
            for element in container.descendent_elements() {
                match element.value().name() {
                    "h4" => {
                        let text = normalize_space(&element.text().collect::<Vec<_>>().join(" "));
                        if !text.is_empty() {
                            category = text;
                        }
                    }
                    "a" => {
                        let Some(href) = element.attr("href") else {
                            continue;
                        };
                        if !href.starts_with("Documentos/") && !href.contains("/Documentos/") {
                            continue;
                        }
                        let url = if href.starts_with("http") {
                            href.to_string()
                        } else {
                            format!("{PORTAL_BASE}/{}", href.trim_start_matches('/'))
                        };
                        if resources.iter().any(|resource| resource.url == url) {
                            continue;
                        }
                        let file_name = file_name_from_url(&url);
                        let text = normalize_space(&element.text().collect::<Vec<_>>().join(" "));
                        let label = if !text.is_empty() {
                            text
                        } else {
                            element
                                .select(&Selector::parse("img").expect("selector"))
                                .next()
                                .and_then(|img| img.attr("alt").map(str::to_owned))
                                .map(|alt| normalize_space(&alt))
                                .filter(|alt| !alt.is_empty())
                                .unwrap_or_else(|| pretty_label_from_file(&file_name))
                        };
                        let extension = Path::new(&file_name)
                            .extension()
                            .and_then(|value| value.to_str())
                            .map(|value| value.to_ascii_lowercase())
                            .unwrap_or_default();
                        resources.push(PortalResource {
                            label,
                            file_name,
                            url,
                            category: category.clone(),
                            extension,
                        });
                    }
                    _ => {}
                }
            }
        }
    }
    PortalResourcePage {
        key: key.to_string(),
        title,
        resources,
    }
}

async fn portal_get(session: &str, url: &str) -> Result<String, CmdError> {
    if !url.starts_with(PORTAL_BASE) {
        return Err(CmdError::new("bad_request", "URL del Portal no permitida."));
    }
    let response = http()
        .get(url)
        .header(COOKIE, cookie_header(session))
        .header(ACCEPT, "text/html,application/xhtml+xml")
        .send()
        .await
        .map_err(|e| {
            CmdError::new(
                "network",
                format!("No se pudo conectar con el Portal. Revisa tu conexión. ({e})"),
            )
        })?;
    let status = response.status();
    if !status.is_success() {
        return Err(CmdError::new(
            "portal_error",
            format!("El Portal respondió con un error ({status})."),
        ));
    }
    response.text().await.map_err(|e| {
        CmdError::new(
            "portal_error",
            format!("No se pudo leer la respuesta del Portal. ({e})"),
        )
    })
}

async fn portal_postback(
    session: &str,
    hidden: &HashMap<String, String>,
    event_target: &str,
    event_argument: &str,
) -> Result<String, CmdError> {
    let mut fields = hidden.clone();
    fields.insert("__EVENTTARGET".to_string(), event_target.to_string());
    fields.insert("__EVENTARGUMENT".to_string(), event_argument.to_string());
    let pairs: Vec<(String, String)> = fields.into_iter().collect();
    let response = http()
        .post(PANEL_URL)
        .header(COOKIE, cookie_header(session))
        .header(ACCEPT, "text/html,application/xhtml+xml")
        .form(&pairs)
        .send()
        .await
        .map_err(|e| {
            CmdError::new(
                "network",
                format!("No se pudo conectar con el Portal. Revisa tu conexión. ({e})"),
            )
        })?;
    let status = response.status();
    if !status.is_success() {
        return Err(CmdError::new(
            "portal_error",
            format!("El Portal respondió con un error ({status})."),
        ));
    }
    let html = response.text().await.map_err(|e| {
        CmdError::new(
            "portal_error",
            format!("No se pudo leer la respuesta del Portal. ({e})"),
        )
    })?;
    if is_login_html(&html) {
        return Err(unauthorized_error());
    }
    Ok(html)
}

async fn fetch_panel_html(session: &str) -> Result<String, CmdError> {
    let mut html = portal_get(session, PANEL_URL).await?;
    if is_login_html(&html) {
        return Err(unauthorized_error());
    }
    if !html.contains("ctl10_lblNombreSaludo")
        && html.contains("Información de usuario")
        && html.contains("ctl10_bSalir")
    {
        let hidden = {
            let doc = Html::parse_document(&html);
            extract_hidden_fields(&doc)
        };
        if let Ok(restored) = portal_postback(session, &hidden, "ctl10$bSalir", "").await {
            if restored.contains("ctl10_lblNombreSaludo") {
                html = restored;
            }
        }
    }
    Ok(html)
}

async fn fetch_panel(session: &str) -> Result<ParsedPanel, CmdError> {
    let html = fetch_panel_html(session).await?;
    let mut parsed = parse_panel(&html);
    let postbacks = parsed.resource_postbacks.clone();
    for (label, target, argument) in postbacks {
        let key = if argument.to_ascii_lowercase().contains("ceutec") {
            "ceutec"
        } else if argument.to_ascii_lowercase().contains("unitec") {
            "unitec"
        } else {
            "recursos"
        };
        match portal_postback(session, &parsed.hidden, &target, &argument).await {
            Ok(page_html) => {
                let page = parse_resources_page(&page_html, key, &label);
                if page.resources.is_empty() {
                    parsed
                        .panel
                        .warnings
                        .push(format!("«{label}» no mostró archivos descargables."));
                }
                parsed.panel.resource_pages.push(page);
            }
            Err(error) if error.code == "unauthorized" => return Err(error),
            Err(error) => parsed
                .panel
                .warnings
                .push(format!("No se pudo cargar «{label}»: {}", error.message)),
        }
    }
    Ok(parsed)
}

async fn fetch_panel_base_cookie(session: &str) -> Result<String, CmdError> {
    let html = fetch_panel_html(session).await?;
    let base = Regex::new(r"crearGalleta\('accesoComunidadUTC','([^']*)'")
        .expect("regex")
        .captures(&html)
        .and_then(|captures| captures.get(1))
        .map(|m| m.as_str().to_string())
        .unwrap_or_default();
    if base.is_empty() {
        return Err(CmdError::new(
            "portal_error",
            "El Portal no devolvió los datos de acceso para las aplicaciones.",
        ));
    }
    Ok(base)
}

fn community_cookie_value(base: &str, account: &str, reference: &str) -> String {
    let mut fields: Vec<(String, String)> = base
        .split('&')
        .filter_map(|pair| {
            pair.split_once('=')
                .map(|(key, value)| (key.to_string(), value.to_string()))
        })
        .collect();
    if fields.is_empty() {
        fields.push(("cuenta".to_string(), String::new()));
        fields.push(("referencia".to_string(), String::new()));
    }
    let mut has_account = false;
    let mut has_reference = false;
    for (key, value) in fields.iter_mut() {
        if key == "cuenta" {
            *value = account.to_string();
            has_account = true;
        } else if key == "referencia" {
            *value = reference.to_string();
            has_reference = true;
        }
    }
    if !has_account {
        fields.push(("cuenta".to_string(), account.to_string()));
    }
    if !has_reference {
        fields.push(("referencia".to_string(), reference.to_string()));
    }
    fields
        .iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join("&")
}

fn community_cookie(value: String) -> Cookie<'static> {
    Cookie::build((COMMUNITY_COOKIE.to_string(), value))
        .domain(".unitec.edu")
        .path("/")
        .secure(true)
        .http_only(false)
        .build()
}

fn portal_session_cookie(session: String) -> Cookie<'static> {
    Cookie::build((PORTAL_COOKIE.to_string(), session))
        .domain(PORTAL_HOST)
        .path("/")
        .secure(true)
        .http_only(true)
        .build()
}

fn sanitize_title(title: &str) -> String {
    let clean: String = title.chars().filter(|c| !c.is_control()).collect();
    let clean = clean.trim();
    if clean.is_empty() {
        "Portal UNITEC".into()
    } else {
        clean.chars().take(60).collect()
    }
}

fn sanitize_label_part(value: &str) -> String {
    value
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .chars()
        .take(40)
        .collect()
}

fn window_label_for_host(host: &str) -> String {
    format!("svc-app-{}", sanitize_label_part(host))
}

fn validate_app_url(raw: &str) -> Result<tauri::Url, CmdError> {
    let mut parsed = raw
        .parse::<tauri::Url>()
        .map_err(|_| CmdError::new("bad_request", "Enlace de aplicación inválido."))?;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(CmdError::new(
            "bad_request",
            "Enlace de aplicación inválido.",
        ));
    }
    let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
    let allowed = host == "unitec.edu"
        || host.ends_with(".unitec.edu")
        || host == "unitechonduras.instructure.com"
        || host == "portal.office.com"
        || host == "office.com"
        || host == "www.office.com"
        || host == "www.microsoft365.com"
        || host == "www.microsoft.com"
        || host == "login.microsoftonline.com";
    if !allowed || parsed.port().is_some() {
        return Err(CmdError::new(
            "bad_request",
            "Solo se pueden abrir aplicaciones oficiales de UNITEC, Canvas o Microsoft 365.",
        ));
    }
    match parsed.scheme() {
        "https" => {}
        "http" => {
            parsed
                .set_scheme("https")
                .map_err(|_| CmdError::new("bad_request", "Enlace de aplicación inválido."))?;
        }
        _ => {
            return Err(CmdError::new(
                "bad_request",
                "Enlace de aplicación inválido.",
            ))
        }
    }
    Ok(parsed)
}

pub(crate) fn validate_external_url(raw: &str) -> Result<tauri::Url, CmdError> {
    let parsed = raw
        .parse::<tauri::Url>()
        .map_err(|_| CmdError::new("bad_request", "Enlace externo inválido."))?;
    let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
    let allowed = host == "unitec.edu"
        || host == "www.unitec.edu"
        || host == "ceutec.hn"
        || host == "www.ceutec.hn"
        || host == "encuestas.unitec.edu";
    if parsed.scheme() != "https" || !allowed {
        return Err(CmdError::new(
            "bad_request",
            "Solo se pueden abrir enlaces oficiales de UNITEC o CEUTEC.",
        ));
    }
    Ok(parsed)
}

fn validate_resource_url(raw: &str) -> Result<tauri::Url, CmdError> {
    let parsed = raw
        .parse::<tauri::Url>()
        .map_err(|_| CmdError::new("bad_request", "Recurso del Portal inválido."))?;
    if parsed.scheme() != "https"
        || parsed.host_str() != Some(PORTAL_HOST)
        || !parsed.path().starts_with("/Documentos/")
    {
        return Err(CmdError::new(
            "bad_request",
            "Solo se pueden descargar recursos del Portal.",
        ));
    }
    Ok(parsed)
}

fn create_or_update_window(
    app: &AppHandle,
    label: &str,
    title: &str,
    target: tauri::Url,
    cookies: Vec<Cookie<'static>>,
    init_script: Option<&str>,
) -> Result<bool, CmdError> {
    let apply_cookies = !cookies.is_empty();
    if let Some(window) = app.get_webview_window(label) {
        for cookie in &cookies {
            let _ = window.set_cookie(cookie.clone());
        }
        if apply_cookies {
            window
                .navigate(target)
                .map_err(|e| CmdError::new("window_error", format!("No se pudo navegar: {e}")))?;
        }
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return Ok(true);
    }
    #[allow(unused_mut)]
    let mut builder = WebviewWindowBuilder::new(app, label, WebviewUrl::External(target.clone()))
        .title(sanitize_title(title));
    if let Some(script) = init_script {
        builder = builder.initialization_script(script);
    }
    #[cfg(desktop)]
    {
        builder = builder
            .inner_size(1180.0, 820.0)
            .min_inner_size(380.0, 520.0)
            .center();
    }
    let window = builder
        .build()
        .map_err(|e| CmdError::new("window_error", format!("No se pudo abrir la ventana: {e}")))?;
    if apply_cookies {
        for cookie in &cookies {
            let _ = window.set_cookie(cookie.clone());
        }
        // La primera carga pudo salir sin las cookies; recargamos ya con la sesión puesta.
        window
            .navigate(target.clone())
            .map_err(|e| CmdError::new("window_error", format!("No se pudo navegar: {e}")))?;
    }
    Ok(false)
}

fn clear_portal_webview_cookies(app: &AppHandle) {
    let Ok(url) = "https://portal.unitec.edu/".parse::<tauri::Url>() else {
        return;
    };
    for label in [WEBVIEW_LABEL, PROFILE_LABEL] {
        if let Some(window) = app.get_webview_window(label) {
            if let Ok(cookies) = window.cookies_for_url(url.clone()) {
                for cookie in cookies {
                    if cookie.name() == PORTAL_COOKIE || cookie.name() == COMMUNITY_COOKIE {
                        let _ = window.delete_cookie(cookie);
                    }
                }
            }
        }
    }
}

fn normalize_portal_username(raw: &str) -> Result<String, CmdError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(CmdError::new(
            "bad_request",
            "Escribe tu usuario del Portal (sin @unitec.edu).",
        ));
    }
    let username = if let Some((user, domain)) = trimmed.split_once('@') {
        let domain = domain.to_ascii_lowercase();
        if domain != "unitec.edu" && domain != "ceutec.edu" {
            return Err(CmdError::new(
                "bad_request",
                "Usa tu usuario de correo UNITEC o CEUTEC (sin @unitec.edu).",
            ));
        }
        user.to_string()
    } else {
        trimmed.to_string()
    };
    if username.is_empty()
        || username.len() > 64
        || !username
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    {
        return Err(CmdError::new(
            "bad_request",
            "El usuario del Portal solo debe tener letras, números, puntos, guiones o guion bajo.",
        ));
    }
    Ok(username)
}

fn validate_password(password: &str, empty_message: &str) -> Result<(), CmdError> {
    if password.is_empty() || password.len() > 128 || password.chars().any(|c| c.is_control()) {
        return Err(CmdError::new("bad_request", empty_message));
    }
    Ok(())
}

fn portal_login_script(username: &str, password: &str) -> String {
    let user_json = serde_json::to_string(username).unwrap_or_else(|_| "\"\"".into());
    let mut pass_json = serde_json::to_string(password).unwrap_or_else(|_| "\"\"".into());
    let script = format!(
        r#"(function () {{
  try {{
    if (location.hostname !== 'portal.unitec.edu') return;
    var user = document.getElementById('ctl10_tbUsuario');
    var pass = document.getElementById('ctl10_tbContrasena');
    if (!user || !pass) return;
    if (sessionStorage.getItem('unitec_hub_login_sent') === '1') return;
    sessionStorage.setItem('unitec_hub_login_sent', '1');
    user.value = {user_json};
    pass.value = {pass_json};
    user.dispatchEvent(new Event('input', {{ bubbles: true }}));
    pass.dispatchEvent(new Event('input', {{ bubbles: true }}));
    var button = document.getElementById('ctl10_bIngresar');
    if (button) button.click(); else if (user.form) user.form.submit();
  }} catch (e) {{}}
}})();"#
    );
    pass_json.zeroize();
    script
}

#[tauri::command]
pub async fn portal_login_with_credentials(
    app: AppHandle,
    username: String,
    password: String,
) -> Result<PortalPanel, CmdError> {
    let username = normalize_portal_username(&username)?;
    validate_password(
        &password,
        "Escribe tu contraseña del Portal. No se guarda en la app.",
    )?;
    let mut password = password;
    let mut script = portal_login_script(&username, &password);
    password.zeroize();

    let target = PANEL_URL
        .parse::<tauri::Url>()
        .map_err(|_| CmdError::internal("URL del Portal inválida."))?;
    let window = match app.get_webview_window(WEBVIEW_LABEL) {
        Some(window) => {
            let _ = window
                .eval("try { sessionStorage.removeItem('unitec_hub_login_sent'); } catch (e) {}");
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
            window
        }
        None => {
            #[allow(unused_mut)]
            let mut builder =
                WebviewWindowBuilder::new(&app, WEBVIEW_LABEL, WebviewUrl::External(target))
                    .title("Iniciar sesión · Portal UNITEC");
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
                    format!("No se pudo abrir la ventana de inicio de sesión: {e}"),
                )
            })?
        }
    };

    let portal_url = "https://portal.unitec.edu/"
        .parse::<tauri::Url>()
        .map_err(|_| CmdError::internal("URL del Portal inválida."))?;
    let mut result: Result<PortalPanel, CmdError> = Err(CmdError::new(
        "login_timeout",
        "No se pudo completar el inicio de sesión en el Portal. Revisa tu usuario y contraseña o completa la verificación en la ventana que se abrió.",
    ));
    for attempt in 0..25 {
        let _ = window.eval(&script);
        if let Ok(cookies) = window.cookies_for_url(portal_url.clone()) {
            if let Some(session) = cookies
                .iter()
                .find(|cookie| cookie.name() == PORTAL_COOKIE)
                .map(|cookie| cookie.value().to_string())
            {
                if let Ok(clean) = clean_session_id(&session) {
                    if let Ok(parsed) = fetch_panel(&clean).await {
                        match secrets::save_secret(&app, secrets::PORTAL_SESSION, &clean) {
                            Ok(()) => {
                                result = Ok(parsed.panel);
                                break;
                            }
                            Err(error) => {
                                result = Err(error);
                                break;
                            }
                        }
                    }
                }
            }
        }
        if attempt < 24 {
            tokio::time::sleep(Duration::from_millis(800)).await;
        }
    }
    script.zeroize();
    if result.is_ok() {
        let _ = window.close();
    }
    result
}

#[tauri::command]
pub async fn portal_save_session(
    app: AppHandle,
    session_id: String,
) -> Result<PortalPanel, CmdError> {
    let session = clean_session_id(&session_id)?;
    let parsed = fetch_panel(&session).await?;
    secrets::save_secret(&app, secrets::PORTAL_SESSION, &session)?;
    Ok(parsed.panel)
}

#[tauri::command]
pub async fn portal_panel(app: AppHandle) -> Result<PortalPanel, CmdError> {
    let session = secrets::load_secret(&app, secrets::PORTAL_SESSION)
        .map(|(value, _)| value)
        .ok_or_else(|| {
            CmdError::new(
                "no_session",
                "Conecta tu cuenta del Portal para ver esta sección.",
            )
        })?;
    let parsed = fetch_panel(&session).await?;
    Ok(parsed.panel)
}

#[tauri::command]
pub async fn portal_import_session(app: AppHandle) -> Result<PortalPanel, CmdError> {
    let window = app.get_webview_window(WEBVIEW_LABEL).ok_or_else(|| {
        CmdError::new(
            "no_window",
            "Abre el Portal e inicia sesión en esa ventana; después vuelve aquí para conectar la sesión.",
        )
    })?;
    let url = "https://portal.unitec.edu/"
        .parse::<tauri::Url>()
        .map_err(|_| CmdError::internal("URL del Portal inválida."))?;
    let cookies = window.cookies_for_url(url).map_err(|e| {
        CmdError::new(
            "cookie_error",
            format!("No se pudo leer la sesión de la ventana del Portal: {e}"),
        )
    })?;
    let session = cookies
        .iter()
        .find(|cookie| cookie.name() == PORTAL_COOKIE)
        .map(|cookie| cookie.value().to_string())
        .ok_or_else(|| {
            CmdError::new(
                "no_session",
                "No encontramos una sesión iniciada en la ventana del Portal. Inicia sesión allí y vuelve a intentar.",
            )
        })?;
    let session = clean_session_id(&session)?;
    let parsed = fetch_panel(&session).await?;
    secrets::save_secret(&app, secrets::PORTAL_SESSION, &session)?;
    Ok(parsed.panel)
}

#[tauri::command]
pub async fn portal_forget(app: AppHandle) -> Result<(), CmdError> {
    secrets::delete_secret(&app, secrets::PORTAL_SESSION);
    clear_portal_webview_cookies(&app);
    Ok(())
}

#[tauri::command]
pub async fn portal_logout(app: AppHandle) -> Result<(), CmdError> {
    if let Some((session, _)) = secrets::load_secret(&app, secrets::PORTAL_SESSION) {
        if let Ok(html) = portal_get(&session, PANEL_URL).await {
            if !is_login_html(&html) {
                let parsed = parse_panel(&html);
                let _ = portal_postback(&session, &parsed.hidden, "ctl10$lbSalir", "").await;
            }
        }
    }
    secrets::delete_secret(&app, secrets::PORTAL_SESSION);
    clear_portal_webview_cookies(&app);
    Ok(())
}

#[tauri::command]
pub async fn portal_open_app(
    app: AppHandle,
    url: String,
    account: String,
    reference: String,
    title: String,
) -> Result<OpenedWindow, CmdError> {
    let target = validate_app_url(&url)?;
    let account = account.trim().to_string();
    let reference = reference.trim().to_string();
    if account.len() > 32 || !account.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(CmdError::new(
            "bad_request",
            "Cuenta de aplicación inválida.",
        ));
    }
    if reference.is_empty() || reference.len() > 6 || !reference.chars().all(|c| c.is_ascii_digit())
    {
        return Err(CmdError::new(
            "bad_request",
            "Referencia de aplicación inválida.",
        ));
    }
    let session = secrets::load_secret(&app, secrets::PORTAL_SESSION)
        .map(|(value, _)| value)
        .ok_or_else(|| {
            CmdError::new(
                "no_session",
                "Conecta tu cuenta del Portal para abrir sus aplicaciones.",
            )
        })?;
    let base_cookie = fetch_panel_base_cookie(&session).await?;
    let value = community_cookie_value(&base_cookie, &account, &reference);
    let host = target.host_str().unwrap_or("").to_ascii_lowercase();
    let label = window_label_for_host(&host);
    let window_title = sanitize_title(&title);
    let mut cookies = vec![community_cookie(value)];
    if host == PORTAL_HOST {
        cookies.push(portal_session_cookie(session));
    }
    let reused =
        create_or_update_window(&app, &label, &window_title, target.clone(), cookies, None)?;
    Ok(OpenedWindow {
        label,
        url: target.to_string(),
        reused,
        title: window_title,
    })
}

#[tauri::command]
pub async fn portal_open_web(app: AppHandle) -> Result<OpenedWindow, CmdError> {
    let session = secrets::load_secret(&app, secrets::PORTAL_SESSION).map(|(value, _)| value);
    let cookies: Vec<Cookie<'static>> = session.into_iter().map(portal_session_cookie).collect();
    let target = PANEL_URL
        .parse::<tauri::Url>()
        .map_err(|_| CmdError::internal("URL del Portal inválida."))?;
    let reused = create_or_update_window(
        &app,
        WEBVIEW_LABEL,
        "Portal UNITEC",
        target.clone(),
        cookies,
        None,
    )?;
    Ok(OpenedWindow {
        label: WEBVIEW_LABEL.into(),
        url: target.to_string(),
        reused,
        title: "Portal UNITEC".into(),
    })
}

#[tauri::command]
pub async fn portal_open_profile(app: AppHandle) -> Result<OpenedWindow, CmdError> {
    let session = secrets::load_secret(&app, secrets::PORTAL_SESSION)
        .map(|(value, _)| value)
        .ok_or_else(|| {
            CmdError::new(
                "no_session",
                "Conecta tu cuenta del Portal para abrir tu perfil.",
            )
        })?;
    let cookies = vec![portal_session_cookie(session)];
    let target = PANEL_URL
        .parse::<tauri::Url>()
        .map_err(|_| CmdError::internal("URL del Portal inválida."))?;
    if let Some(window) = app.get_webview_window(PROFILE_LABEL) {
        for cookie in &cookies {
            let _ = window.set_cookie(cookie.clone());
        }
        let _ = window.eval(
            "try { sessionStorage.removeItem('unitec_hub_profile_sent'); } catch (e) {}\nlocation.href = 'https://portal.unitec.edu/panelPrincipal.aspx?accion=validarLocal';",
        );
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return Ok(OpenedWindow {
            label: PROFILE_LABEL.into(),
            url: target.to_string(),
            reused: true,
            title: "Mi perfil · Portal UNITEC".into(),
        });
    }
    #[allow(unused_mut)]
    let mut builder =
        WebviewWindowBuilder::new(&app, PROFILE_LABEL, WebviewUrl::External(target.clone()))
            .title("Mi perfil · Portal UNITEC")
            .initialization_script(PROFILE_SCRIPT);
    #[cfg(desktop)]
    {
        builder = builder
            .inner_size(1180.0, 820.0)
            .min_inner_size(380.0, 520.0)
            .center();
    }
    let window = builder.build().map_err(|e| {
        CmdError::new(
            "window_error",
            format!("No se pudo abrir la ventana de tu perfil: {e}"),
        )
    })?;
    for cookie in &cookies {
        let _ = window.set_cookie(cookie.clone());
    }
    window
        .navigate(target.clone())
        .map_err(|e| CmdError::new("window_error", format!("No se pudo navegar: {e}")))?;
    Ok(OpenedWindow {
        label: PROFILE_LABEL.into(),
        url: target.to_string(),
        reused: false,
        title: "Mi perfil · Portal UNITEC".into(),
    })
}

#[tauri::command]
pub fn open_external(app: AppHandle, url: String) -> Result<(), CmdError> {
    let parsed = validate_external_url(&url)?;
    app.opener()
        .open_url(parsed.to_string(), None::<&str>)
        .map_err(|e| {
            CmdError::new(
                "open_error",
                format!("No se pudo abrir el navegador predeterminado: {e}"),
            )
        })
}

fn sanitize_file_name(name: &str) -> String {
    let mut clean: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ' | '(' | ')') {
                c
            } else {
                '_'
            }
        })
        .collect();
    clean = clean.trim_matches(|c| c == '.' || c == ' ').to_string();
    if clean.is_empty() {
        clean = "recurso".into();
    }
    clean.chars().take(150).collect()
}

fn unique_download_path(dir: &Path, file_name: &str) -> PathBuf {
    let candidate = dir.join(file_name);
    if !candidate.exists() {
        return candidate;
    }
    let path = Path::new(file_name);
    let stem = path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("recurso");
    let extension = path.extension().and_then(|value| value.to_str());
    for number in 2..2000 {
        let name = match extension {
            Some(ext) => format!("{stem} ({number}).{ext}"),
            None => format!("{stem} ({number})"),
        };
        let candidate = dir.join(name);
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(format!(
        "{stem}-{}.bin",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or(0)
    ))
}

#[tauri::command]
pub async fn portal_download(app: AppHandle, url: String) -> Result<DownloadedFile, CmdError> {
    let target = validate_resource_url(&url)?;
    let session = secrets::load_secret(&app, secrets::PORTAL_SESSION).map(|(value, _)| value);
    let mut request = http().get(target.clone()).header(ACCEPT, "*/*");
    if let Some(session) = session {
        request = request.header(COOKIE, cookie_header(&session));
    }
    let response = request.send().await.map_err(|e| {
        CmdError::new(
            "network",
            format!("No se pudo descargar el recurso. Revisa tu conexión. ({e})"),
        )
    })?;
    let status = response.status();
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        return Err(unauthorized_error());
    }
    if !status.is_success() {
        return Err(CmdError::new(
            "portal_error",
            format!("El Portal respondió con un error al descargar ({status})."),
        ));
    }
    if let Some(length) = response.content_length() {
        if length as usize > MAX_DOWNLOAD_BYTES {
            return Err(CmdError::new(
                "too_large",
                "El archivo supera el límite de 60 MB para descargas desde la app.",
            ));
        }
    }
    let bytes = response.bytes().await.map_err(|e| {
        CmdError::new(
            "portal_error",
            format!("No se pudo recibir el archivo. ({e})"),
        )
    })?;
    if bytes.len() > MAX_DOWNLOAD_BYTES {
        return Err(CmdError::new(
            "too_large",
            "El archivo supera el límite de 60 MB para descargas desde la app.",
        ));
    }
    let file_name = sanitize_file_name(&file_name_from_url(&url));
    let dir = app
        .path()
        .download_dir()
        .or_else(|_| app.path().home_dir())
        .map_err(|e| CmdError::internal(format!("No se encontró la carpeta de descargas: {e}")))?;
    std::fs::create_dir_all(&dir)
        .map_err(|e| CmdError::internal(format!("No se pudo preparar Descargas: {e}")))?;
    let path = unique_download_path(&dir, &file_name);
    std::fs::write(&path, &bytes)
        .map_err(|e| CmdError::internal(format!("No se pudo guardar el archivo: {e}")))?;
    let final_name = path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or(&file_name)
        .to_string();
    Ok(DownloadedFile {
        file_name: final_name,
        path: path.to_string_lossy().into_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PANEL_HTML: &str = r##"
        <html><body>
        <script>crearGalleta('accesoComunidadUTC','id=1&cuenta=0&referencia=0&token=abc','.unitec.edu');</script>
        <div id="profile-nav"><span id="ctl10_lblNombreUsuario">Ana Perez</span>
        <span id="ctl10_lblTipoCampus">UNITEC</span>
        <span id="ctl10_lblCorreo"><span class="__cf_email__" data-cfemail="1b7a757a5b6e75726f7e78357e7f6e">[email]</span></span></div>
        <div id="ctl10_pAccesos">
          <h3 class="text-bold">¡Hola <span id="ctl10_lblNombreSaludo">Ana Maria Perez</span>!</h3>
          <a href="#" onclick="cambiarValorCampoGalleta('accesoComunidadUTC','cuenta','20231234','.unitec.edu');cambiarValorCampoGalleta('accesoComunidadUTC','referencia','42','.unitec.edu');abrirPagina('https://asistenciajaguar.unitec.edu/sso','20231234',false)">
            <div><img src="x.png"><h5 class="text-semibold mar-no">Asistencia Jaguar</h5><p class="text-semibold">20231234</p></div>
          </a>
          <a href="#" onclick="cambiarValorCampoGalleta('accesoComunidadUTC','cuenta','','.unitec.edu');cambiarValorCampoGalleta('accesoComunidadUTC','referencia','9','.unitec.edu');abrirPagina('http://portal.office.com','',false)">
            <div><h5 class="text-semibold mar-no">Correo O365</h5><p class="text-semibold"></p></div>
          </a>
          <a href="#" onclick="cambiarValorCampoGalleta('accesoComunidadUTC','cuenta','','.unitec.edu');cambiarValorCampoGalleta('accesoComunidadUTC','referencia','1','.unitec.edu');abrirPagina('https://registro.unitec.edu','',false)">
            <div><h5 class="text-semibold mar-no">Registro</h5><p class="text-semibold"></p></div>
          </a>
        </div>
        <nav id="mainnav-menu">
          <ul><li><a href="https://www.unitec.edu/assets/pdf/reglamento-academico.pdf" target="_blank" title="Reglamento Académico UNITEC">Académico UNITEC</a></li></ul>
          <ul><li><a href="#" onclick="javascript: __doPostBack('navigate', 'RecursosUnitec')">Recursos Unitec</a></li>
          <li><a href="#" onclick="javascript: __doPostBack('navigate', 'RecursosCeutec')">Recursos Ceutec</a></li></ul>
        </nav>
        <footer><a href="https://unitec.edu">Ir al sitio web de UNITEC</a></footer>
        <form id="formPrincipal"><input type="hidden" name="__VIEWSTATE" value="vs"/><input type="hidden" name="__EVENTVALIDATION" value="ev"/></form>
        </body></html>
    "##;

    const RESOURCES_HTML: &str = r##"
        <html><body><div id="ctl10_pAccesos">
          <h3 class="text-bold">Descarga de Recursos UNITEC</h3>
          <a href="Documentos/2025/UNITEC/PPT_UNITEC.pptx"><b>Plantilla para presentaciones</b></a>
          <h4>Manual de marca</h4>
          <a href="Documentos/2025/UNITEC/ManualMarcaUnitec/Manual_de_Marca_UNITEC.pdf">Manual de Marca Unitec</a>
          <a href="Documentos/2025/UNITEC/ManualMarcaUnitec/Guia%20de%20Promocionales.pdf"><img alt="Guía de promocionales"/></a>
        </div></body></html>
    "##;

    #[test]
    fn cleans_session_ids_from_raw_values() {
        assert_eq!(
            clean_session_id(" ASP.NET_SessionId=abcdefghijklmnopqrstuvwx; path=/ ").unwrap(),
            "abcdefghijklmnopqrstuvwx"
        );
        assert_eq!(
            clean_session_id("https://portal.unitec.edu/x?accion=validarLocal&sessionID=abcdefghijklmnopqrstuvwx")
                .unwrap(),
            "abcdefghijklmnopqrstuvwx"
        );
        assert!(clean_session_id("corto").is_err());
        assert!(clean_session_id("tiene espacio y no vale").is_err());
    }

    #[test]
    fn parses_panel_apps_tools_and_profile() {
        let parsed = parse_panel(PANEL_HTML);
        let panel = parsed.panel;
        assert_eq!(panel.greeting_name, "Ana Maria Perez");
        assert_eq!(panel.display_name, "Ana Perez");
        assert_eq!(panel.account.as_deref(), Some("20231234"));
        assert_eq!(panel.campus.as_deref(), Some("UNITEC"));
        assert_eq!(panel.email.as_deref(), Some("ana@unitec.edu"));
        assert_eq!(panel.apps.len(), 3);
        assert_eq!(panel.apps[0].kind, "asistencia");
        assert_eq!(panel.apps[0].reference, "42");
        assert_eq!(panel.apps[1].url, "https://portal.office.com");
        assert_eq!(panel.apps[2].kind, "registro");
        assert_eq!(panel.regulations.len(), 1);
        assert_eq!(panel.website_url.as_deref(), Some("https://unitec.edu"));
        assert!(parsed
            .resource_postbacks
            .iter()
            .any(|(_, _, argument)| argument == "RecursosUnitec"));
        assert_eq!(
            parsed.hidden.get("__VIEWSTATE").map(String::as_str),
            Some("vs")
        );
    }

    #[test]
    fn builds_community_cookie_preserving_fields() {
        let value =
            community_cookie_value("id=1&cuenta=0&referencia=0&token=abc", "20231234", "42");
        assert_eq!(value, "id=1&cuenta=20231234&referencia=42&token=abc");
        assert_eq!(
            community_cookie_value("id=1&cuenta=0&referencia=0&token=abc", "", "1"),
            "id=1&cuenta=&referencia=1&token=abc"
        );
    }

    #[test]
    fn normalizes_portal_usernames() {
        assert_eq!(
            normalize_portal_username("  juan.perez@unitec.edu ").unwrap(),
            "juan.perez"
        );
        assert_eq!(
            normalize_portal_username("juan_perez").unwrap(),
            "juan_perez"
        );
        assert!(normalize_portal_username("juan@evil.example").is_err());
        assert!(normalize_portal_username("").is_err());
        assert!(normalize_portal_username("con espacio").is_err());
    }

    #[test]
    fn login_script_escapes_credentials() {
        let script = portal_login_script("ana", "p\"a\\ss</script>");
        assert!(script.contains("p\\\"a\\\\ss</script>"));
        assert!(script.contains("ctl10_tbUsuario"));
        assert!(script.contains("ctl10_bIngresar"));
    }

    #[test]
    fn community_cookie_keeps_pairs_in_value() {
        let cookie = community_cookie("id=1&cuenta=20231234&referencia=42&token=abc".into());
        assert_eq!(cookie.name(), "accesoComunidadUTC");
        assert_eq!(
            cookie.value(),
            "id=1&cuenta=20231234&referencia=42&token=abc"
        );
        assert_eq!(cookie.domain(), Some("unitec.edu"));
        assert_eq!(cookie.path(), Some("/"));
        assert_eq!(cookie.secure(), Some(true));
        assert_eq!(cookie.http_only(), Some(false));
    }

    #[test]
    fn parses_resources_with_categories() {
        let page = parse_resources_page(RESOURCES_HTML, "unitec", "Recursos Unitec");
        assert_eq!(page.title, "Descarga de Recursos UNITEC");
        assert_eq!(page.resources.len(), 3);
        assert_eq!(page.resources[0].category, "Logos y plantillas");
        assert_eq!(page.resources[0].label, "Plantilla para presentaciones");
        assert_eq!(page.resources[0].extension, "pptx");
        assert_eq!(page.resources[1].category, "Manual de marca");
        assert_eq!(page.resources[2].label, "Guía de promocionales");
        assert_eq!(
            page.resources[2].url,
            "https://portal.unitec.edu/Documentos/2025/UNITEC/ManualMarcaUnitec/Guia%20de%20Promocionales.pdf"
        );
    }

    #[test]
    fn restricts_app_and_external_urls() {
        assert!(validate_app_url("https://registro.unitec.edu").is_ok());
        assert!(validate_app_url("http://portal.office.com").is_ok());
        assert!(validate_app_url("https://evil.example").is_err());
        assert!(validate_app_url("https://unitec.edu.evil.example").is_err());
        assert!(validate_app_url("javascript:alert(1)").is_err());
        assert!(validate_external_url("https://www.unitec.edu/assets/pdf/x.pdf").is_ok());
        assert!(validate_external_url("http://www.unitec.edu/x.pdf").is_err());
        assert!(validate_external_url("https://evil.example/x.pdf").is_err());
        assert!(validate_resource_url("https://portal.unitec.edu/Documentos/2025/a.pdf").is_ok());
        assert!(validate_resource_url("https://portal.unitec.edu/panelPrincipal.aspx").is_err());
        assert!(validate_resource_url("https://evil.example/Documentos/a.pdf").is_err());
    }

    #[test]
    fn sanitizes_file_names() {
        assert_eq!(sanitize_file_name("../../etc/passwd"), "_.._etc_passwd");
        assert_eq!(sanitize_file_name("   "), "recurso");
        assert_eq!(
            sanitize_file_name("Guía de Promocionales.pdf"),
            "Guía de Promocionales.pdf"
        );
    }

    #[test]
    #[ignore = "requiere PORTAL_SESSION_ID y conexión real"]
    fn live_portal_panel() {
        let session = std::env::var("PORTAL_SESSION_ID").expect("PORTAL_SESSION_ID no definido");
        let session = clean_session_id(&session).expect("session id válido");
        let parsed = tauri::async_runtime::block_on(fetch_panel(&session)).expect("panel");
        assert!(
            !parsed.panel.apps.is_empty(),
            "el panel debe traer aplicaciones"
        );
        assert!(
            !parsed.panel.resource_pages.is_empty(),
            "el panel debe traer páginas de recursos"
        );
        println!(
            "portal live ok: apps={} reglamentos={} recursos={}",
            parsed.panel.apps.len(),
            parsed.panel.regulations.len(),
            parsed
                .panel
                .resource_pages
                .iter()
                .map(|page| page.resources.len())
                .sum::<usize>()
        );
    }
}
