use std::sync::OnceLock;
use std::time::Duration;

use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use zeroize::Zeroize;

use crate::error::CmdError;
use crate::portal::percent_decode;
use crate::secrets;

pub const BASE_URL: &str = "https://unitechonduras.instructure.com";
const LOGIN_URL: &str = "https://unitechonduras.instructure.com/login/canvas";
const LOGIN_WINDOW_LABEL: &str = "svc-canvas-login";

fn http() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(25))
            .user_agent("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36 UNITEC-Hub/0.1")
            .build()
            .expect("cliente HTTP válido")
    })
}

fn valid_api_path(path: &str) -> bool {
    path.starts_with("/api/v1/")
        && !path.contains("//")
        && !path.contains("..")
        && !path.contains('?')
        && !path.contains('#')
        && !path.contains('\\')
        && !path.chars().any(|c| c.is_control() || c.is_whitespace())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CookiePair {
    name: String,
    value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredCanvasSession {
    cookies: Vec<CookiePair>,
    csrf: Option<String>,
}

#[derive(Debug, Clone)]
enum CanvasAuth {
    Token(String),
    Session(StoredCanvasSession),
}

fn stored_session_from_cookie_values(cookies: &[CookiePair]) -> Option<StoredCanvasSession> {
    if cookies.is_empty() {
        return None;
    }
    let csrf = cookies
        .iter()
        .find(|cookie| cookie.name == "_csrf_token")
        .map(|cookie| percent_decode(&cookie.value));
    Some(StoredCanvasSession {
        cookies: cookies.to_vec(),
        csrf,
    })
}

fn session_cookie_header(session: &StoredCanvasSession) -> String {
    session
        .cookies
        .iter()
        .map(|cookie| format!("{}={}", cookie.name, cookie.value))
        .collect::<Vec<_>>()
        .join("; ")
}

fn load_auth(app: &AppHandle) -> Result<CanvasAuth, CmdError> {
    if let Some((token, _)) = secrets::load_secret(app, secrets::CANVAS_TOKEN) {
        return Ok(CanvasAuth::Token(token));
    }
    if let Some((raw, _)) = secrets::load_secret(app, secrets::CANVAS_SESSION) {
        if let Ok(session) = serde_json::from_str::<StoredCanvasSession>(&raw) {
            if !session.cookies.is_empty() {
                return Ok(CanvasAuth::Session(session));
            }
        }
    }
    Err(CmdError::new(
        "no_token",
        "Conecta tu cuenta de Canvas para ver esta sección.",
    ))
}

pub fn auth_state(app: &AppHandle) -> secrets::TokenState {
    let token = secrets::secret_state(app, secrets::CANVAS_TOKEN);
    if token.has_token {
        return token;
    }
    let session = secrets::secret_state(app, secrets::CANVAS_SESSION);
    if session.has_token {
        return session;
    }
    secrets::TokenState {
        has_token: false,
        storage: None,
    }
}

async fn get_json(
    auth: &CanvasAuth,
    path: &str,
    query: &[(&str, &str)],
) -> Result<Value, CmdError> {
    if !valid_api_path(path) {
        return Err(CmdError::new("bad_request", "Ruta de Canvas no permitida."));
    }
    let url = format!("{BASE_URL}{path}");
    let mut request = http()
        .get(url)
        .query(query)
        .header(reqwest::header::ACCEPT, "application/json");
    match auth {
        CanvasAuth::Token(token) => {
            request = request.header(reqwest::header::AUTHORIZATION, format!("Bearer {token}"));
        }
        CanvasAuth::Session(session) => {
            request = request.header(reqwest::header::COOKIE, session_cookie_header(session));
            if let Some(csrf) = &session.csrf {
                request = request.header("X-CSRF-Token", csrf.as_str());
            }
        }
    }
    let response = request.send().await.map_err(|e| {
        CmdError::new(
            "network",
            format!("No se pudo conectar con Canvas. Revisa tu conexión. ({e})"),
        )
    })?;
    let status = response.status();
    if status == StatusCode::UNAUTHORIZED {
        return Err(CmdError::new(
            "unauthorized",
            "Canvas rechazó tu sesión o token. Vuelve a conectar tu cuenta.",
        ));
    }
    if status == StatusCode::FORBIDDEN {
        return Err(CmdError::new(
            "forbidden",
            "Tu cuenta no tiene permiso para ver esta información en Canvas.",
        ));
    }
    if status == StatusCode::TOO_MANY_REQUESTS {
        return Err(CmdError::new(
            "rate_limited",
            "Canvas pidió esperar un momento antes de más solicitudes. Intenta de nuevo en unos segundos.",
        ));
    }
    if !status.is_success() {
        return Err(CmdError::new(
            "canvas_error",
            format!("Canvas respondió con un error ({status})."),
        ));
    }
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !content_type.contains("json") {
        return Err(CmdError::new(
            "unauthorized",
            "Canvas pidió iniciar sesión de nuevo. Vuelve a conectar tu cuenta.",
        ));
    }
    response.json::<Value>().await.map_err(|e| {
        CmdError::new(
            "canvas_error",
            format!("Canvas devolvió una respuesta inesperada. ({e})"),
        )
    })
}

fn normalize_canvas_login_id(raw: &str) -> Result<String, CmdError> {
    let value = raw.trim();
    if value.is_empty()
        || value.len() > 100
        || !value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '@'))
    {
        return Err(CmdError::new(
            "bad_request",
            "Escribe tu correo electrónico o usuario de Canvas, sin espacios.",
        ));
    }
    Ok(value.to_string())
}

fn canvas_login_script(login_id: &str, password: &str) -> String {
    let id_json = serde_json::to_string(login_id).unwrap_or_else(|_| "\"\"".into());
    let mut pass_json = serde_json::to_string(password).unwrap_or_else(|_| "\"\"".into());
    let script = format!(
        r#"(function () {{
  try {{
    if (location.hostname !== 'unitechonduras.instructure.com') return;
    var user = document.getElementById('pseudonym_session_unique_id');
    var pass = document.getElementById('pseudonym_session_password');
    if (!user || !pass) return;
    if (sessionStorage.getItem('unitec_hub_canvas_login_sent') === '1') return;
    sessionStorage.setItem('unitec_hub_canvas_login_sent', '1');
    user.value = {id_json};
    pass.value = {pass_json};
    user.dispatchEvent(new Event('input', {{ bubbles: true }}));
    pass.dispatchEvent(new Event('input', {{ bubbles: true }}));
    var form = user.form;
    var button = form ? form.querySelector('input[type="submit"], button[type="submit"]') : null;
    if (button) button.click(); else if (form) form.submit();
  }} catch (e) {{}}
}})();"#
    );
    pass_json.zeroize();
    script
}

fn clear_canvas_webview_cookies(app: &AppHandle) {
    let Ok(url) = "https://unitechonduras.instructure.com/".parse::<tauri::Url>() else {
        return;
    };
    for label in ["svc-canvas", LOGIN_WINDOW_LABEL] {
        if let Some(window) = app.get_webview_window(label) {
            if let Ok(cookies) = window.cookies_for_url(url.clone()) {
                for cookie in cookies {
                    let _ = window.delete_cookie(cookie);
                }
            }
        }
    }
}

fn str_field(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn non_empty(value: Option<String>) -> Option<String> {
    value.filter(|s| !s.trim().is_empty())
}

fn f64_field(value: &Value, key: &str) -> Option<f64> {
    value.get(key).and_then(|v| {
        v.as_f64()
            .or_else(|| v.as_str().and_then(|s| s.parse::<f64>().ok()))
    })
}

fn id_string(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CanvasProfile {
    pub id: u64,
    pub name: String,
    pub short_name: Option<String>,
    pub login_id: Option<String>,
    pub primary_email: Option<String>,
    pub avatar_url: Option<String>,
}

fn map_profile(value: &Value) -> CanvasProfile {
    CanvasProfile {
        id: value.get("id").and_then(Value::as_u64).unwrap_or(0),
        name: non_empty(str_field(value, "name")).unwrap_or_else(|| "Estudiante".into()),
        short_name: non_empty(str_field(value, "short_name")),
        login_id: non_empty(str_field(value, "login_id")),
        primary_email: non_empty(str_field(value, "primary_email")),
        avatar_url: non_empty(str_field(value, "avatar_url")),
    }
}

#[derive(Debug, Serialize)]
pub struct CourseCard {
    pub id: u64,
    pub name: String,
    pub course_code: Option<String>,
    pub term: Option<String>,
    pub score: Option<f64>,
    pub grade: Option<String>,
    pub image: Option<String>,
    pub html_url: String,
}

fn map_course(value: &Value) -> Option<CourseCard> {
    let id = value.get("id")?.as_u64()?;
    if value
        .get("access_restricted_by_date")
        .and_then(Value::as_bool)
        == Some(true)
    {
        return None;
    }
    let name = non_empty(str_field(value, "name")).unwrap_or_else(|| format!("Curso {id}"));
    let enrollments = value.get("enrollments").and_then(Value::as_array);
    let enrollment = enrollments.and_then(|list| {
        list.iter()
            .find(|e| e.get("type").and_then(Value::as_str) == Some("student"))
            .or_else(|| list.first())
    });
    let score = enrollment.and_then(|e| {
        f64_field(e, "computed_current_score")
            .or_else(|| f64_field(e, "current_score"))
            .or_else(|| f64_field(e, "computed_final_score"))
    });
    let grade = enrollment.and_then(|e| {
        non_empty(str_field(e, "computed_current_grade"))
            .or_else(|| non_empty(str_field(e, "current_grade")))
            .or_else(|| non_empty(str_field(e, "computed_final_grade")))
    });
    let term = non_empty(
        value
            .get("term")
            .and_then(|t| t.get("name"))
            .and_then(Value::as_str)
            .map(str::to_owned),
    );
    let html_url =
        str_field(value, "html_url").unwrap_or_else(|| format!("{BASE_URL}/courses/{id}"));
    Some(CourseCard {
        id,
        name,
        course_code: non_empty(str_field(value, "course_code")),
        term,
        score,
        grade,
        image: non_empty(str_field(value, "image")),
        html_url,
    })
}

fn map_courses(value: &Value) -> Vec<CourseCard> {
    value
        .as_array()
        .map(|list| list.iter().filter_map(map_course).collect())
        .unwrap_or_default()
}

#[derive(Debug, Serialize)]
pub struct TodoItem {
    pub kind: String,
    pub title: String,
    pub course_id: Option<u64>,
    pub due_at: Option<String>,
    pub points: Option<f64>,
    pub html_url: Option<String>,
}

fn map_todo(value: &Value) -> Option<TodoItem> {
    let kind = str_field(value, "type").unwrap_or_else(|| "actividad".into());
    let source = value
        .get("assignment")
        .or_else(|| value.get("quiz"))
        .or_else(|| value.get("discussion_topic"))
        .unwrap_or(value);
    let title = non_empty(str_field(source, "name"))
        .or_else(|| non_empty(str_field(source, "title")))
        .or_else(|| non_empty(str_field(value, "title")))
        .unwrap_or_else(|| "Actividad pendiente".into());
    let course_id = value
        .get("course_id")
        .and_then(Value::as_u64)
        .or_else(|| source.get("course_id").and_then(Value::as_u64));
    let due_at =
        non_empty(str_field(source, "due_at")).or_else(|| non_empty(str_field(value, "due_at")));
    let points = source.get("points_possible").and_then(Value::as_f64);
    let html_url = non_empty(str_field(value, "html_url"))
        .or_else(|| non_empty(str_field(source, "html_url")));
    Some(TodoItem {
        kind,
        title,
        course_id,
        due_at,
        points,
        html_url,
    })
}

fn map_todo_list(value: &Value) -> Vec<TodoItem> {
    value
        .as_array()
        .map(|list| list.iter().filter_map(map_todo).collect())
        .unwrap_or_default()
}

#[derive(Debug, Serialize)]
pub struct UpcomingEvent {
    pub id: String,
    pub title: String,
    pub start_at: Option<String>,
    pub end_at: Option<String>,
    pub html_url: Option<String>,
    pub context: Option<String>,
    pub kind: Option<String>,
}

fn map_upcoming(value: &Value) -> Option<UpcomingEvent> {
    let id = value.get("id").map(id_string).unwrap_or_default();
    let title = non_empty(str_field(value, "title")).unwrap_or_else(|| "Evento".into());
    Some(UpcomingEvent {
        id,
        title,
        start_at: non_empty(str_field(value, "start_at")),
        end_at: non_empty(str_field(value, "end_at")),
        html_url: non_empty(str_field(value, "html_url")),
        context: non_empty(str_field(value, "context_code")),
        kind: non_empty(str_field(value, "type")),
    })
}

fn map_upcoming_list(value: &Value) -> Vec<UpcomingEvent> {
    value
        .as_array()
        .map(|list| list.iter().filter_map(map_upcoming).collect())
        .unwrap_or_default()
}

#[derive(Debug, Serialize)]
pub struct Dashboard {
    pub profile: CanvasProfile,
    pub courses: Vec<CourseCard>,
    pub todo: Vec<TodoItem>,
    pub upcoming: Vec<UpcomingEvent>,
    pub warnings: Vec<String>,
}

#[tauri::command]
pub async fn canvas_dashboard(app: AppHandle) -> Result<Dashboard, CmdError> {
    let auth = load_auth(&app)?;
    let courses_query: &[(&str, &str)] = &[
        ("enrollment_state", "active"),
        ("include[]", "total_scores"),
        ("per_page", "100"),
    ];
    let todo_query: &[(&str, &str)] = &[("per_page", "50")];
    let upcoming_query: &[(&str, &str)] = &[("per_page", "40")];

    let (profile, courses, todo, upcoming) = tokio::join!(
        get_json(&auth, "/api/v1/users/self/profile", &[]),
        get_json(&auth, "/api/v1/courses", courses_query),
        get_json(&auth, "/api/v1/users/self/todo", todo_query),
        get_json(&auth, "/api/v1/users/self/upcoming_events", upcoming_query),
    );

    let profile = map_profile(&profile?);
    let mut warnings = Vec::new();

    let courses = match courses {
        Ok(value) => map_courses(&value),
        Err(e) if e.code == "unauthorized" => return Err(e),
        Err(e) => {
            warnings.push(format!("No se pudieron cargar los cursos: {}", e.message));
            Vec::new()
        }
    };
    let todo = match todo {
        Ok(value) => map_todo_list(&value),
        Err(e) if e.code == "unauthorized" => return Err(e),
        Err(e) => {
            warnings.push(format!(
                "No se pudieron cargar los pendientes: {}",
                e.message
            ));
            Vec::new()
        }
    };
    let upcoming = match upcoming {
        Ok(value) => map_upcoming_list(&value),
        Err(e) if e.code == "unauthorized" => return Err(e),
        Err(e) => {
            warnings.push(format!("No se pudo cargar el calendario: {}", e.message));
            Vec::new()
        }
    };

    Ok(Dashboard {
        profile,
        courses,
        todo,
        upcoming,
        warnings,
    })
}

#[derive(Debug, Serialize)]
pub struct AssignmentItem {
    pub id: u64,
    pub name: String,
    pub due_at: Option<String>,
    pub points_possible: Option<f64>,
    pub html_url: Option<String>,
    pub submission_state: Option<String>,
    pub grade: Option<String>,
    pub score: Option<f64>,
    pub missing: bool,
    pub late: bool,
    pub excused: bool,
}

fn map_assignments(value: &Value) -> Vec<AssignmentItem> {
    value
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|item| {
                    let id = item.get("id")?.as_u64()?;
                    let name =
                        non_empty(str_field(item, "name")).unwrap_or_else(|| format!("Tarea {id}"));
                    let submission = item.get("submission");
                    let submission_state =
                        submission.and_then(|s| non_empty(str_field(s, "workflow_state")));
                    let grade = submission.and_then(|s| non_empty(str_field(s, "grade")));
                    let score = submission.and_then(|s| f64_field(s, "score"));
                    let flag = |key: &str| {
                        submission.and_then(|s| s.get(key)).and_then(Value::as_bool) == Some(true)
                    };
                    Some(AssignmentItem {
                        id,
                        name,
                        due_at: non_empty(str_field(item, "due_at")),
                        points_possible: item.get("points_possible").and_then(Value::as_f64),
                        html_url: non_empty(str_field(item, "html_url")),
                        submission_state,
                        grade,
                        score,
                        missing: flag("missing"),
                        late: flag("late"),
                        excused: flag("excused"),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

#[derive(Debug, Serialize)]
pub struct ModuleEntry {
    pub id: u64,
    pub title: String,
    pub kind: String,
    pub html_url: Option<String>,
    pub completed: Option<bool>,
    pub indent: u64,
}

#[derive(Debug, Serialize)]
pub struct ModuleItem {
    pub id: u64,
    pub name: String,
    pub position: u64,
    pub items: Vec<ModuleEntry>,
}

fn map_modules(value: &Value) -> Vec<ModuleItem> {
    value
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|module| {
                    let id = module.get("id")?.as_u64()?;
                    let name = non_empty(str_field(module, "name"))
                        .unwrap_or_else(|| format!("Módulo {id}"));
                    let items = module
                        .get("items")
                        .and_then(Value::as_array)
                        .map(|items| {
                            items
                                .iter()
                                .filter_map(|entry| {
                                    let entry_id = entry.get("id")?.as_u64()?;
                                    Some(ModuleEntry {
                                        id: entry_id,
                                        title: non_empty(str_field(entry, "title"))
                                            .unwrap_or_else(|| "Elemento".into()),
                                        kind: str_field(entry, "type")
                                            .unwrap_or_else(|| "Page".into()),
                                        html_url: non_empty(str_field(entry, "html_url")),
                                        completed: entry.get("completed").and_then(Value::as_bool),
                                        indent: entry
                                            .get("indent")
                                            .and_then(Value::as_u64)
                                            .unwrap_or(0),
                                    })
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    Some(ModuleItem {
                        id,
                        name,
                        position: module.get("position").and_then(Value::as_u64).unwrap_or(0),
                        items,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

#[derive(Debug, Serialize)]
pub struct AnnouncementItem {
    pub id: u64,
    pub title: String,
    pub posted_at: Option<String>,
    pub html_url: Option<String>,
    pub excerpt: String,
}

fn strip_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len().min(512));
    let mut in_tag = false;
    let mut last_space = true;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                if !last_space {
                    out.push(' ');
                    last_space = true;
                }
            }
            _ if in_tag => {}
            _ if ch.is_whitespace() => {
                if !last_space {
                    out.push(' ');
                    last_space = true;
                }
            }
            _ => {
                out.push(ch);
                last_space = false;
            }
        }
    }
    let decoded = out
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'");
    let trimmed = decoded.split_whitespace().collect::<Vec<_>>().join(" ");
    if trimmed.chars().count() > 240 {
        let mut short: String = trimmed.chars().take(240).collect();
        short.push('…');
        short
    } else {
        trimmed
    }
}

fn map_announcements(value: &Value) -> Vec<AnnouncementItem> {
    value
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|item| {
                    let id = item.get("id")?.as_u64()?;
                    Some(AnnouncementItem {
                        id,
                        title: non_empty(str_field(item, "title"))
                            .unwrap_or_else(|| "Anuncio".into()),
                        posted_at: non_empty(str_field(item, "posted_at")),
                        html_url: non_empty(str_field(item, "html_url")),
                        excerpt: item
                            .get("message")
                            .and_then(Value::as_str)
                            .map(strip_html)
                            .unwrap_or_default(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

#[derive(Debug, Serialize)]
pub struct CourseDetail {
    pub id: u64,
    pub name: String,
    pub course_code: Option<String>,
    pub term: Option<String>,
    pub html_url: String,
    pub score: Option<f64>,
    pub grade: Option<String>,
    pub assignments: Vec<AssignmentItem>,
    pub modules: Vec<ModuleItem>,
    pub announcements: Vec<AnnouncementItem>,
    pub warnings: Vec<String>,
}

#[tauri::command]
pub async fn canvas_course(app: AppHandle, course_id: u64) -> Result<CourseDetail, CmdError> {
    let auth = load_auth(&app)?;
    let detail_path = format!("/api/v1/courses/{course_id}");
    let assignments_path = format!("/api/v1/courses/{course_id}/assignments");
    let modules_path = format!("/api/v1/courses/{course_id}/modules");
    let context_code = format!("course_{course_id}");
    let detail_query: &[(&str, &str)] = &[("include[]", "term"), ("include[]", "total_scores")];
    let assignments_query: &[(&str, &str)] = &[
        ("per_page", "100"),
        ("order_by", "due_at"),
        ("include[]", "submission"),
    ];
    let modules_query: &[(&str, &str)] = &[("include[]", "items"), ("per_page", "100")];
    let announcements_query: &[(&str, &str)] = &[
        ("context_codes[]", context_code.as_str()),
        ("per_page", "20"),
    ];

    let (detail, assignments, modules, announcements) = tokio::join!(
        get_json(&auth, &detail_path, detail_query),
        get_json(&auth, &assignments_path, assignments_query),
        get_json(&auth, &modules_path, modules_query),
        get_json(&auth, "/api/v1/announcements", announcements_query),
    );

    let detail = detail?;
    let mut warnings = Vec::new();
    let assignments = match assignments {
        Ok(value) => map_assignments(&value),
        Err(e) if e.code == "unauthorized" => return Err(e),
        Err(e) => {
            warnings.push(format!("No se pudieron cargar las tareas: {}", e.message));
            Vec::new()
        }
    };
    let modules = match modules {
        Ok(value) => map_modules(&value),
        Err(e) if e.code == "unauthorized" => return Err(e),
        Err(e) => {
            warnings.push(format!("No se pudieron cargar los módulos: {}", e.message));
            Vec::new()
        }
    };
    let announcements = match announcements {
        Ok(value) => map_announcements(&value),
        Err(e) if e.code == "unauthorized" => return Err(e),
        Err(e) => {
            warnings.push(format!("No se pudieron cargar los anuncios: {}", e.message));
            Vec::new()
        }
    };

    let id = detail
        .get("id")
        .and_then(Value::as_u64)
        .unwrap_or(course_id);
    let name =
        non_empty(str_field(&detail, "name")).unwrap_or_else(|| format!("Curso {course_id}"));
    let course_code = non_empty(str_field(&detail, "course_code"));
    let term = non_empty(
        detail
            .get("term")
            .and_then(|t| t.get("name"))
            .and_then(Value::as_str)
            .map(str::to_owned),
    );
    let enrollments = detail.get("enrollments").and_then(Value::as_array);
    let enrollment = enrollments.and_then(|list| {
        list.iter()
            .find(|e| e.get("type").and_then(Value::as_str) == Some("student"))
            .or_else(|| list.first())
    });
    let score = enrollment.and_then(|e| {
        f64_field(e, "computed_current_score")
            .or_else(|| f64_field(e, "current_score"))
            .or_else(|| f64_field(e, "computed_final_score"))
    });
    let grade = enrollment.and_then(|e| {
        non_empty(str_field(e, "computed_current_grade"))
            .or_else(|| non_empty(str_field(e, "current_grade")))
            .or_else(|| non_empty(str_field(e, "computed_final_grade")))
    });
    let html_url = non_empty(str_field(&detail, "html_url"))
        .unwrap_or_else(|| format!("{BASE_URL}/courses/{course_id}"));

    Ok(CourseDetail {
        id,
        name,
        course_code,
        term,
        html_url,
        score,
        grade,
        assignments,
        modules,
        announcements,
        warnings,
    })
}

#[tauri::command]
pub async fn canvas_login_with_credentials(
    app: AppHandle,
    login_id: String,
    password: String,
) -> Result<CanvasProfile, CmdError> {
    let login_id = normalize_canvas_login_id(&login_id)?;
    if password.is_empty() || password.len() > 128 || password.chars().any(|c| c.is_control()) {
        return Err(CmdError::new(
            "bad_request",
            "Escribe tu contraseña de Canvas. No se guarda en la app.",
        ));
    }
    let mut password = password;
    let mut script = canvas_login_script(&login_id, &password);
    password.zeroize();

    let target = LOGIN_URL
        .parse::<tauri::Url>()
        .map_err(|_| CmdError::internal("URL de Canvas inválida."))?;
    let window = match app.get_webview_window(LOGIN_WINDOW_LABEL) {
        Some(window) => {
            let _ = window.eval(
                "try { sessionStorage.removeItem('unitec_hub_canvas_login_sent'); } catch (e) {}",
            );
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
            window
        }
        None => {
            #[allow(unused_mut)]
            let mut builder =
                WebviewWindowBuilder::new(&app, LOGIN_WINDOW_LABEL, WebviewUrl::External(target))
                    .title("Iniciar sesión · Canvas");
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
                    format!("No se pudo abrir la ventana de inicio de sesión de Canvas: {e}"),
                )
            })?
        }
    };

    let canvas_url = "https://unitechonduras.instructure.com/"
        .parse::<tauri::Url>()
        .map_err(|_| CmdError::internal("URL de Canvas inválida."))?;
    let mut result: Result<CanvasProfile, CmdError> = Err(CmdError::new(
        "login_timeout",
        "No se pudo completar el inicio de sesión en Canvas. Revisa tu correo electrónico (o usuario) y contraseña, o completa la verificación en la ventana que se abrió.",
    ));
    for attempt in 0..25 {
        let _ = window.eval(&script);
        if let Ok(cookies) = window.cookies_for_url(canvas_url.clone()) {
            let stored: Vec<CookiePair> = cookies
                .iter()
                .map(|cookie| CookiePair {
                    name: cookie.name().to_string(),
                    value: cookie.value().to_string(),
                })
                .collect();
            if let Some(session) = stored_session_from_cookie_values(&stored) {
                let auth = CanvasAuth::Session(session.clone());
                if let Ok(profile) = get_json(&auth, "/api/v1/users/self/profile", &[]).await {
                    match serde_json::to_string(&session) {
                        Ok(raw) => {
                            match secrets::save_secret(&app, secrets::CANVAS_SESSION, &raw) {
                                Ok(()) => {
                                    secrets::delete_secret(&app, secrets::CANVAS_TOKEN);
                                    result = Ok(map_profile(&profile));
                                    break;
                                }
                                Err(error) => {
                                    result = Err(error);
                                    break;
                                }
                            }
                        }
                        Err(error) => {
                            result = Err(CmdError::internal(format!(
                                "No se pudo guardar la sesión de Canvas: {error}"
                            )));
                            break;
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
pub async fn canvas_import_session(app: AppHandle) -> Result<CanvasProfile, CmdError> {
    let canvas_url = "https://unitechonduras.instructure.com/"
        .parse::<tauri::Url>()
        .map_err(|_| CmdError::internal("URL de Canvas inválida."))?;
    for label in ["svc-canvas", LOGIN_WINDOW_LABEL] {
        let Some(window) = app.get_webview_window(label) else {
            continue;
        };
        let Ok(cookies) = window.cookies_for_url(canvas_url.clone()) else {
            continue;
        };
        let stored: Vec<CookiePair> = cookies
            .iter()
            .map(|cookie| CookiePair {
                name: cookie.name().to_string(),
                value: cookie.value().to_string(),
            })
            .collect();
        let Some(session) = stored_session_from_cookie_values(&stored) else {
            continue;
        };
        let auth = CanvasAuth::Session(session.clone());
        if let Ok(profile) = get_json(&auth, "/api/v1/users/self/profile", &[]).await {
            let raw = serde_json::to_string(&session).map_err(|error| {
                CmdError::internal(format!("No se pudo guardar la sesión de Canvas: {error}"))
            })?;
            secrets::save_secret(&app, secrets::CANVAS_SESSION, &raw)?;
            secrets::delete_secret(&app, secrets::CANVAS_TOKEN);
            return Ok(map_profile(&profile));
        }
    }
    Err(CmdError::new(
        "no_session",
        "No encontramos una sesión iniciada de Canvas en sus ventanas. Abre Canvas, inicia sesión allí y vuelve a intentar.",
    ))
}

#[tauri::command]
pub async fn canvas_save_token(app: AppHandle, token: String) -> Result<CanvasProfile, CmdError> {
    let token = token.trim().to_string();
    if token.is_empty()
        || token.len() > 512
        || token.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(CmdError::new(
            "bad_request",
            "El token no tiene el formato esperado. Cópialo completo desde Canvas.",
        ));
    }
    let auth = CanvasAuth::Token(token.clone());
    let profile = get_json(&auth, "/api/v1/users/self/profile", &[]).await?;
    let profile = map_profile(&profile);
    secrets::save_secret(&app, secrets::CANVAS_TOKEN, &token)?;
    secrets::delete_secret(&app, secrets::CANVAS_SESSION);
    Ok(profile)
}

#[tauri::command]
pub async fn canvas_logout(app: AppHandle) -> Result<(), CmdError> {
    secrets::delete_secret(&app, secrets::CANVAS_TOKEN);
    secrets::delete_secret(&app, secrets::CANVAS_SESSION);
    clear_canvas_webview_cookies(&app);
    Ok(())
}

#[tauri::command]
pub async fn canvas_get(
    app: AppHandle,
    path: String,
    query: Option<Vec<(String, String)>>,
) -> Result<Value, CmdError> {
    let auth = load_auth(&app)?;
    let pairs: Vec<(&str, &str)> = query
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .map(|(key, value)| (key.as_str(), value.as_str()))
        .collect();
    get_json(&auth, &path, &pairs).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn api_paths_are_restricted() {
        assert!(valid_api_path("/api/v1/courses"));
        assert!(!valid_api_path("/api/v1/../login"));
        assert!(!valid_api_path("/api/v1/courses?x=1"));
        assert!(!valid_api_path("https://evil.example/api/v1/courses"));
        assert!(!valid_api_path("/login/oauth2"));
    }

    #[test]
    fn strip_html_removes_tags_and_entities() {
        let text = strip_html("<p>Hola <strong>manada</strong>&nbsp;jaguar</p>");
        assert_eq!(text, "Hola manada jaguar");
    }

    #[test]
    fn session_cookie_header_joins_pairs() {
        let session = StoredCanvasSession {
            cookies: vec![
                CookiePair {
                    name: "canvas_session".into(),
                    value: "abc".into(),
                },
                CookiePair {
                    name: "_csrf_token".into(),
                    value: "tok".into(),
                },
            ],
            csrf: Some("tok".into()),
        };
        assert_eq!(
            session_cookie_header(&session),
            "canvas_session=abc; _csrf_token=tok"
        );
    }

    #[test]
    fn normalizes_canvas_login_ids() {
        assert_eq!(normalize_canvas_login_id(" 20231234 ").unwrap(), "20231234");
        assert!(normalize_canvas_login_id("").is_err());
        assert!(normalize_canvas_login_id("con espacio").is_err());
    }

    #[test]
    fn canvas_login_script_escapes_password() {
        let script = canvas_login_script("20231234", "p\"a\\ss");
        assert!(script.contains("pseudonym_session_unique_id"));
        assert!(script.contains("pseudonym_session_password"));
        assert!(script.contains("p\\\"a\\\\ss"));
    }

    #[test]
    fn maps_course_with_student_score() {
        let value = json!({
            "id": 42,
            "name": "Cálculo I",
            "course_code": "MAT101",
            "term": { "name": "2026-1" },
            "html_url": "https://unitechonduras.instructure.com/courses/42",
            "enrollments": [
                { "type": "teacher", "computed_current_score": 99.0 },
                { "type": "student", "computed_current_score": 87.5, "computed_current_grade": "B+" }
            ]
        });
        let course = map_course(&value).expect("curso");
        assert_eq!(course.id, 42);
        assert_eq!(course.score, Some(87.5));
        assert_eq!(course.grade.as_deref(), Some("B+"));
        assert_eq!(course.term.as_deref(), Some("2026-1"));
    }

    #[test]
    fn restricted_courses_are_hidden() {
        let value = json!({ "id": 7, "name": "Oculto", "access_restricted_by_date": true });
        assert!(map_course(&value).is_none());
    }

    #[test]
    fn maps_upcoming_events() {
        let value = json!([{ "id": "abc", "title": "Examen", "start_at": "2026-01-01T10:00:00Z" }]);
        let events = map_upcoming_list(&value);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].title, "Examen");
        assert_eq!(events[0].start_at.as_deref(), Some("2026-01-01T10:00:00Z"));
    }
}
