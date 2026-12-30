mod canvas;
mod error;
mod exports;
mod portal;
mod registro;
mod secrets;
mod services;

use serde::Serialize;
use tauri::AppHandle;

#[derive(Serialize)]
struct HubState {
    version: &'static str,
    services: Vec<services::ServiceInfo>,
    canvas: secrets::TokenState,
    portal: secrets::TokenState,
    registro: secrets::TokenState,
}

#[tauri::command]
fn hub_state(app: AppHandle) -> HubState {
    HubState {
        version: env!("CARGO_PKG_VERSION"),
        services: services::catalog(),
        canvas: canvas::auth_state(&app),
        portal: secrets::secret_state(&app, secrets::PORTAL_SESSION),
        registro: secrets::secret_state(&app, secrets::REGISTRO_SESSION),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            hub_state,
            services::open_service,
            services::open_canvas_url,
            canvas::canvas_login_with_credentials,
            canvas::canvas_import_session,
            canvas::canvas_save_token,
            canvas::canvas_logout,
            canvas::canvas_dashboard,
            canvas::canvas_course,
            canvas::canvas_get,
            portal::portal_login_with_credentials,
            portal::portal_save_session,
            portal::portal_panel,
            portal::portal_import_session,
            portal::portal_forget,
            portal::portal_logout,
            portal::portal_open_app,
            portal::portal_open_web,
            portal::portal_open_profile,
            portal::portal_download,
            portal::open_external,
            registro::registro_login_with_credentials,
            registro::registro_panel,
            registro::registro_import_session,
            registro::registro_forget,
            registro::registro_logout,
            registro::registro_open_route,
            registro::registro_page,
            exports::export_csv,
            exports::export_pdf,
        ])
        .run(tauri::generate_context!())
        .expect("error al iniciar UNITEC Hub");
}
