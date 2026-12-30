# UNITEC Hub

Cliente personal para estudiantes de UNITEC y CEUTEC, hecho en Rust con Tauri 2. Reúne en una sola aplicación de escritorio y móvil:

- **Inicio**: saludo, próxima entrega de Canvas y accesos a servicios.
- **Portal UNITEC**: aplicaciones del portal (Asistencia Jaguar, Correo O365, Registro), Mi perfil, reglamentos, recursos descargables y sitio web, usando tu propia sesión del Portal.
- **Canvas**: vista nativa con la API oficial (cursos activos, notas, pendientes, fechas, tareas, módulos y anuncios) más acceso a la ventana web de Canvas.
- **Registro**: se abre en una ventana de la app; si conectaste el Portal, hereda el acceso de tu sesión.

> Es un proyecto personal no oficial. No está afiliado a UNITEC, CEUTEC ni Instructure.

## Fases

1. **Fase 1**: shell nativo multiplataforma + Portal UNITEC integrado (panel, aplicaciones con SSO, perfil, reglamentos, recursos y descargas).
2. **Fase 2**: Canvas nativo mediante su API REST oficial (requiere un token personal de Canvas) + ventana web.
3. **Fase 3**: Registro integrado con su API oficial: inicio de sesión con cuenta, contraseña y campus, menú completo de 32 opciones, vistas nativas para estado de cuenta, detalle de costos, historial, información académica, clases por cursar, vinculación, distinciones y requisitos de graduación, más ventana web autenticada para las páginas transaccionales (matrícula, adición, cancelación, arreglo de pago, etc.).

## GitHub y releases automáticas

Repositorio: <https://github.com/Jomelgar/Unitec-Hub> · Releases: <https://github.com/Jomelgar/Unitec-Hub/releases>

- **CI** (`.github/workflows/ci.yml`): en cada push a `main`/`master`, pull request o ejecución manual revisa la sintaxis de `ui/app.js`, el formato Rust, ejecuta las pruebas unitarias y compila con `cargo`.
- **Release** (`.github/workflows/release.yml`): se dispara cuando CI termina bien en `main`/`master`, al empujar un tag `vX.Y.Z` o manualmente. Prepara versión/tag, compila y empaqueta en paralelo y publica los archivos en **GitHub Releases**:
  - Linux: `.deb`, `.rpm` y `.AppImage` (x64).
  - Windows: instalador NSIS `.exe` y `.msi` (x64).
  - macOS: `.dmg` universal (Apple Silicon + Intel) y `.zip` de la `.app`; firma ad-hoc, sin notarización.
  - Android: APK **debug** arm64 firmado con la clave debug (instalable; se compila sin símbolos de depuración para reducir el tamaño). Para una APK release firmada hay que configurar un keystore en el workflow.
- En pushes a `main` se crea un tag de compilación `v<version>-build.<numero>`; para una versión estable se empuja un tag `vX.Y.Z` que debe coincidir con `version` en `src-tauri/tauri.conf.json` y `src-tauri/Cargo.toml`.
- Los builds de escritorio no llevan firma de código de Windows/macOS ni notarización; el APK de Android es de depuración.

## Requisitos

- Rust 1.92 o superior.
- Linux: `webkit2gtk-4.1`, `gtk3`, `libsoup3` y `dbus-1` (para el llavero del sistema).
- Node no es necesario: la interfaz es HTML, CSS y JavaScript sin build.
- Para empaquetar o compilar a móvil: `cargo install tauri-cli --version "^2"` y los SDK de Android/iOS.

## Desarrollo

```bash
cd src-tauri
cargo run
```

Pruebas:

```bash
cargo test --lib
```

Pruebas en vivo (no se guardan credenciales ni sesiones en el repositorio):

```bash
PORTAL_SESSION_ID="<valor de ASP.NET_SessionId>" cargo test --lib live_portal_panel -- --ignored --nocapture

REGISTRO_ACCOUNT="<cuenta>" REGISTRO_PASSWORD="<contraseña>" REGISTRO_CAMPUS="2" \
  cargo test --lib live_registro_flow -- --ignored --nocapture
```

## Conectar el Portal

Tres formas, desde la pestaña **Portal** o desde **Ajustes**:

1. **Usuario y contraseña**: escribe tu usuario del Portal (sin `@unitec.edu`) y tu contraseña. La app abre la página oficial de inicio de sesión, completa el formulario y captura la sesión automáticamente. Si el Portal pide una verificación adicional, se completa en esa ventana. La contraseña nunca se guarda ni se registra.
2. **Ventana del Portal**: pulsa *Abrir Portal*, inicia sesión en la ventana oficial y luego pulsa *Usar la sesión de esa ventana*. La app lee la cookie `ASP.NET_SessionId` de esa ventana.
3. **sessionID manual**: pega el valor de la cookie `ASP.NET_SessionId` del Portal.

La sesión se guarda en el llavero del sistema operativo (Keychain en macOS, Credential Manager en Windows, Secret Service en Linux). Si no hay llavero disponible, se guarda en un archivo privado dentro de la carpeta de datos de la app. Solo se envía a `portal.unitec.edu`.

Con el `sessionID` y los campos que el propio portal entrega en su página, la app configura la cookie `accesoComunidadUTC` para que Asistencia Jaguar, Correo O365 y Registro abran con tu acceso, igual que lo hace el portal original.

## Conectar Registro

Registro usa su propia sesión (independiente del Portal). En la pestaña **Registro**:

1. **Cuenta y contraseña**: escribe tu número de cuenta, contraseña y elige el campus (Unitec San Pedro Sula es `2`). La app inicia sesión contra la API oficial, guarda solo las cookies de sesión resultantes y **no** guarda la contraseña.
2. **Desde la ventana de Registro**: pulsa *Abrir Registro web*, inicia sesión allí y usa *Usar la sesión de esa ventana*.

Con la sesión conectada, la app llama a la API de Registro con el encabezado `X-XSRF-TOKEN` que la propia API entrega. Las opciones del menú se muestran tal como las devuelve Registro; las que tienen vista nativa se abren dentro de la app y el resto se abren en una ventana de Registro autenticada con esa misma sesión.

Las vistas nativas de Registro (Historial Académico, Estado de Cuenta, Detalle de Costos, Información Académica, Clases por Cursar, Requisitos de Vinculación, Distinciones Académicas y Requisitos de Graduación) tienen botones **Descargar PDF** y **Descargar CSV**. Los archivos se guardan en la carpeta de Descargas del sistema; el CSV usa `;` como separador para abrirse directo en Excel y el PDF incluye encabezado, resumen y detalle.

## Conectar Canvas

Dos formas:

1. **Correo y contraseña**: Canvas pide tu correo electrónico (o usuario) y tu contraseña. La app completa el formulario oficial de Canvas (`unitechonduras.instructure.com/login/canvas`), captura la sesión y la usa con la API de Canvas. Si ya conectaste el Portal, sugiere el correo institucional del Portal. Si Canvas pide una verificación adicional, se completa en la ventana que se abre. La contraseña nunca se guarda.
2. **Token personal**: crea uno en Canvas (Cuenta → Configuración → Tokens de acceso personal; Account → Settings → New Access Token) y pégalo en la pestaña Canvas o en Ajustes.

La sesión o el token solo se envían a `unitechonduras.instructure.com` desde el backend Rust; la interfaz nunca los vuelve a leer. Si Canvas rechazara el uso de la sesión web para la API, la app lo indicará y podrás usar el token personal o la ventana web de Canvas.

> **Estado de Canvas:** la integración con `unitechonduras.instructure.com` está implementada (login automático por correo/contraseña, captura de sesión, API y ventana web), pero **todavía no se ha podido probar en vivo** con credenciales reales; queda pendiente validar el inicio de sesión y las consultas autenticadas contra esa instancia.

## Estructura

```text
unitec-hub/
├── ui/                     # interfaz local (HTML/CSS/JS, fuentes OFL)
└── src-tauri/
    ├── src/lib.rs          # registro de comandos y plugin opener
    ├── src/canvas.rs       # API de Canvas, mapeo de datos y comandos
    ├── src/portal.rs       # sesión del Portal, parseo del panel, SSO, recursos
    ├── src/registro.rs     # API de Registro: login, menú, páginas y ventana web
    ├── src/secrets.rs      # llavero del sistema + archivo privado
    ├── src/services.rs     # catálogo de servicios y ventanas
    ├── tauri.conf.json
    └── capabilities/default.json
```

## Móvil (Android / iOS)

El proyecto ya usa la estructura de Tauri 2 móvil (`src-tauri/src/lib.rs` con `mobile_entry_point` y crate `staticlib/cdylib`).

```bash
cargo tauri android init
cargo tauri android dev

# Solo en macOS:
cargo tauri ios init
cargo tauri ios dev
```

Notas para móvil:

- En Android/iOS no hay llavero de escritorio: las sesiones y tokens se guardan en un archivo privado del sandbox de la app.
- En teléfonos las ventanas de servicios se apilan o reemplazan la vista actual; usa el botón Atrás del sistema para volver.
- Algunos sitios de terceros (Office 365) pueden exigir su propio inicio de sesión dentro de la ventana.

## Seguridad y privacidad

- No hay telemetría ni servidores propios.
- Las páginas remotas de Portal/Canvas/Registro no tienen acceso al IPC de la app: solo la interfaz local (ventana `main`) puede invocar los comandos.
- Las URL que se abren desde comandos están restringidas a hosts oficiales (`*.unitec.edu`, `unitechonduras.instructure.com`, dominios de Microsoft 365, `unitec.edu`, `ceutec.hn`).
- Las contraseñas que escribes para el inicio de sesión de Portal, Canvas o Registro se usan en memoria durante ese intento, se envían únicamente al servicio oficial correspondiente y se limpian al terminar. No se guardan en disco ni en el llavero, ni se escriben en registros. En Portal y Canvas el formulario oficial se completa dentro de una ventana de la app; en Registro el inicio de sesión se hace directamente contra su API oficial.
- Un `sessionID` del Portal equivale a una contraseña temporal de tu sesión: no lo compartas ni lo subas al repositorio. Si se expone, cierra sesión en el Portal para invalidarlo.
