const { invoke } = window.__TAURI__.core;

const NAV = [
  { id: "inicio", label: "Inicio", icon: "i-home", href: "#/inicio" },
  { id: "canvas", label: "Canvas", icon: "i-canvas", href: "#/canvas" },
  { id: "portal", label: "Portal", icon: "i-portal", href: "#/portal" },
  { id: "registro", label: "Registro", icon: "i-registro", href: "#/registro" },
  { id: "ajustes", label: "Ajustes", icon: "i-settings", href: "#/ajustes" },
];

const FALLBACK_SERVICES = [
  {
    key: "portal",
    title: "Portal UNITEC",
    description: "Aplicaciones, perfil, reglamentos y recursos del Portal, dentro de la app.",
    url: "https://portal.unitec.edu/panelPrincipal.aspx?accion=validarLocal",
  },
  {
    key: "canvas",
    title: "Canvas",
    description: "Cursos, tareas, módulos y anuncios. Vista nativa y acceso web.",
    url: "https://unitechonduras.instructure.com/",
  },
  {
    key: "registro",
    title: "Registro",
    description: "Servicios financieros, matrícula, información académica y gestión de graduación, dentro de la app.",
    url: "https://registro.unitec.edu/",
  },
];

const CAMPUSES = [
  ["2", "Unitec San Pedro Sula"],
  ["1", "Unitec Tegucigalpa"],
  ["5", "Universidad Virtual"],
  ["6", "Ceutec San Pedro Sula"],
  ["3", "Ceutec Tegucigalpa"],
  ["4", "Ceutec La Ceiba"],
  ["1.1", "Unitec Teledocencia"],
  ["3.1", "Ceutec Teledocencia"],
];

const REGISTRO_NATIVE_PAGES = {
  EstadoCuenta: { key: "estado_cuenta", title: "Estado de Cuenta" },
  DetalleCostos: { key: "detalle_costos", title: "Detalle de Costos" },
  HistorialAcademico: { key: "historial", title: "Historial Académico" },
  InformacionAcademica: { key: "info_academica", title: "Información Académica" },
  ClasesPorCursar: { key: "clases_por_cursar", title: "Clases por Cursar" },
  RequisitosVinculacion: { key: "vinculacion", title: "Requisitos de Vinculación" },
  DistincionesAcademicas: { key: "distinciones", title: "Distinciones Académicas" },
  RequisitosDeGraduacion: { key: "requisitos_graduacion", title: "Requisitos de Graduación" },
};

const REGISTRO_PAGE_ROUTES = Object.fromEntries(
  Object.values(REGISTRO_NATIVE_PAGES).map((page) => [page.key, { route: Object.keys(REGISTRO_NATIVE_PAGES).find((route) => REGISTRO_NATIVE_PAGES[route].key === page.key), title: page.title }])
);

const state = {
  hub: null,
  route: { name: "inicio" },
  dashboard: null,
  dashboardError: null,
  dashboardLoading: false,
  courses: new Map(),
  tokenDraft: "",
  tokenError: null,
  savingToken: false,
  canvasLoginId: "",
  canvasLoginPass: "",
  canvasLoginError: null,
  canvasLoggingIn: false,
  portal: null,
  portalError: null,
  portalLoading: false,
  portalSessionDraft: "",
  portalSessionError: null,
  portalSaving: false,
  portalImporting: false,
  portalLoginUser: "",
  portalLoginPass: "",
  portalLoginError: null,
  portalLoggingIn: false,
  registro: null,
  registroError: null,
  registroLoading: false,
  registroPages: new Map(),
  registroLoginAccount: "",
  registroLoginPass: "",
  registroLoginCampus: "2",
  registroLoginError: null,
  registroLoggingIn: false,
  registroImporting: false,
};

const dateFmtFull = new Intl.DateTimeFormat("es-HN", {
  weekday: "long",
  day: "numeric",
  month: "long",
});
const dateFmtShort = new Intl.DateTimeFormat("es-HN", { day: "numeric", month: "short" });
const dateFmtDateTime = new Intl.DateTimeFormat("es-HN", {
  day: "numeric",
  month: "short",
  hour: "numeric",
  minute: "2-digit",
});
const relativeFmt = new Intl.RelativeTimeFormat("es", { numeric: "auto" });

function h(tag, attrs = {}, ...children) {
  const node = document.createElement(tag);
  for (const [key, value] of Object.entries(attrs || {})) {
    if (value === null || value === undefined || value === false) continue;
    if (key === "class") {
      node.className = value;
    } else if (key === "html") {
      node.innerHTML = value;
    } else if (key === "dataset") {
      Object.assign(node.dataset, value);
    } else if (key.startsWith("on") && typeof value === "function") {
      node.addEventListener(key.slice(2).toLowerCase(), value);
    } else if (key === "disabled") {
      node.disabled = Boolean(value);
    } else {
      node.setAttribute(key, value === true ? "" : String(value));
    }
  }
  appendChildren(node, children);
  return node;
}

function appendChildren(parent, children) {
  for (const child of children.flat()) {
    if (child === null || child === undefined || child === false) continue;
    parent.append(child instanceof Node ? child : document.createTextNode(String(child)));
  }
}

function svgIcon(id, className = "icon") {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("class", className);
  svg.setAttribute("aria-hidden", "true");
  const use = document.createElementNS("http://www.w3.org/2000/svg", "use");
  use.setAttribute("href", `#${id}`);
  svg.append(use);
  return svg;
}

function parseDate(value) {
  if (!value) return null;
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? null : date;
}

function formatDue(value) {
  const date = parseDate(value);
  return date ? dateFmtDateTime.format(date) : "Sin fecha";
}

function relativeDue(value) {
  const date = parseDate(value);
  if (!date) return "";
  const diffMs = date.getTime() - Date.now();
  const diffMin = Math.round(diffMs / 60000);
  let text;
  if (Math.abs(diffMin) < 60) {
    text = relativeFmt.format(diffMin, "minute");
  } else if (Math.abs(diffMin) < 1440) {
    text = relativeFmt.format(Math.round(diffMin / 60), "hour");
  } else if (Math.abs(diffMin) < 1440 * 14) {
    text = relativeFmt.format(Math.round(diffMin / 1440), "day");
  } else {
    return dateFmtShort.format(date);
  }
  return diffMs < 0 ? `Venció ${text}` : `Vence ${text}`;
}

function formatNumber(value) {
  if (value === null || value === undefined || Number.isNaN(Number(value))) return "";
  return Number(value).toLocaleString("es-HN", { maximumFractionDigits: 1 });
}

function formatScore(score) {
  const number = Number(score);
  if (!Number.isFinite(number)) return "";
  return Number.isInteger(number) ? String(number) : number.toFixed(1);
}

function capitalize(text) {
  return text ? text.charAt(0).toUpperCase() + text.slice(1) : "";
}

function initials(name) {
  return (
    String(name || "")
      .trim()
      .split(/\s+/)
      .slice(0, 2)
      .map((part) => part.charAt(0).toUpperCase())
      .join("") || "C"
  );
}

function firstName(name) {
  return String(name || "").trim().split(/\s+/)[0] || "";
}

function greetingForNow() {
  const hour = new Date().getHours();
  if (hour < 12) return "Buenos días";
  if (hour < 18) return "Buenas tardes";
  return "Buenas noches";
}

function kindLabel(kind) {
  const map = {
    assignment: "Tarea",
    quiz: "Cuestionario",
    discussion_topic: "Foro",
    submission: "Entrega",
    event: "Evento",
    calendar_event: "Evento",
    page: "Página",
    file: "Archivo",
  };
  return map[String(kind || "").toLowerCase()] || (kind ? String(kind) : "");
}

function errorText(error) {
  if (!error) return "Ocurrió un error inesperado.";
  if (typeof error === "string") return error;
  return error.message || String(error);
}

function hubServices() {
  return state.hub?.services?.length ? state.hub.services : FALLBACK_SERVICES;
}

function hasToken() {
  return Boolean(state.hub?.canvas?.has_token);
}

function hasPortal() {
  return Boolean(state.hub?.portal?.has_token);
}

function hasRegistro() {
  return Boolean(state.hub?.registro?.has_token);
}

async function refreshHub() {
  try {
    state.hub = await invoke("hub_state");
  } catch (error) {
    console.error("No se pudo leer el estado de la app", error);
  }
}

function parseRoute() {
  const raw = location.hash.replace(/^#\/?/, "") || "inicio";
  const parts = raw.split("/").filter(Boolean);
  if (parts[0] === "canvas" && parts[1] === "curso" && parts[2]) {
    return { name: "course", courseId: Number(parts[2]) };
  }
  if (parts[0] === "canvas") return { name: "canvas" };
  if (parts[0] === "portal") return { name: "portal" };
  if (parts[0] === "registro" && parts[1] === "pagina" && parts[2]) {
    return { name: "registroPage", page: decodeURIComponent(parts[2]) };
  }
  if (parts[0] === "registro") return { name: "registro" };
  if (parts[0] === "ajustes") return { name: "ajustes" };
  return { name: "inicio" };
}

function navigate(hash) {
  if (location.hash === hash) {
    onRouteChange();
  } else {
    location.hash = hash;
  }
}

function renderNav() {
  const section = state.route.name === "course" ? "canvas" : state.route.name;
  const rail = document.getElementById("rail-nav");
  const tabs = document.getElementById("tabbar");
  rail.replaceChildren(...NAV.map((item) => navNode(item, section, "nav-item")));
  tabs.replaceChildren(...NAV.map((item) => navNode(item, section, "tab-item")));
}

function navNode(item, section, className) {
  if (item.service) {
    return h(
      "button",
      {
        class: className,
        type: "button",
        title: `Abrir ${item.label} en otra ventana`,
        onClick: () => openService(item.service),
      },
      svgIcon(item.icon),
      h("span", {}, item.label)
    );
  }
  const active = section === item.id;
  return h(
    "a",
    {
      class: `${className}${active ? " is-active" : ""}`,
      href: item.href,
      "aria-current": active ? "page" : null,
    },
    svgIcon(item.icon),
    h("span", {}, item.label)
  );
}

function render() {
  renderNav();
  const view = document.getElementById("view");
  let content;
  let title = "UNITEC Hub";
  switch (state.route.name) {
    case "canvas":
      content = viewCanvas();
      title = "Canvas · UNITEC Hub";
      break;
    case "course":
      content = viewCourse(state.route.courseId);
      title = "Curso · UNITEC Hub";
      break;
    case "portal":
      content = viewPortal();
      title = "Portal · UNITEC Hub";
      break;
    case "registro":
      content = viewRegistro();
      title = "Registro · UNITEC Hub";
      break;
    case "registroPage":
      content = viewRegistroPage(state.route.page);
      title = "Registro · UNITEC Hub";
      break;
    case "ajustes":
      content = viewAjustes();
      title = "Ajustes · UNITEC Hub";
      break;
    default:
      content = viewInicio();
      title = "Inicio · UNITEC Hub";
  }
  view.replaceChildren(content);
  document.title = title;
}

function onRouteChange() {
  state.route = parseRoute();
  render();
  ensureDataForRoute();
  const view = document.getElementById("view");
  view.focus({ preventScroll: true });
  window.scrollTo({ top: 0, behavior: "auto" });
}

async function openService(key) {
  try {
    const opened = await invoke("open_service", { service: key });
    showToast(
      opened.reused
        ? `${opened.title} ya estaba abierto.`
        : `${opened.title} se abrió en una ventana aparte.`
    );
  } catch (error) {
    showToast(errorText(error), "error");
  }
}

async function openCanvasUrl(url) {
  if (!url) {
    openService("canvas");
    return;
  }
  try {
    await invoke("open_canvas_url", { url });
  } catch (error) {
    showToast(errorText(error), "error");
  }
}

async function openPortalWeb() {
  try {
    await invoke("portal_open_web");
    showToast("Portal abierto en su ventana. Ahí puedes iniciar sesión.");
  } catch (error) {
    showToast(errorText(error), "error");
  }
}

async function openPortalProfile() {
  try {
    await invoke("portal_open_profile");
    showToast("Mi perfil abierto en una ventana de la app.");
  } catch (error) {
    if (error?.code === "unauthorized" || error?.code === "no_session") {
      await handlePortalAuthLoss(error);
      return;
    }
    showToast(errorText(error), "error");
  }
}

async function openExternal(url) {
  try {
    await invoke("open_external", { url });
    showToast("Se abrió en tu navegador predeterminado.");
  } catch (error) {
    showToast(errorText(error), "error");
  }
}

async function openPortalApp(app) {
  try {
    await invoke("portal_open_app", {
      url: app.url,
      account: app.account || "",
      reference: app.reference || "",
      title: app.title,
    });
    showToast(`${app.title} abierto con tu sesión.`);
  } catch (error) {
    if (error?.code === "unauthorized" || error?.code === "no_session") {
      await handlePortalAuthLoss(error);
      return;
    }
    showToast(errorText(error), "error");
  }
}

async function downloadResource(url) {
  try {
    const file = await invoke("portal_download", { url });
    showToast(`Descargado en ${file.path}`);
  } catch (error) {
    if (error?.code === "unauthorized") {
      await handlePortalAuthLoss(error);
      return;
    }
    showToast(errorText(error), "error");
  }
}

function serviceAction(key) {
  if (key === "portal") {
    navigate("#/portal");
  } else if (key === "canvas") {
    navigate("#/canvas");
  } else if (key === "registro") {
    navigate("#/registro");
  } else {
    openService(key);
  }
}

let toastTimer;
function showToast(message, tone = "ok") {
  const toast = document.getElementById("toast");
  toast.textContent = message;
  toast.className = `toast${tone === "error" ? " is-error" : ""}`;
  toast.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => {
    toast.hidden = true;
  }, 3600);
}

function ensureDataForRoute() {
  if (state.route.name === "registro") {
    if (hasRegistro() && !state.registro && !state.registroLoading && !state.registroError) {
      loadRegistroPanel();
    }
    return;
  }
  if (state.route.name === "registroPage") {
    if (hasRegistro()) {
      const entry = state.registroPages.get(state.route.page);
      if (!entry || entry.status === "error") {
        loadRegistroPage(state.route.page);
      }
    }
    return;
  }
  if (state.route.name === "portal") {
    if (hasPortal() && !state.portal && !state.portalLoading && !state.portalError) {
      loadPortalPanel();
    }
    return;
  }
  if (!hasToken()) return;
  if (state.route.name === "inicio" || state.route.name === "canvas") {
    if (!state.dashboard && !state.dashboardLoading && !state.dashboardError) {
      loadDashboard();
    }
  } else if (state.route.name === "course") {
    const entry = state.courses.get(state.route.courseId);
    if (!entry) {
      loadCourse(state.route.courseId);
    } else if (entry.status === "error") {
      loadCourse(state.route.courseId, true);
    }
  }
}

async function handleCanvasCredentialSubmit(event) {
  event.preventDefault();
  const loginId = (state.canvasLoginId || state.portal?.email || "").trim();
  const password = state.canvasLoginPass || "";
  if (!loginId || !password) {
    state.canvasLoginError = !loginId
      ? "Escribe tu correo electrónico o usuario de Canvas."
      : "Escribe tu contraseña de Canvas.";
    render();
    return;
  }
  state.canvasLoginPass = "";
  state.canvasLoggingIn = true;
  state.canvasLoginError = null;
  render();
  try {
    const profile = await invoke("canvas_login_with_credentials", { loginId, password });
    state.canvasLoginId = "";
    state.dashboard = null;
    state.dashboardError = null;
    state.courses.clear();
    state.tokenError = null;
    await refreshHub();
    state.canvasLoggingIn = false;
    showToast(`Canvas conectado como ${profile.name}`);
    render();
    ensureDataForRoute();
  } catch (error) {
    state.canvasLoggingIn = false;
    state.canvasLoginError = errorText(error);
    render();
  }
}

async function canvasImportSession() {
  if (state.canvasLoggingIn) return;
  state.canvasLoggingIn = true;
  state.canvasLoginError = null;
  render();
  try {
    const profile = await invoke("canvas_import_session");
    state.canvasLoginId = "";
    state.dashboard = null;
    state.dashboardError = null;
    state.courses.clear();
    state.tokenError = null;
    await refreshHub();
    state.canvasLoggingIn = false;
    showToast(`Canvas conectado como ${profile.name}`);
    render();
    ensureDataForRoute();
  } catch (error) {
    state.canvasLoggingIn = false;
    state.canvasLoginError = errorText(error);
    render();
  }
}

async function handlePortalCredentialSubmit(event) {
  event.preventDefault();
  const username = (state.portalLoginUser || "").trim();
  const password = state.portalLoginPass || "";
  if (!username || !password) {
    state.portalLoginError = !username
      ? "Escribe tu usuario del Portal (sin @unitec.edu)."
      : "Escribe tu contraseña del Portal.";
    render();
    return;
  }
  state.portalLoginPass = "";
  state.portalLoggingIn = true;
  state.portalLoginError = null;
  render();
  try {
    const panel = await invoke("portal_login_with_credentials", { username, password });
    state.portalLoginUser = "";
    state.portal = panel;
    state.portalError = null;
    state.portalSessionError = null;
    await refreshHub();
    state.portalLoggingIn = false;
    showToast("Portal conectado");
    render();
  } catch (error) {
    state.portalLoggingIn = false;
    state.portalLoginError = errorText(error);
    render();
  }
}

async function loadDashboard(force = false) {
  if (!hasToken() || state.dashboardLoading) return;
  if (state.dashboard && !force) return;
  state.dashboardLoading = true;
  state.dashboardError = null;
  render();
  try {
    state.dashboard = await invoke("canvas_dashboard");
  } catch (error) {
    const code = error?.code;
    if (code === "unauthorized" || code === "no_token") {
      state.dashboardLoading = false;
      await handleAuthLoss(error);
      return;
    }
    state.dashboardError = { code: code || "error", message: errorText(error) };
  }
  state.dashboardLoading = false;
  render();
}

async function loadCourse(courseId, force = false) {
  const entry = state.courses.get(courseId);
  if (entry?.status === "loading") return;
  if (entry?.status === "ok" && !force) return;
  if (!hasToken()) return;
  state.courses.set(courseId, { status: "loading" });
  render();
  try {
    const data = await invoke("canvas_course", { courseId });
    state.courses.set(courseId, { status: "ok", data });
  } catch (error) {
    const code = error?.code;
    if (code === "unauthorized" || code === "no_token") {
      await handleAuthLoss(error);
      return;
    }
    state.courses.set(courseId, {
      status: "error",
      error: { code: code || "error", message: errorText(error) },
    });
  }
  render();
}

async function handleAuthLoss(error) {
  try {
    await invoke("canvas_logout");
  } catch (logoutError) {
    console.error(logoutError);
  }
  state.dashboard = null;
  state.dashboardError = null;
  state.courses.clear();
  state.tokenError = errorText(error) || "Tu conexión con Canvas expiró. Genera un token nuevo.";
  await refreshHub();
  if (state.route.name === "course") {
    navigate("#/canvas");
  } else {
    render();
  }
}

async function handleTokenSubmit(event) {
  event.preventDefault();
  const token = state.tokenDraft.trim();
  if (!token) {
    state.tokenError = "Pega el token que generaste en Canvas.";
    render();
    return;
  }
  state.savingToken = true;
  state.tokenError = null;
  render();
  try {
    const profile = await invoke("canvas_save_token", { token });
    state.tokenDraft = "";
    state.dashboard = null;
    state.dashboardError = null;
    state.courses.clear();
    await refreshHub();
    state.savingToken = false;
    showToast(`Canvas conectado como ${profile.name}`);
    render();
    ensureDataForRoute();
  } catch (error) {
    state.savingToken = false;
    state.tokenError = errorText(error);
    render();
  }
}

async function handleLogout() {
  try {
    await invoke("canvas_logout");
  } catch (error) {
    console.error(error);
  }
  state.dashboard = null;
  state.dashboardError = null;
  state.courses.clear();
  state.tokenError = null;
  state.tokenDraft = "";
  state.canvasLoginError = null;
  state.canvasLoginPass = "";
  await refreshHub();
  showToast("Canvas desconectado");
  if (state.route.name === "course") {
    navigate("#/canvas");
  } else {
    render();
  }
}

async function loadPortalPanel(force = false) {
  if (!hasPortal() || state.portalLoading) return;
  if (state.portal && !force) return;
  state.portalLoading = true;
  state.portalError = null;
  render();
  try {
    state.portal = await invoke("portal_panel");
  } catch (error) {
    const code = error?.code;
    if (code === "unauthorized" || code === "no_session") {
      state.portalLoading = false;
      await handlePortalAuthLoss(error);
      return;
    }
    state.portalError = { code: code || "error", message: errorText(error) };
  }
  state.portalLoading = false;
  render();
}

async function handlePortalAuthLoss(error) {
  try {
    await invoke("portal_forget");
  } catch (forgetError) {
    console.error(forgetError);
  }
  state.portal = null;
  state.portalError = null;
  state.portalSessionError =
    errorText(error) || "Tu sesión del Portal expiró. Inicia sesión de nuevo para continuar.";
  await refreshHub();
  render();
}

async function handlePortalSessionSubmit(event) {
  event.preventDefault();
  const sessionId = state.portalSessionDraft.trim();
  if (!sessionId) {
    state.portalSessionError = "Pega el sessionID que copiaste del Portal.";
    render();
    return;
  }
  state.portalSaving = true;
  state.portalSessionError = null;
  render();
  try {
    const panel = await invoke("portal_save_session", { sessionId });
    state.portalSessionDraft = "";
    state.portal = panel;
    state.portalError = null;
    await refreshHub();
    state.portalSaving = false;
    showToast("Portal conectado");
    render();
  } catch (error) {
    state.portalSaving = false;
    state.portalSessionError = errorText(error);
    render();
  }
}

async function portalImportSession() {
  if (state.portalImporting) return;
  state.portalImporting = true;
  state.portalSessionError = null;
  render();
  try {
    const panel = await invoke("portal_import_session");
    state.portal = panel;
    state.portalError = null;
    await refreshHub();
    state.portalImporting = false;
    showToast("Sesión del Portal conectada");
    render();
  } catch (error) {
    state.portalImporting = false;
    state.portalSessionError = errorText(error);
    render();
  }
}

async function handlePortalLogout() {
  try {
    await invoke("portal_logout");
  } catch (error) {
    console.error(error);
  }
  state.portal = null;
  state.portalError = null;
  state.portalSessionError = null;
  state.portalSessionDraft = "";
  state.portalLoginError = null;
  state.portalLoginPass = "";
  state.portalLoginUser = "";
  await refreshHub();
  showToast("Sesión del Portal cerrada");
  render();
}

async function handleRegistroCredentialSubmit(event) {
  event.preventDefault();
  const cuenta = (state.registroLoginAccount || "").trim();
  const contrasena = state.registroLoginPass || "";
  const campus = state.registroLoginCampus || "2";
  if (!cuenta || !contrasena) {
    state.registroLoginError = !cuenta
      ? "Escribe tu número de cuenta de Registro."
      : "Escribe tu contraseña de Registro.";
    render();
    return;
  }
  state.registroLoginPass = "";
  state.registroLoggingIn = true;
  state.registroLoginError = null;
  render();
  try {
    const panel = await invoke("registro_login_with_credentials", { cuenta, contrasena, campus });
    state.registro = panel;
    state.registroError = null;
    state.registroPages.clear();
    state.registroLoginError = null;
    await refreshHub();
    state.registroLoggingIn = false;
    showToast("Registro conectado");
    render();
    ensureDataForRoute();
  } catch (error) {
    state.registroLoggingIn = false;
    state.registroLoginError = errorText(error);
    render();
  }
}

async function registroImportSession() {
  if (state.registroImporting) return;
  state.registroImporting = true;
  state.registroLoginError = null;
  render();
  try {
    const panel = await invoke("registro_import_session");
    state.registro = panel;
    state.registroError = null;
    state.registroPages.clear();
    await refreshHub();
    state.registroImporting = false;
    showToast("Sesión de Registro conectada");
    render();
    ensureDataForRoute();
  } catch (error) {
    state.registroImporting = false;
    state.registroLoginError = errorText(error);
    render();
  }
}

async function loadRegistroPanel(force = false) {
  if (!hasRegistro() || state.registroLoading) return;
  if (state.registro && !force) return;
  state.registroLoading = true;
  state.registroError = null;
  render();
  try {
    state.registro = await invoke("registro_panel");
  } catch (error) {
    const code = error?.code;
    if (code === "unauthorized" || code === "no_session") {
      state.registroLoading = false;
      await handleRegistroAuthLoss(error);
      return;
    }
    state.registroError = { code: code || "error", message: errorText(error) };
  }
  state.registroLoading = false;
  render();
}

async function handleRegistroAuthLoss(error) {
  try {
    await invoke("registro_forget");
  } catch (forgetError) {
    console.error(forgetError);
  }
  state.registro = null;
  state.registroError = null;
  state.registroPages.clear();
  state.registroLoginError =
    errorText(error) || "Tu sesión de Registro expiró. Vuelve a iniciar sesión para continuar.";
  await refreshHub();
  if (state.route.name === "registroPage") {
    navigate("#/registro");
  } else {
    render();
  }
}

async function handleRegistroLogout() {
  try {
    await invoke("registro_logout");
  } catch (error) {
    console.error(error);
  }
  state.registro = null;
  state.registroError = null;
  state.registroPages.clear();
  state.registroLoginError = null;
  state.registroLoginPass = "";
  state.registroLoginAccount = "";
  await refreshHub();
  showToast("Sesión de Registro cerrada");
  if (state.route.name === "registroPage") {
    navigate("#/registro");
  } else {
    render();
  }
}

async function loadRegistroPage(pageKey, force = false) {
  if (!hasRegistro()) return;
  const entry = state.registroPages.get(pageKey);
  if (entry?.status === "loading") return;
  if (entry?.status === "ok" && !force) return;
  state.registroPages.set(pageKey, { status: "loading" });
  render();
  try {
    const data = await invoke("registro_page", { page: pageKey });
    state.registroPages.set(pageKey, { status: "ok", data });
  } catch (error) {
    const code = error?.code;
    if (code === "unauthorized" || code === "no_session") {
      await handleRegistroAuthLoss(error);
      return;
    }
    state.registroPages.set(pageKey, {
      status: "error",
      error: { code: code || "error", message: errorText(error) },
    });
  }
  render();
}

async function openRegistroRoute(route, title) {
  try {
    const opened = await invoke("registro_open_route", { route, title });
    showToast(
      opened.label === "externo"
        ? "Se abrió en tu navegador predeterminado."
        : opened.reused
          ? `${title} actualizado en su ventana.`
          : `${title} se abrió en una ventana de la app.`
    );
  } catch (error) {
    showToast(errorText(error), "error");
  }
}

function courseIdFromContext(context) {
  const match = /^course_(\d+)$/.exec(context || "");
  return match ? Number(match[1]) : null;
}

function courseNameById(dashboard, id) {
  return dashboard.courses.find((course) => course.id === id)?.name ?? null;
}

function pendingItems(dashboard) {
  const items = [];
  for (const todo of dashboard.todo || []) {
    items.push({
      title: todo.title,
      courseId: todo.course_id ?? null,
      due: todo.due_at,
      url: todo.html_url,
      kind: todo.kind,
      source: "todo",
    });
  }
  for (const event of dashboard.upcoming || []) {
    items.push({
      title: event.title,
      courseId: courseIdFromContext(event.context),
      due: event.start_at || event.end_at,
      url: event.html_url,
      kind: event.kind || "event",
      source: "event",
    });
  }
  const seen = new Set();
  const unique = [];
  for (const item of items) {
    const key = `${item.title}|${item.due ?? ""}`;
    if (seen.has(key)) continue;
    seen.add(key);
    unique.push(item);
  }
  return unique.sort((a, b) => {
    const aTime = parseDate(a.due)?.getTime() ?? Infinity;
    const bTime = parseDate(b.due)?.getTime() ?? Infinity;
    return aTime - bTime;
  });
}

function heroArt() {
  return h("div", {
    class: "hero-art",
    "aria-hidden": "true",
    html: `<svg viewBox="0 0 400 400" fill="none" xmlns="http://www.w3.org/2000/svg">
      <circle cx="200" cy="200" r="150" stroke="#00A5CF" stroke-width="30" stroke-linecap="round" stroke-dasharray="560 110" transform="rotate(-18 200 200)"/>
      <circle cx="200" cy="200" r="92" stroke="#FBF8F1" stroke-opacity="0.75" stroke-width="22" stroke-linecap="round" stroke-dasharray="330 80" transform="rotate(48 200 200)"/>
      <circle cx="200" cy="200" r="26" fill="#00A5CF"/>
    </svg>`,
  });
}

function ticket({ label, title, meta, action }) {
  return h(
    "aside",
    { class: "ticket", "aria-label": label },
    h("p", { class: "ticket-label" }, label),
    h("p", { class: "ticket-title" }, title),
    h("p", { class: "ticket-meta" }, meta),
    action ? h("div", { class: "ticket-foot" }, action) : null
  );
}

function heroTicket() {
  if (!hasToken()) {
    return ticket({
      label: "Canvas",
      title: "Conecta tu cuenta para ver tus entregas",
      meta: "Solo necesitas un token de acceso personal de Canvas.",
      action: h("a", { class: "btn btn-dark btn-sm", href: "#/canvas" }, "Conectar Canvas"),
    });
  }
  if (state.dashboardError) {
    return ticket({
      label: "Próxima entrega",
      title: "No se pudo consultar Canvas",
      meta: state.dashboardError.message,
      action: h(
        "button",
        { class: "btn btn-dark btn-sm", type: "button", onClick: () => loadDashboard(true) },
        "Reintentar"
      ),
    });
  }
  const dashboard = state.dashboard;
  if (!dashboard) {
    return ticket({
      label: "Próxima entrega",
      title: "Buscando tus pendientes…",
      meta: "Consultando Canvas.",
      action: null,
    });
  }
  const pending = pendingItems(dashboard);
  const now = Date.now();
  const next =
    pending.find((item) => {
      const due = parseDate(item.due);
      return due && due.getTime() >= now;
    }) ?? pending[0];
  if (!next) {
    return ticket({
      label: "Próxima entrega",
      title: "Sin entregas próximas",
      meta: "No tienes pendientes ni fechas cercanas en Canvas.",
      action: h("a", { class: "btn btn-dark btn-sm", href: "#/canvas" }, "Ver mis cursos"),
    });
  }
  const due = parseDate(next.due);
  const courseName = next.courseId ? courseNameById(dashboard, next.courseId) : null;
  const meta =
    [courseName, due ? formatDue(next.due) : null].filter(Boolean).join(" · ") ||
    "Sin fecha límite";
  return ticket({
    label: "Próxima entrega",
    title: next.title,
    meta,
    action: due ? h("span", { class: "ticket-count" }, relativeDue(next.due)) : null,
  });
}

function viewInicio() {
  const profile = state.dashboard?.profile;
  const greeting = `${greetingForNow()}${profile?.name ? `, ${firstName(profile.name)}` : ""}`;
  const hero = h(
    "section",
    { class: "hero", "aria-labelledby": "hero-greeting" },
    heroArt(),
    h(
      "div",
      { class: "hero-copy" },
      h("p", { class: "hero-date" }, capitalize(dateFmtFull.format(new Date()))),
      h("h1", { id: "hero-greeting" }, greeting),
      h(
        "p",
        { class: "hero-lead" },
        "Tu portal, Canvas y Registro en un solo lugar. Tus sesiones quedan guardadas en esta app."
      )
    ),
    heroTicket()
  );

  const services = h(
    "section",
    { class: "section", "aria-labelledby": "services-title" },
    h(
      "div",
      { class: "section-head" },
      h("h2", { id: "services-title" }, "Servicios"),
      h("p", { class: "section-hint" }, "Portal, Canvas y Registro viven dentro de la app; cada uno guarda su propia sesión.")
    ),
    h(
      "ul",
      { class: "ledger" },
      hubServices().map((service) =>
        h(
          "li",
          { class: "ledger-row" },
          h("div", {}, h("h3", {}, service.title), h("p", {}, service.description)),
          h(
            "button",
            {
              class: "btn btn-ghost",
              type: "button",
              onClick: () => serviceAction(service.key),
            },
            "Abrir"
          )
        )
      )
    )
  );

  const children = [hero, services];
  if (hasToken() && state.dashboard) {
    children.push(snapshotSection(state.dashboard));
  }
  return h("div", { class: "page" }, children);
}

function snapshotSection(dashboard) {
  const courses = (dashboard.courses || []).slice(0, 4);
  const pending = pendingItems(dashboard).slice(0, 5);
  return h(
    "section",
    { class: "section", "aria-labelledby": "snapshot-title" },
    h(
      "div",
      { class: "section-head" },
      h("h2", { id: "snapshot-title" }, "Tu Canvas de un vistazo"),
      h("a", { class: "text-link", href: "#/canvas" }, "Ver todo en Canvas")
    ),
    h(
      "div",
      { class: "canvas-grid" },
      h(
        "div",
        {},
        h("h2", {}, "Cursos activos"),
        courses.length
          ? h("ul", { class: "course-list" }, courses.map((course) => courseRow(course)))
          : emptyBlock("No hay cursos activos visibles.")
      ),
      h(
        "div",
        {},
        h("h2", {}, "Próximas fechas"),
        pending.length
          ? h("ul", { class: "pending-list" }, pending.map((item) => pendingRow(item, dashboard)))
          : emptyBlock("Nada pendiente por ahora.")
      )
    )
  );
}

function gradeChip(course) {
  if (course.score !== null && course.score !== undefined) {
    return h(
      "span",
      {
        class: "grade-chip",
        title: course.grade ? `Nota: ${course.grade}` : "Nota actual",
      },
      `${formatScore(course.score)}%`
    );
  }
  if (course.grade) {
    return h("span", { class: "grade-chip" }, course.grade);
  }
  return h("span", { class: "grade-chip is-empty" }, "Sin nota");
}

function courseRow(course) {
  return h(
    "li",
    {},
    h(
      "button",
      {
        class: "course-row",
        type: "button",
        onClick: () => navigate(`#/canvas/curso/${course.id}`),
      },
      h(
        "span",
        { class: "course-main" },
        h("span", { class: "course-name" }, course.name),
        h(
          "span",
          { class: "course-meta" },
          [course.course_code, course.term].filter(Boolean).join(" · ") || "Curso de Canvas"
        )
      ),
      gradeChip(course),
      h("span", { class: "chev" }, svgIcon("i-chevron"))
    )
  );
}

function pendingRow(item, dashboard) {
  const courseName = item.courseId ? courseNameById(dashboard, item.courseId) : null;
  const due = parseDate(item.due);
  const now = Date.now();
  const overdue = due && due.getTime() < now;
  const urgent = due && Math.abs(due.getTime() - now) < 1000 * 60 * 60 * 48;
  const meta = [kindLabel(item.kind), courseName].filter(Boolean).join(" · ");
  const dotClass = overdue ? " is-urgent" : item.source === "event" ? " is-event" : "";
  return h(
    "li",
    {},
    h(
      "button",
      {
        class: "pending-btn",
        type: "button",
        title: "Abrir en Canvas",
        onClick: () => (item.url ? openCanvasUrl(item.url) : openService("canvas")),
      },
      h("span", { class: `pending-dot${dotClass}` }),
      h(
        "span",
        { class: "pending-main" },
        h("span", { class: "pending-title" }, item.title),
        h("span", { class: "pending-meta" }, meta || "Canvas")
      ),
      h(
        "span",
        { class: `pending-when${overdue || urgent ? " is-urgent" : ""}` },
        due ? relativeDue(item.due) : "Sin fecha"
      )
    )
  );
}

function profileStrip(profile) {
  const displayName = profile?.name || "Cuenta de Canvas";
  return h(
    "div",
    { class: "profile-strip" },
    h("span", { class: "avatar", "aria-hidden": "true" }, initials(displayName)),
    h(
      "div",
      { class: "profile-main" },
      h("p", { class: "profile-name" }, displayName),
      h(
        "p",
        { class: "profile-sub" },
        profile?.primary_email || profile?.login_id || "Sesión activa con tu token personal"
      )
    ),
    h(
      "div",
      { class: "profile-actions" },
      h(
        "button",
        { class: "btn btn-ghost btn-sm", type: "button", onClick: () => openService("canvas") },
        svgIcon("i-external"),
        "Abrir Canvas"
      )
    )
  );
}

function tokenForm(submitLabel) {
  const input = h("input", {
    id: "canvas-token",
    name: "token",
    type: "password",
    autocomplete: "off",
    autocapitalize: "off",
    spellcheck: "false",
    placeholder: "Pega aquí tu token de Canvas",
    value: state.tokenDraft,
    onInput: (event) => {
      state.tokenDraft = event.currentTarget.value;
      state.tokenError = null;
    },
  });
  return h(
    "form",
    { class: "token-form", onSubmit: handleTokenSubmit },
    h("div", { class: "field" }, h("label", { for: "canvas-token" }, "Token de acceso personal"), input),
    h(
      "button",
      { class: "btn btn-gold", type: "submit", disabled: state.savingToken },
      state.savingToken ? "Conectando…" : submitLabel
    )
  );
}

function canvasCredentialForm() {
  const suggestedId = state.canvasLoginId || state.portal?.email || "";
  const idInput = h("input", {
    id: "canvas-login-id",
    name: "canvas-login-id",
    type: "text",
    inputmode: "email",
    autocomplete: "off",
    autocapitalize: "off",
    spellcheck: "false",
    placeholder: state.portal?.email ? state.portal.email : "Tu correo o usuario de Canvas",
    value: suggestedId,
    onInput: (event) => {
      state.canvasLoginId = event.currentTarget.value;
      state.canvasLoginError = null;
    },
  });
  const passInput = h("input", {
    id: "canvas-login-password",
    name: "canvas-login-password",
    type: "password",
    autocomplete: "off",
    placeholder: "Tu contraseña de Canvas",
    value: state.canvasLoginPass,
    onInput: (event) => {
      state.canvasLoginPass = event.currentTarget.value;
      state.canvasLoginError = null;
    },
  });
  return h(
    "form",
    { class: "token-form credential-form", onSubmit: handleCanvasCredentialSubmit },
    h("div", { class: "field" }, h("label", { for: "canvas-login-id" }, "Correo electrónico o usuario"), idInput),
    h(
      "div",
      { class: "field" },
      h("label", { for: "canvas-login-password" }, "Contraseña"),
      passInput
    ),
    h(
      "button",
      { class: "btn btn-gold", type: "submit", disabled: state.canvasLoggingIn },
      state.canvasLoggingIn ? "Iniciando sesión…" : "Iniciar sesión y conectar"
    )
  );
}

function connectPanel(title) {
  const panel = h("section", { class: "connect", "aria-labelledby": "connect-title" });
  panel.append(
    h("h2", { id: "connect-title" }, title),
    h(
      "p",
      {},
      "Inicia sesión con tu correo electrónico (o usuario) y contraseña de Canvas. La app abre la página oficial de inicio de sesión dentro de esta ventana, completa el formulario y captura la sesión para mostrarte tus cursos y tareas. Tu contraseña no se guarda ni se envía a otro sitio."
    ),
    h(
      "div",
      { class: "connect-method is-primary" },
      h("h3", {}, "Con tu correo y contraseña"),
      h(
        "p",
        {},
        state.portal?.account
          ? `Puedes usar el correo de tu Portal (${state.portal.email}) o escribir otro.`
          : "Canvas pide tu correo electrónico o usuario y la contraseña de tu cuenta."
      ),
      canvasCredentialForm(),
      h(
        "p",
        { class: "fine" },
        "Si Canvas pide una verificación adicional, complétala en la ventana que se abre; la app seguirá esperando la sesión."
      ),
      state.canvasLoginError
        ? h("p", { class: "form-error", role: "alert" }, state.canvasLoginError)
        : null
    ),
    h(
      "details",
      { class: "token-details", open: state.tokenError ? true : null },
      h("summary", {}, "Prefiero usar un token de acceso personal"),
      h(
        "p",
        {},
        "Crea un token en Canvas (Cuenta → Configuración → Tokens de acceso personal; Account → Settings → New Access Token). Se guarda en el llavero del sistema o en un archivo privado de la app."
      ),
      state.tokenError ? h("p", { class: "form-error", role: "alert" }, state.tokenError) : null,
      tokenForm("Guardar token y conectar")
    ),
    h(
      "p",
      { class: "fine" },
      "¿Prefieres entrar por la web? Abre Canvas, inicia sesión allí y luego captura esa sesión en la app."
    ),
    h(
      "div",
      { class: "page-actions" },
      h(
        "button",
        { class: "btn btn-ghost", type: "button", onClick: () => openService("canvas") },
        svgIcon("i-external"),
        "Abrir Canvas web"
      ),
      h(
        "button",
        {
          class: "btn btn-ghost",
          type: "button",
          disabled: state.canvasLoggingIn,
          onClick: canvasImportSession,
        },
        "Usar la sesión de la ventana de Canvas"
      )
    )
  );
  return panel;
}

function portalCredentialForm() {
  const userInput = h("input", {
    id: "portal-login-user",
    name: "portal-login-user",
    type: "text",
    autocomplete: "off",
    autocapitalize: "off",
    spellcheck: "false",
    placeholder: "usuario (sin @unitec.edu)",
    value: state.portalLoginUser,
    onInput: (event) => {
      state.portalLoginUser = event.currentTarget.value;
      state.portalLoginError = null;
    },
  });
  const passInput = h("input", {
    id: "portal-login-password",
    name: "portal-login-password",
    type: "password",
    autocomplete: "off",
    placeholder: "Tu contraseña del Portal",
    value: state.portalLoginPass,
    onInput: (event) => {
      state.portalLoginPass = event.currentTarget.value;
      state.portalLoginError = null;
    },
  });
  return h(
    "form",
    { class: "token-form credential-form", onSubmit: handlePortalCredentialSubmit },
    h("div", { class: "field" }, h("label", { for: "portal-login-user" }, "Usuario"), userInput),
    h(
      "div",
      { class: "field" },
      h("label", { for: "portal-login-password" }, "Contraseña"),
      passInput
    ),
    h(
      "button",
      { class: "btn btn-gold", type: "submit", disabled: state.portalLoggingIn },
      state.portalLoggingIn ? "Iniciando sesión…" : "Iniciar sesión y conectar"
    )
  );
}

function portalSessionForm(submitLabel) {
  const input = h("input", {
    id: "portal-session",
    name: "portal-session",
    type: "password",
    autocomplete: "off",
    autocapitalize: "off",
    spellcheck: "false",
    placeholder: "Pega aquí el sessionID del Portal",
    value: state.portalSessionDraft,
    onInput: (event) => {
      state.portalSessionDraft = event.currentTarget.value;
      state.portalSessionError = null;
    },
  });
  return h(
    "form",
    { class: "token-form", onSubmit: handlePortalSessionSubmit },
    h("div", { class: "field" }, h("label", { for: "portal-session" }, "sessionID del Portal"), input),
    h(
      "button",
      { class: "btn btn-ghost", type: "submit", disabled: state.portalSaving },
      state.portalSaving ? "Conectando…" : submitLabel
    )
  );
}

function portalConnectPanel() {
  const panel = h("section", { class: "connect", "aria-labelledby": "portal-connect-title" });
  panel.append(
    h("h2", { id: "portal-connect-title" }, "Conecta tu Portal UNITEC"),
    h(
      "p",
      {},
      "Con esta sesión la app muestra tus aplicaciones, tu perfil, los reglamentos y los recursos del Portal, y abre Asistencia Jaguar, Correo O365 y Registro con tu acceso. La sesión se guarda en el llavero del sistema o en un archivo privado y solo se envía a portal.unitec.edu."
    ),
    h(
      "div",
      { class: "connect-method is-primary" },
      h("h3", {}, "Con tu usuario y contraseña"),
      h(
        "p",
        {},
        "Escribe tu usuario del Portal (sin @unitec.edu) y tu contraseña. La app abre la página oficial de inicio de sesión, completa el formulario y captura la sesión. Tu contraseña no se guarda ni se envía a otro sitio."
      ),
      portalCredentialForm(),
      h(
        "p",
        { class: "fine" },
        "Si el Portal pide una verificación adicional, complétala en la ventana que se abre; la app seguirá esperando la sesión."
      ),
      state.portalLoginError
        ? h("p", { class: "form-error", role: "alert" }, state.portalLoginError)
        : null
    ),
    h(
      "div",
      { class: "connect-methods" },
      h(
        "section",
        { class: "connect-method", "aria-labelledby": "portal-method-window" },
        h("h3", { id: "portal-method-window" }, "Desde la ventana del Portal"),
        h(
          "p",
          {},
          "Abre el Portal aquí, inicia sesión con tu usuario y contraseña, y vuelve para tomar esa sesión automáticamente."
        ),
        h(
          "div",
          { class: "page-actions" },
          h(
            "button",
            { class: "btn btn-ghost", type: "button", onClick: openPortalWeb },
            svgIcon("i-external"),
            "Abrir Portal"
          ),
          h(
            "button",
            {
              class: "btn btn-gold",
              type: "button",
              disabled: state.portalImporting,
              onClick: portalImportSession,
            },
            state.portalImporting ? "Buscando sesión…" : "Usar la sesión de esa ventana"
          )
        ),
        h(
          "p",
          { class: "fine" },
          "Mantén la ventana del Portal abierta con la sesión iniciada antes de pulsar el botón."
        )
      ),
      h(
        "section",
        { class: "connect-method", "aria-labelledby": "portal-method-manual" },
        h("h3", { id: "portal-method-manual" }, "Con un sessionID"),
        h(
          "p",
          {},
          "Si ya tienes el valor de la cookie ASP.NET_SessionId del Portal, pégalo aquí. Es el identificador de la sesión, no tu contraseña."
        ),
        portalSessionForm("Conectar con sessionID"),
        h(
          "p",
          { class: "fine" },
          "Un sessionID vence al cerrar sesión en el Portal. Si la app dice que expiró, vuelve a iniciar sesión y consigue uno nuevo."
        )
      )
    )
  );
  if (state.portalSessionError) {
    panel.append(
      h("p", { class: "form-error", role: "alert", style: "margin-top: 16px" }, state.portalSessionError)
    );
  }
  return panel;
}

function appIcon(kind) {
  switch (kind) {
    case "asistencia":
      return "i-check";
    case "correo":
      return "i-mail";
    case "registro":
      return "i-registro";
    default:
      return "i-portal";
  }
}

function appSubtitle(app) {
  if (app.kind === "asistencia" && app.account) return `Carné ${app.account}`;
  try {
    return new URL(app.url).hostname.replace(/^www\./, "");
  } catch (error) {
    return "Aplicación del Portal";
  }
}

function portalProfileStrip(panel) {
  const name = panel.display_name || panel.greeting_name || "Cuenta del Portal";
  const bits = [];
  if (panel.account) bits.push(`Carné ${panel.account}`);
  if (panel.email) bits.push(panel.email);
  if (panel.campus) bits.push(panel.campus);
  return h(
    "div",
    { class: "profile-strip" },
    h("span", { class: "avatar", "aria-hidden": "true" }, initials(name)),
    h(
      "div",
      { class: "profile-main" },
      h("p", { class: "profile-name" }, name),
      h("p", { class: "profile-sub" }, bits.join(" · ") || "Sesión activa del Portal")
    ),
    h(
      "div",
      { class: "profile-actions" },
      h(
        "button",
        { class: "btn btn-ghost btn-sm", type: "button", onClick: openPortalProfile },
        svgIcon("i-user"),
        "Mi perfil"
      ),
      h(
        "button",
        { class: "btn btn-quiet btn-sm", type: "button", onClick: handlePortalLogout },
        "Cerrar sesión"
      )
    )
  );
}

function resourcePageView(resourcePage) {
  const groups = new Map();
  for (const resource of resourcePage.resources || []) {
    const category = resource.category || "Archivos";
    if (!groups.has(category)) groups.set(category, []);
    groups.get(category).push(resource);
  }
  const count = (resourcePage.resources || []).length;
  const wrapper = h(
    "details",
    { class: "resource-page" },
    h(
      "summary",
      {},
      svgIcon("i-chevron", "icon chev"),
      h("span", {}, resourcePage.title),
      h("span", { class: "module-count" }, `${count} ${count === 1 ? "archivo" : "archivos"}`)
    )
  );
  for (const [category, resources] of groups) {
    wrapper.append(h("h3", { class: "resource-category" }, category));
    wrapper.append(
      h(
        "ul",
        { class: "resource-list" },
        resources.map((resource) =>
          h(
            "li",
            { class: "resource-row" },
            h(
              "span",
              { class: "resource-text" },
              h("span", { class: "resource-label" }, resource.label),
              h("span", { class: "resource-file" }, resource.file_name)
            ),
            resource.extension ? h("span", { class: "ext-badge" }, resource.extension.toUpperCase()) : null,
            h(
              "button",
              {
                class: "btn btn-ghost btn-sm",
                type: "button",
                onClick: () => downloadResource(resource.url),
              },
              svgIcon("i-download"),
              "Descargar"
            )
          )
        )
      )
    );
  }
  return wrapper;
}

function viewPortal() {
  const page = h("div", { class: "page" });
  page.append(
    h(
      "div",
      { class: "page-head" },
      h(
        "div",
        {},
        h("h1", {}, "Portal UNITEC"),
        h(
          "p",
          { class: "page-sub" },
          "Tus aplicaciones, perfil, reglamentos y recursos del Portal, dentro de la app."
        )
      ),
      hasPortal()
        ? h(
            "div",
            { class: "page-actions" },
            h(
              "button",
              {
                class: "btn btn-ghost",
                type: "button",
                disabled: state.portalLoading,
                onClick: () => loadPortalPanel(true),
              },
              svgIcon("i-refresh"),
              state.portalLoading ? "Actualizando…" : "Actualizar"
            ),
            h(
              "button",
              { class: "btn btn-ghost", type: "button", onClick: openPortalWeb },
              svgIcon("i-external"),
              "Abrir Portal web"
            )
          )
        : null
    )
  );

  if (!hasPortal()) {
    page.append(portalConnectPanel());
    return page;
  }
  if (state.portalLoading && !state.portal) {
    page.append(loadingBlock("Cargando las opciones del Portal…"));
    return page;
  }
  if (state.portalError && !state.portal) {
    page.append(notice(state.portalError.message, "error"));
    page.append(
      h(
        "div",
        { class: "page-actions" },
        h(
          "button",
          { class: "btn btn-ghost", type: "button", onClick: () => loadPortalPanel(true) },
          svgIcon("i-refresh"),
          "Reintentar"
        ),
        h(
          "button",
          { class: "btn btn-quiet", type: "button", onClick: handlePortalLogout },
          "Desconectar Portal"
        )
      )
    );
    return page;
  }
  const panel = state.portal;
  if (!panel) {
    page.append(loadingBlock("Preparando tu Portal…"));
    return page;
  }

  page.append(portalProfileStrip(panel));
  for (const warning of panel.warnings || []) {
    page.append(notice(warning, "warn"));
  }
  if (state.portalError) {
    page.append(notice(state.portalError.message, "error"));
  }

  const apps = panel.apps || [];
  page.append(
    h(
      "section",
      { class: "section", "aria-labelledby": "portal-apps-title" },
      h(
        "div",
        { class: "section-head" },
        h("h2", { id: "portal-apps-title" }, "Aplicaciones"),
        h("p", { class: "section-hint" }, "Se abren con el acceso de tu Portal, sin volver a iniciar sesión.")
      ),
      apps.length
        ? h(
            "ul",
            { class: "app-list" },
            apps.map((app) =>
              h(
                "li",
                {},
                h(
                  "button",
                  { class: "app-row", type: "button", onClick: () => openPortalApp(app) },
                  h("span", { class: `app-tile is-${app.kind}` }, svgIcon(appIcon(app.kind))),
                  h(
                    "span",
                    { class: "app-text" },
                    h("span", { class: "app-title" }, app.title),
                    h("span", { class: "app-sub" }, appSubtitle(app))
                  ),
                  h("span", { class: "app-open" }, "Abrir", svgIcon("i-external"))
                )
              )
            )
          )
        : emptyBlock(
            "No hay aplicaciones visibles en tu Portal. Abre el Portal web para revisar tu cuenta."
          )
    )
  );

  const tools = [];
  for (const link of panel.regulations || []) {
    tools.push(
      h(
        "li",
        { class: "tool-row" },
        h("span", { class: "tool-icon" }, svgIcon("i-file")),
        h(
          "span",
          { class: "tool-text" },
          h("span", { class: "tool-title" }, link.label),
          h("span", { class: "tool-sub" }, link.description || "Reglamento en PDF")
        ),
        h(
          "button",
          { class: "btn btn-ghost btn-sm", type: "button", onClick: () => openExternal(link.url) },
          "Abrir"
        )
      )
    );
  }
  if (panel.website_url) {
    tools.push(
      h(
        "li",
        { class: "tool-row" },
        h("span", { class: "tool-icon" }, svgIcon("i-portal")),
        h(
          "span",
          { class: "tool-text" },
          h("span", { class: "tool-title" }, "Sitio web de UNITEC"),
          h("span", { class: "tool-sub" }, "unitec.edu")
        ),
        h(
          "button",
          {
            class: "btn btn-ghost btn-sm",
            type: "button",
            onClick: () => openExternal(panel.website_url),
          },
          "Abrir"
        )
      )
    );
  }
  page.append(
    h(
      "section",
      { class: "section", "aria-labelledby": "portal-tools-title" },
      h("div", { class: "section-head" }, h("h2", { id: "portal-tools-title" }, "Herramientas")),
      h("ul", { class: "tool-list" }, tools)
    )
  );

  const pages = panel.resource_pages || [];
  if (pages.length) {
    page.append(
      h(
        "section",
        { class: "section", "aria-labelledby": "portal-resources-title" },
        h(
          "div",
          { class: "section-head" },
          h("h2", { id: "portal-resources-title" }, "Recursos"),
          h("p", { class: "section-hint" }, "Los archivos se guardan en tu carpeta de Descargas.")
        ),
        pages.map((resourcePage) => resourcePageView(resourcePage))
      )
    );
  }
  return page;
}

function formatMoney(value) {
  const amount = Number(value);
  if (!Number.isFinite(amount)) return "L 0.00";
  return `L ${amount.toLocaleString("es-HN", { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`;
}

function formatIndex(value) {
  const amount = Number(value);
  if (!Number.isFinite(amount)) return "Sin dato";
  return amount.toLocaleString("es-HN", { minimumFractionDigits: 2, maximumFractionDigits: 2 });
}

function formatDateOnly(value) {
  const date = parseDate(value);
  if (!date) return "";
  return new Intl.DateTimeFormat("es-HN", { day: "numeric", month: "short", year: "numeric" }).format(date);
}

function dataTable(columns, rows, emptyMessage) {
  if (!rows || !rows.length) {
    return emptyBlock(emptyMessage || "No hay registros para mostrar.");
  }
  const head = h(
    "thead",
    {},
    h(
      "tr",
      {},
      columns.map((column) => h("th", { class: column.numeric ? "num" : null, scope: "col" }, column.label))
    )
  );
  const body = h(
    "tbody",
    {},
    rows.map((row) =>
      h(
        "tr",
        {},
        columns.map((column) => {
          const content = column.render ? column.render(row) : row[column.key];
          const empty = content === null || content === undefined || content === "";
          return h("td", { class: column.numeric ? "num" : null }, empty ? "—" : content);
        })
      )
    )
  );
  return h("div", { class: "table-wrap" }, h("table", { class: "data-table" }, head, body));
}

function dataSection(title, content, hint) {
  return h(
    "section",
    { class: "detail-section" },
    h(
      "div",
      { class: "section-head" },
      h("h2", {}, title),
      hint ? h("p", { class: "section-hint" }, hint) : null
    ),
    content
  );
}

function estadoBadge(estado) {
  const label = String(estado || "").trim() || "—";
  const ok = String(estado || "").trim().toUpperCase() === "APB";
  return h("span", { class: `badge ${ok ? "is-ok" : "is-neutral"}` }, label);
}

function periodGroups(rows, columns, emptyMessage) {
  if (!rows || !rows.length) {
    return emptyBlock(emptyMessage || "Sin registros.");
  }
  const groups = new Map();
  for (const row of rows) {
    const key = `${row.anio || ""}-${row.semestre || ""}`;
    if (!groups.has(key)) groups.set(key, []);
    groups.get(key).push(row);
  }
  const sorted = [...groups.entries()].sort((a, b) => {
    const [aYear, aSemester] = a[0].split("-").map(Number);
    const [bYear, bSemester] = b[0].split("-").map(Number);
    if ((bYear || 0) !== (aYear || 0)) return (bYear || 0) - (aYear || 0);
    return (bSemester || 0) - (aSemester || 0);
  });
  return h(
    "div",
    { class: "period-list" },
    sorted.map(([key, groupRows], index) =>
      h(
        "details",
        { class: "period-group", open: index === 0 ? true : null },
        h(
          "summary",
          {},
          svgIcon("i-chevron", "icon chev"),
          h("span", {}, `Periodo ${key}`),
          h(
            "span",
            { class: "module-count" },
            `${groupRows.length} ${groupRows.length === 1 ? "materia" : "materias"}`
          )
        ),
        dataTable(columns, groupRows)
      )
    )
  );
}

function registroCredentialForm() {
  const accountInput = h("input", {
    id: "registro-account",
    name: "registro-account",
    type: "text",
    inputmode: "numeric",
    autocomplete: "off",
    autocapitalize: "off",
    spellcheck: "false",
    placeholder: "Tu número de cuenta",
    value: state.registroLoginAccount,
    onInput: (event) => {
      state.registroLoginAccount = event.currentTarget.value;
      state.registroLoginError = null;
    },
  });
  const passInput = h("input", {
    id: "registro-password",
    name: "registro-password",
    type: "password",
    autocomplete: "off",
    placeholder: "Tu contraseña de Registro",
    value: state.registroLoginPass,
    onInput: (event) => {
      state.registroLoginPass = event.currentTarget.value;
      state.registroLoginError = null;
    },
  });
  const campusSelect = h(
    "select",
    {
      id: "registro-campus",
      name: "registro-campus",
      onChange: (event) => {
        state.registroLoginCampus = event.currentTarget.value;
        state.registroLoginError = null;
      },
    },
    CAMPUSES.map(([value, label]) =>
      h("option", { value, selected: value === state.registroLoginCampus ? true : null }, label)
    )
  );
  return h(
    "form",
    { class: "token-form credential-form", onSubmit: handleRegistroCredentialSubmit },
    h("div", { class: "field" }, h("label", { for: "registro-account" }, "Número de cuenta"), accountInput),
    h("div", { class: "field" }, h("label", { for: "registro-password" }, "Contraseña"), passInput),
    h("div", { class: "field field-campus" }, h("label", { for: "registro-campus" }, "Campus"), campusSelect),
    h(
      "button",
      { class: "btn btn-gold", type: "submit", disabled: state.registroLoggingIn },
      state.registroLoggingIn ? "Iniciando sesión…" : "Iniciar sesión y conectar"
    )
  );
}

function registroConnectPanel() {
  const panel = h("section", { class: "connect", "aria-labelledby": "registro-connect-title" });
  panel.append(
    h("h2", { id: "registro-connect-title" }, "Conecta tu cuenta de Registro"),
    h(
      "p",
      {},
      "Inicia sesión con tu número de cuenta y contraseña de Registro. La app usa la API oficial de registro.unitec.edu para traer tu menú, estado de cuenta, historial y demás opciones; tu contraseña no se guarda ni se envía a otro sitio."
    ),
    h(
      "div",
      { class: "connect-method is-primary" },
      h("h3", {}, "Con tu cuenta y contraseña"),
      h("p", {}, "Elige tu campus. Si estás en San Pedro Sula, es Unitec San Pedro Sula."),
      registroCredentialForm(),
      h(
        "p",
        { class: "fine" },
        "La contraseña solo se usa para iniciar sesión en Registro. Registro necesita este inicio de sesión aparte del Portal."
      ),
      state.registroLoginError
        ? h("p", { class: "form-error", role: "alert" }, state.registroLoginError)
        : null
    ),
    h(
      "details",
      { class: "token-details" },
      h("summary", {}, "Ya inicié sesión en la ventana de Registro"),
      h(
        "p",
        {},
        "Abre Registro, inicia sesión en su ventana y luego toma esa sesión para la vista nativa."
      ),
      h(
        "div",
        { class: "page-actions" },
        h(
          "button",
          { class: "btn btn-ghost", type: "button", onClick: () => openRegistroRoute("login", "Registro") },
          svgIcon("i-external"),
          "Abrir Registro web"
        ),
        h(
          "button",
          {
            class: "btn btn-ghost",
            type: "button",
            disabled: state.registroImporting,
            onClick: registroImportSession,
          },
          state.registroImporting ? "Buscando sesión…" : "Usar la sesión de esa ventana"
        )
      )
    )
  );
  return panel;
}

function registroProfileStrip(student) {
  const name = student.nombre || "Cuenta de Registro";
  const bits = [];
  if (student.cuenta) bits.push(`Cuenta ${student.cuenta}`);
  if (student.carrera) bits.push(student.carrera);
  if (student.campus) bits.push(student.campus);
  const periods = [];
  if (student.periodoMatricula) periods.push(`Matrícula ${student.periodoMatricula}`);
  if (student.periodoAcademico && student.periodoAcademico !== student.periodoMatricula) {
    periods.push(`Académico ${student.periodoAcademico}`);
  }
  if (student.modalidad) periods.push(student.modalidad);
  return h(
    "div",
    { class: "profile-strip" },
    h("span", { class: "avatar", "aria-hidden": "true" }, initials(name)),
    h(
      "div",
      { class: "profile-main" },
      h("p", { class: "profile-name" }, name),
      h("p", { class: "profile-sub" }, bits.join(" · ") || "Sesión activa de Registro"),
      periods.length ? h("p", { class: "profile-sub" }, periods.join(" · ")) : null
    ),
    h(
      "div",
      { class: "profile-actions" },
      h(
        "button",
        { class: "btn btn-ghost btn-sm", type: "button", onClick: () => openRegistroRoute("Perfil", "Mi perfil") },
        svgIcon("i-user"),
        "Mi perfil"
      ),
      h(
        "button",
        { class: "btn btn-quiet btn-sm", type: "button", onClick: handleRegistroLogout },
        "Cerrar sesión"
      )
    )
  );
}

function registroAcademicStats(academic) {
  const stats = [
    { value: formatIndex(academic.indiceGeneral), label: "Índice general" },
    { value: formatIndex(academic.indiceGraduacion), label: "Índice de graduación" },
    {
      value: `${formatNumber(academic.apbMatUV)} / ${formatNumber(academic.planUV)}`,
      label: "UV aprobadas / plan",
    },
    {
      value: `${formatNumber(academic.apbMatClases)} / ${formatNumber(academic.planClases)}`,
      label: "Materias aprobadas / plan",
    },
    { value: formatNumber(academic.porCursarClases), label: "Materias por cursar" },
  ];
  return h(
    "section",
    { class: "stat-band", "aria-label": "Resumen académico" },
    stats.map((stat) =>
      h(
        "div",
        { class: "stat" },
        h("p", { class: "stat-value" }, stat.value),
        h("p", { class: "stat-label" }, stat.label)
      )
    )
  );
}

function registroMenuRow(item) {
  const native = REGISTRO_NATIVE_PAGES[item.route];
  const external = item.route.startsWith("http://") || item.route.startsWith("https://");
  const onClick = () => {
    if (native) {
      navigate(`#/registro/pagina/${native.key}`);
    } else {
      openRegistroRoute(item.route, item.name);
    }
  };
  return h(
    "li",
    {},
    h(
      "button",
      { class: "option-row", type: "button", onClick },
      h("span", { class: "option-letter", "aria-hidden": "true" }, (item.name || "?").trim().charAt(0).toUpperCase()),
      h(
        "span",
        { class: "option-text" },
        h("span", { class: "option-title" }, item.name),
        h(
          "span",
          { class: "option-sub" },
          native ? "Vista nativa de la app" : external ? "Enlace externo oficial" : "Página oficial de Registro"
        )
      ),
      h(
        "span",
        { class: "option-action" },
        native ? "Ver aquí" : "Abrir",
        native ? svgIcon("i-chevron") : svgIcon("i-external")
      )
    )
  );
}

function viewRegistro() {
  const page = h("div", { class: "page" });
  page.append(
    h(
      "div",
      { class: "page-head" },
      h(
        "div",
        {},
        h("h1", {}, "Registro"),
        h(
          "p",
          { class: "page-sub" },
          "Servicios financieros, matrícula, información académica y gestión de graduación, dentro de la app."
        )
      ),
      hasRegistro()
        ? h(
            "div",
            { class: "page-actions" },
            h(
              "button",
              {
                class: "btn btn-ghost",
                type: "button",
                disabled: state.registroLoading,
                onClick: () => loadRegistroPanel(true),
              },
              svgIcon("i-refresh"),
              state.registroLoading ? "Actualizando…" : "Actualizar"
            ),
            h(
              "button",
              { class: "btn btn-ghost", type: "button", onClick: () => openRegistroRoute("login", "Registro") },
              svgIcon("i-external"),
              "Abrir Registro web"
            )
          )
        : null
    )
  );

  if (!hasRegistro()) {
    page.append(registroConnectPanel());
    return page;
  }
  if (state.registroLoading && !state.registro) {
    page.append(loadingBlock("Cargando tu Registro…"));
    return page;
  }
  if (state.registroError && !state.registro) {
    page.append(notice(state.registroError.message, "error"));
    page.append(
      h(
        "div",
        { class: "page-actions" },
        h(
          "button",
          { class: "btn btn-ghost", type: "button", onClick: () => loadRegistroPanel(true) },
          svgIcon("i-refresh"),
          "Reintentar"
        ),
        h(
          "button",
          { class: "btn btn-quiet", type: "button", onClick: handleRegistroLogout },
          "Desconectar Registro"
        )
      )
    );
    return page;
  }
  const panel = state.registro;
  if (!panel) {
    page.append(loadingBlock("Preparando tu Registro…"));
    return page;
  }

  page.append(registroProfileStrip(panel.student || {}));
  for (const warning of panel.warnings || []) {
    page.append(notice(warning, "warn"));
  }
  if (state.registroError) {
    page.append(notice(state.registroError.message, "error"));
  }
  if (panel.academic) {
    page.append(registroAcademicStats(panel.academic));
  }

  const items = panel.menu || [];
  const roots = items.filter((item) => item.parentId === 0);
  const childrenOf = (id) => items.filter((item) => item.parentId === id);
  const directRoots = roots.filter((root) => root.route);
  for (const root of roots) {
    if (root.route) continue;
    const children = childrenOf(root.id);
    if (!children.length) continue;
    page.append(
      h(
        "section",
        { class: "section", "aria-labelledby": `registro-group-${root.id}` },
        h(
          "div",
          { class: "section-head" },
          h("h2", { id: `registro-group-${root.id}` }, root.name)
        ),
        h("ul", { class: "tool-list" }, children.map((item) => registroMenuRow(item)))
      )
    );
  }
  if (directRoots.length) {
    page.append(
      h(
        "section",
        { class: "section", "aria-labelledby": "registro-group-otros" },
        h(
          "div",
          { class: "section-head" },
          h("h2", { id: "registro-group-otros" }, "Otros servicios")
        ),
        h("ul", { class: "tool-list" }, directRoots.map((item) => registroMenuRow(item)))
      )
    );
  }
  return page;
}

function viewRegistroPage(pageKey) {
  const meta = REGISTRO_PAGE_ROUTES[pageKey];
  const page = h("div", { class: "page" });
  page.append(h("a", { class: "back-link", href: "#/registro" }, svgIcon("i-back"), "Volver a Registro"));
  if (!meta) {
    page.append(notice("Esta página de Registro no está disponible en la vista nativa.", "error"));
    return page;
  }
  page.append(
    h(
      "div",
      { class: "page-head" },
      h(
        "div",
        {},
        h("h1", {}, meta.title),
        h("p", { class: "page-sub" }, "Datos leídos con la API oficial de Registro.")
      ),
      hasRegistro()
        ? h(
            "div",
            { class: "page-actions" },
            h(
              "button",
              { class: "btn btn-ghost", type: "button", onClick: () => loadRegistroPage(pageKey, true) },
              svgIcon("i-refresh"),
              "Actualizar"
            ),
            h(
              "button",
              { class: "btn btn-ghost", type: "button", onClick: () => openRegistroRoute(meta.route, meta.title) },
              svgIcon("i-external"),
              "Abrir en Registro web"
            )
          )
        : null
    )
  );
  if (!hasRegistro()) {
    page.append(registroConnectPanel());
    return page;
  }
  const entry = state.registroPages.get(pageKey);
  if (!entry || entry.status === "loading") {
    page.append(loadingBlock("Cargando la página de Registro…"));
    return page;
  }
  if (entry.status === "error") {
    page.append(notice(entry.error.message, "error"));
    page.append(
      h(
        "div",
        { class: "page-actions" },
        h(
          "button",
          { class: "btn btn-ghost", type: "button", onClick: () => loadRegistroPage(pageKey, true) },
          svgIcon("i-refresh"),
          "Reintentar"
        ),
        h(
          "button",
          { class: "btn btn-ghost", type: "button", onClick: () => openRegistroRoute(meta.route, meta.title) },
          svgIcon("i-external"),
          "Abrir en Registro web"
        )
      )
    );
    return page;
  }
  const renderers = {
    estado_cuenta: renderRegistroEstadoCuenta,
    detalle_costos: renderRegistroDetalleCostos,
    historial: renderRegistroHistorial,
    info_academica: renderRegistroInfoAcademica,
    clases_por_cursar: renderRegistroClasesPorCursar,
    vinculacion: renderRegistroVinculacion,
    distinciones: renderRegistroDistinciones,
    requisitos_graduacion: renderRegistroRequisitosGraduacion,
  };
  const renderer = renderers[pageKey];
  if (!renderer) {
    page.append(emptyBlock("Vista no disponible."));
    return page;
  }
  page.append(
    h(
      "div",
      { class: "page-actions export-bar" },
      h(
        "button",
        { class: "btn btn-gold btn-sm", type: "button", onClick: () => downloadRegistroPdf(pageKey, entry.data) },
        svgIcon("i-download"),
        "Descargar PDF"
      ),
      h(
        "button",
        { class: "btn btn-ghost btn-sm", type: "button", onClick: () => downloadRegistroCsv(pageKey, entry.data) },
        svgIcon("i-download"),
        "Descargar CSV"
      ),
      h("span", { class: "section-hint" }, "Se guarda en tu carpeta de Descargas.")
    )
  );
  page.append(renderer(entry.data));
  return page;
}

function renderRegistroEstadoCuenta(data) {
  const wrap = h("div", {});
  wrap.append(
    h(
      "section",
      { class: "stat-band", "aria-label": "Resumen de cuenta" },
      h(
        "div",
        { class: "stat" },
        h("p", { class: "stat-value" }, formatMoney(data.saldoFavor)),
        h("p", { class: "stat-label" }, "Saldo a favor disponible")
      ),
      h(
        "div",
        { class: "stat" },
        h("p", { class: "stat-value" }, data.proformaActiva ? "Activa" : "No activa"),
        h("p", { class: "stat-label" }, "Proforma")
      ),
      h(
        "div",
        { class: "stat" },
        h("p", { class: "stat-value" }, String((data.transacciones || []).length)),
        h("p", { class: "stat-label" }, "Movimientos registrados")
      ),
      h(
        "div",
        { class: "stat" },
        h("p", { class: "stat-value" }, String((data.servicios || []).length)),
        h("p", { class: "stat-label" }, "Servicios registrados")
      )
    )
  );
  wrap.append(
    dataSection(
      "Movimientos",
      dataTable(
        [
          { label: "Fecha", key: "fecha" },
          { label: "Tipo", key: "tipo" },
          { label: "Descripción", key: "descripcion" },
          { label: "Documento", key: "documento" },
          { label: "Débito", numeric: true, render: (row) => formatMoney(row.debito) },
          { label: "Crédito", numeric: true, render: (row) => formatMoney(row.credito) },
        ],
        data.transacciones,
        "Sin movimientos registrados."
      )
    )
  );
  if ((data.servicios || []).length) {
    wrap.append(
      dataSection(
        "Servicios",
        dataTable(
          [
            { label: "Fecha", key: "fecha" },
            { label: "Tipo", key: "tipoDocumento" },
            { label: "Descripción", key: "descripcion" },
            { label: "Documento", key: "documento" },
            { label: "Monto", numeric: true, render: (row) => formatMoney(row.monto) },
          ],
          data.servicios
        )
      )
    );
  }
  return wrap;
}

function renderRegistroDetalleCostos(data) {
  const wrap = h("div", {});
  if (data.periodo) {
    wrap.append(h("p", { class: "page-sub", style: "margin-bottom: 18px" }, `Último periodo de matrícula: ${data.periodo}`));
  }
  wrap.append(
    dataSection(
      "Acciones de matrícula",
      dataTable(
        [
          { label: "Código", key: "codigo" },
          { label: "Descripción", key: "descripcion" },
          { label: "Valor", numeric: true, render: (row) => formatMoney(row.valor) },
          {
            label: "Descuento",
            numeric: true,
            render: (row) =>
              row.valorDescuento !== null && row.valorDescuento !== undefined
                ? `${formatMoney(row.valorDescuento)} (${formatNumber(row.porcentajeDescuento)}%)`
                : "—",
          },
          { label: "A pagar", numeric: true, render: (row) => formatMoney(row.valorPagar) },
          { label: "Estado", key: "estado" },
        ],
        data.acciones,
        "Sin acciones de matrícula registradas."
      )
    )
  );
  wrap.append(
    dataSection(
      "Cuotas generadas",
      dataTable(
        [
          { label: "Documento", key: "documento" },
          { label: "Cuota", key: "cuota" },
          { label: "Monto", numeric: true, render: (row) => formatMoney(row.montoCuota) },
          { label: "Fecha máxima de pago", render: (row) => formatDateOnly(row.fechaMaximaPago) },
        ],
        data.cuotas,
        "Sin cuotas generadas."
      )
    )
  );
  wrap.append(
    dataSection(
      "Movimientos de la proforma",
      dataTable(
        [
          { label: "Fecha", key: "fecha" },
          { label: "Acción", key: "accion" },
          { label: "Código", key: "codigo" },
          { label: "Descripción", key: "descripcion" },
          { label: "Débito", numeric: true, render: (row) => formatMoney(row.debito) },
          { label: "Crédito", numeric: true, render: (row) => formatMoney(row.credito) },
        ],
        data.movimientos,
        "Sin movimientos de proforma."
      )
    )
  );
  return wrap;
}

function renderRegistroHistorial(data) {
  return periodGroups(
    data.registros,
    [
      { label: "Código", key: "codigo" },
      { label: "Materia", key: "materia" },
      { label: "Nota", numeric: true, key: "nota" },
      { label: "UV", numeric: true, key: "uv" },
      { label: "Estado", render: (row) => estadoBadge(row.estado) },
    ],
    "No hay registros en tu historial académico."
  );
}

function renderRegistroInfoAcademica(data) {
  const wrap = h("div", {});
  const resumen = data.resumen || {};
  wrap.append(
    h(
      "section",
      { class: "stat-band", "aria-label": "Resumen académico" },
      h(
        "div",
        { class: "stat" },
        h("p", { class: "stat-value" }, formatIndex(resumen.indiceGeneral)),
        h("p", { class: "stat-label" }, "Índice general")
      ),
      h(
        "div",
        { class: "stat" },
        h("p", { class: "stat-value" }, formatIndex(resumen.indiceGraduacion)),
        h("p", { class: "stat-label" }, "Índice de graduación")
      ),
      h(
        "div",
        { class: "stat" },
        h(
          "p",
          { class: "stat-value" },
          `${formatNumber(resumen.apbMatUV)} / ${formatNumber(resumen.planUV)}`
        ),
        h("p", { class: "stat-label" }, "UV aprobadas / plan")
      ),
      h(
        "div",
        { class: "stat" },
        h(
          "p",
          { class: "stat-value" },
          `${formatNumber(resumen.apbMatClases)} / ${formatNumber(resumen.planClases)}`
        ),
        h("p", { class: "stat-label" }, "Materias aprobadas / plan")
      ),
      h(
        "div",
        { class: "stat" },
        h(
          "p",
          { class: "stat-value" },
          `${formatNumber(resumen.porCursarClases)} · ${formatNumber(resumen.porCursarUV)} UV`
        ),
        h("p", { class: "stat-label" }, "Por cursar")
      )
    )
  );
  const materias = (data.materias || []).map((row) => ({ ...row, materia: row.nombre }));
  wrap.append(
    dataSection(
      "Materias",
      periodGroups(
        materias,
        [
          { label: "Código", key: "codigo" },
          { label: "Materia", key: "materia" },
          { label: "Nota", numeric: true, key: "nota" },
          { label: "UV", numeric: true, key: "uv" },
          { label: "Estado", render: (row) => estadoBadge(row.estado) },
        ],
        "No hay materias registradas."
      )
    )
  );
  return wrap;
}

function renderRegistroClasesPorCursar(data) {
  const wrap = h("div", {});
  if (data.alerta) {
    wrap.append(
      notice(
        "Registro muestra una alerta de matrícula para tu campus. Revisa el aviso completo en la página oficial.",
        "warn"
      )
    );
  }
  const clases = data.clases || [];
  if (!clases.length) {
    wrap.append(emptyBlock("No hay clases por cursar registradas."));
    return wrap;
  }
  wrap.append(
    h(
      "ul",
      { class: "class-list" },
      clases.map((clase) =>
        h(
          "li",
          { class: "class-item" },
          h(
            "div",
            { class: "class-head" },
            h("span", { class: "class-code" }, clase.codigo || "—"),
            h("span", { class: "class-name" }, clase.nombre || "Materia"),
            h(
              "span",
              { class: `badge ${clase.estado ? "is-ok" : "is-warn"}` },
              clase.estadoTexto || (clase.estado ? "Sí" : "No")
            )
          ),
          (clase.requisitos || []).length
            ? h(
                "ul",
                { class: "req-list" },
                clase.requisitos.map((req) =>
                  h(
                    "li",
                    { class: "req-item" },
                    h("span", { class: `badge ${req.cumple ? "is-ok" : "is-warn"}` }, req.cumple ? "Cumple" : "Pendiente"),
                    h("span", {}, req.nombre)
                  )
                )
              )
            : null
        )
      )
    )
  );
  return wrap;
}

function renderRegistroVinculacion(data) {
  const wrap = h("div", {});
  const requisito = data.requisito || {};
  const requeridas = Number(requisito.requisitoHoras) || 0;
  const total = Number(data.totalHoras) || 0;
  const percent = requeridas > 0 ? Math.min(100, Math.round((total / requeridas) * 100)) : 0;
  wrap.append(
    h(
      "section",
      { class: "stat-band", "aria-label": "Resumen de vinculación" },
      h(
        "div",
        { class: "stat" },
        h("p", { class: "stat-value" }, `${formatNumber(total)} / ${formatNumber(requeridas)}`),
        h("p", { class: "stat-label" }, "Horas acreditadas / requeridas")
      ),
      h(
        "div",
        { class: "stat" },
        h("p", { class: "stat-value" }, `${percent}%`),
        h("p", { class: "stat-label" }, "Progreso")
      ),
      h(
        "div",
        { class: "stat" },
        h("p", { class: "stat-value" }, `${formatNumber(requisito.maximoVoluntariado)} h`),
        h("p", { class: "stat-label" }, "Máximo de voluntariado")
      )
    )
  );
  wrap.append(
    h(
      "div",
      {
        class: "progress",
        role: "progressbar",
        "aria-valuemin": "0",
        "aria-valuemax": "100",
        "aria-valuenow": String(percent),
        "aria-label": "Progreso de horas de vinculación",
      },
      h("span", { class: "progress-fill", style: `width: ${percent}%` })
    )
  );
  if (requisito.carrera || requisito.centro) {
    wrap.append(
      h(
        "p",
        { class: "page-sub", style: "margin: 14px 0 22px" },
        [requisito.carrera, requisito.centro, requisito.anioIngreso ? `Ingreso ${requisito.anioIngreso}` : null]
          .filter(Boolean)
          .join(" · ")
      )
    );
  }
  wrap.append(
    dataSection(
      "Horas registradas",
      dataTable(
        [
          { label: "Periodo", key: "periodo" },
          { label: "Tipo", key: "tipo" },
          { label: "Clase", key: "clase" },
          { label: "Modalidad", key: "modalidad" },
          { label: "Horas", numeric: true, key: "horas" },
          { label: "Proyecto", key: "proyecto" },
        ],
        data.horas,
        "Todavía no hay horas de vinculación acreditadas."
      )
    )
  );
  return wrap;
}

function renderRegistroDistinciones(data) {
  return dataTable(
    [
      { label: "Código", key: "codigoCarrera" },
      { label: "Carrera", key: "nombreCarrera" },
      { label: "Rango requerido", key: "indiceRequerido" },
      { label: "Rango máximo", key: "indiceMaximo" },
    ],
    data.distinciones,
    "No hay distinciones académicas registradas para tu cuenta."
  );
}

function renderRegistroRequisitosGraduacion(data) {
  const expediente = data.expediente || {};
  const wrap = h("div", {});
  if (!expediente.existe) {
    wrap.append(emptyBlock("Todavía no aparece un expediente de requisitos de graduación para tu cuenta."));
    return wrap;
  }
  wrap.append(
    h(
      "div",
      { class: "notice", style: "align-items: center" },
      h(
        "span",
        { class: `badge ${expediente.completo ? "is-ok" : "is-warn"}` },
        expediente.completo ? "Expediente completo" : "Expediente en proceso"
      ),
      h("p", {}, expediente.nombreCarrera || expediente.codigoCarrera || "Tu expediente de graduación")
    )
  );
  if (expediente.mensaje) {
    wrap.append(h("p", { class: "lead-line" }, expediente.mensaje));
  }
  if (expediente.motivo && expediente.motivo !== expediente.mensaje) {
    wrap.append(h("p", { class: "page-sub", style: "margin: 10px 0 20px" }, expediente.motivo));
  }
  wrap.append(
    h(
      "dl",
      { class: "kv" },
      expediente.codigoCarrera ? h("dt", {}, "Código de carrera") : null,
      expediente.codigoCarrera ? h("dd", {}, expediente.codigoCarrera) : null,
      expediente.nombreCarrera ? h("dt", {}, "Carrera") : null,
      expediente.nombreCarrera ? h("dd", {}, expediente.nombreCarrera) : null
    )
  );
  return wrap;
}

function todayStamp() {
  const date = new Date();
  const pad = (value) => String(value).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

function registroExportAccount() {
  return state.registro?.student?.cuenta || "cuenta";
}

function registroExportSubtitle() {
  const student = state.registro?.student || {};
  return [
    student.nombre,
    student.cuenta ? `Cuenta ${student.cuenta}` : null,
    student.carrera,
    student.campus,
    `Generado el ${todayStamp()}`,
  ]
    .filter(Boolean)
    .join(" · ");
}

function csvCell(value) {
  const text = value === null || value === undefined ? "" : String(value);
  return /[";\r\n]/.test(text) ? `"${text.replace(/"/g, '""')}"` : text;
}

function csvRow(values) {
  return values.map(csvCell).join(";");
}

function csvNumber(value) {
  const number = Number(value);
  return Number.isFinite(number) ? String(number) : "";
}

function csvMoney(value) {
  const number = Number(value);
  return Number.isFinite(number) ? number.toFixed(2) : "";
}

function groupRowsByPeriodForExport(rows) {
  const groups = new Map();
  for (const row of rows || []) {
    const key = `${row.anio || ""}-${row.semestre || ""}`;
    if (!groups.has(key)) groups.set(key, []);
    groups.get(key).push(row);
  }
  return [...groups.entries()].sort((a, b) => {
    const [aYear, aSemester] = a[0].split("-").map(Number);
    const [bYear, bSemester] = b[0].split("-").map(Number);
    if ((bYear || 0) !== (aYear || 0)) return (bYear || 0) - (aYear || 0);
    return (bSemester || 0) - (aSemester || 0);
  });
}

function buildRegistroExport(pageKey, data) {
  const subtitle = registroExportSubtitle();
  if (pageKey === "estado_cuenta") {
    const transacciones = data.transacciones || [];
    const servicios = data.servicios || [];
    const sections = [
      {
        heading: "Resumen",
        lines: [
          `Saldo a favor disponible: ${formatMoney(data.saldoFavor)}`,
          `Proforma: ${data.proformaActiva ? "Activa" : "No activa"}`,
          `Movimientos registrados: ${transacciones.length}`,
          `Servicios registrados: ${servicios.length}`,
        ],
      },
      {
        heading: "Movimientos",
        lines: transacciones.map(
          (row) =>
            `${row.fecha} · ${row.tipo} · ${row.descripcion} · Doc. ${row.documento} · Débito ${formatMoney(row.debito)} · Crédito ${formatMoney(row.credito)}`
        ),
      },
    ];
    if (servicios.length) {
      sections.push({
        heading: "Servicios",
        lines: servicios.map(
          (row) =>
            `${row.fecha} · ${row.tipoDocumento} · ${row.descripcion} · Doc. ${row.documento} · ${formatMoney(row.monto)}`
        ),
      });
    }
    const csv = [
      "ESTADO DE CUENTA",
      csvRow(["Saldo a favor disponible", csvMoney(data.saldoFavor)]),
      csvRow(["Proforma", data.proformaActiva ? "Activa" : "No activa"]),
      "",
      "MOVIMIENTOS",
      csvRow(["Fecha", "Tipo", "Descripción", "Documento", "Débito", "Crédito"]),
      ...transacciones.map((row) =>
        csvRow([row.fecha, row.tipo, row.descripcion, row.documento, csvMoney(row.debito), csvMoney(row.credito)])
      ),
      ...(servicios.length
        ? [
            "",
            "SERVICIOS",
            csvRow(["Fecha", "Tipo", "Descripción", "Documento", "Monto"]),
            ...servicios.map((row) =>
              csvRow([row.fecha, row.tipoDocumento, row.descripcion, row.documento, csvMoney(row.monto)])
            ),
          ]
        : []),
    ].join("\r\n");
    return { baseName: "estado-de-cuenta", title: "Estado de Cuenta", subtitle, sections, csv };
  }

  if (pageKey === "detalle_costos") {
    const acciones = data.acciones || [];
    const cuotas = data.cuotas || [];
    const movimientos = data.movimientos || [];
    const sections = [
      {
        heading: "Resumen",
        lines: [`Periodo: ${data.periodo || "No disponible"}`, `Acciones: ${acciones.length} · Cuotas: ${cuotas.length} · Movimientos: ${movimientos.length}`],
      },
      {
        heading: "Acciones de matrícula",
        lines: acciones.map(
          (row) =>
            `${row.codigo} · ${row.descripcion} · Valor ${formatMoney(row.valor)} · Descuento ${
              row.valorDescuento !== null && row.valorDescuento !== undefined
                ? `${formatMoney(row.valorDescuento)} (${formatNumber(row.porcentajeDescuento)}%)`
                : "Sin descuento"
            } · A pagar ${formatMoney(row.valorPagar)} · Estado ${row.estado}`
        ),
      },
      {
        heading: "Cuotas generadas",
        lines: cuotas.map(
          (row) =>
            `Documento ${row.documento} · Cuota ${row.cuota} · ${formatMoney(row.montoCuota)} · Fecha máxima ${formatDateOnly(row.fechaMaximaPago) || "sin fecha"}`
        ),
      },
      {
        heading: "Movimientos de la proforma",
        lines: movimientos.map(
          (row) =>
            `${row.fecha} · ${row.accion} · ${row.codigo} · ${row.descripcion} · Débito ${formatMoney(row.debito)} · Crédito ${formatMoney(row.credito)}`
        ),
      },
    ];
    const csv = [
      "DETALLE DE COSTOS",
      csvRow(["Periodo", data.periodo || ""]),
      "",
      "ACCIONES DE MATRÍCULA",
      csvRow(["Código", "Descripción", "Valor", "Descuento", "A pagar", "Estado"]),
      ...acciones.map((row) =>
        csvRow([
          row.codigo,
          row.descripcion,
          csvMoney(row.valor),
          row.valorDescuento !== null && row.valorDescuento !== undefined ? csvMoney(row.valorDescuento) : "",
          csvMoney(row.valorPagar),
          row.estado,
        ])
      ),
      "",
      "CUOTAS GENERADAS",
      csvRow(["Documento", "Cuota", "Monto", "Fecha máxima de pago"]),
      ...cuotas.map((row) => csvRow([row.documento, row.cuota, csvMoney(row.montoCuota), formatDateOnly(row.fechaMaximaPago)])),
      "",
      "MOVIMIENTOS DE LA PROFORMA",
      csvRow(["Fecha", "Acción", "Código", "Descripción", "Débito", "Crédito"]),
      ...movimientos.map((row) => csvRow([row.fecha, row.accion, row.codigo, row.descripcion, csvMoney(row.debito), csvMoney(row.credito)])),
    ].join("\r\n");
    return { baseName: "detalle-de-costos", title: "Detalle de Costos", subtitle, sections, csv };
  }

  if (pageKey === "historial") {
    const registros = data.registros || [];
    const academic = state.registro?.academic;
    const groups = groupRowsByPeriodForExport(registros);
    const sections = [
      {
        heading: "Resumen",
        lines: [
          academic ? `Índice general: ${formatIndex(academic.indiceGeneral)} · Índice de graduación: ${formatIndex(academic.indiceGraduacion)}` : null,
          `Materias registradas: ${registros.length}`,
          `Periodos: ${groups.length}`,
        ].filter(Boolean),
      },
      ...groups.map(([period, rows]) => ({
        heading: `Periodo ${period}`,
        lines: rows.map(
          (row) => `${row.codigo} · ${row.materia} · Nota ${row.nota} · UV ${formatNumber(row.uv)} · Estado ${row.estado}`
        ),
      })),
    ];
    const csv = [
      csvRow(["Año", "Semestre", "Módulo", "Código", "Materia", "Nota", "UV", "Estado"]),
      ...registros.map((row) =>
        csvRow([row.anio, row.semestre, row.modulo, row.codigo, row.materia, row.nota, csvNumber(row.uv), row.estado])
      ),
    ].join("\r\n");
    return { baseName: "historial-academico", title: "Historial Académico", subtitle, sections, csv };
  }

  if (pageKey === "info_academica") {
    const resumen = data.resumen || {};
    const materias = data.materias || [];
    const groups = groupRowsByPeriodForExport(materias);
    const sections = [
      {
        heading: "Resumen académico",
        lines: [
          `Índice general: ${formatIndex(resumen.indiceGeneral)} · Índice de graduación: ${formatIndex(resumen.indiceGraduacion)}`,
          `UV aprobadas: ${formatNumber(resumen.apbMatUV)} de ${formatNumber(resumen.planUV)}`,
          `Materias aprobadas: ${formatNumber(resumen.apbMatClases)} de ${formatNumber(resumen.planClases)}`,
          `Por cursar: ${formatNumber(resumen.porCursarClases)} materias · ${formatNumber(resumen.porCursarUV)} UV`,
        ],
      },
      ...groups.map(([period, rows]) => ({
        heading: `Periodo ${period}`,
        lines: rows.map(
          (row) => `${row.codigo} · ${row.nombre} · Nota ${row.nota} · UV ${formatNumber(row.uv)} · Estado ${row.estado}`
        ),
      })),
    ];
    const csv = [
      "INFORMACIÓN ACADÉMICA",
      csvRow(["Índice general", formatIndex(resumen.indiceGeneral)]),
      csvRow(["Índice de graduación", formatIndex(resumen.indiceGraduacion)]),
      csvRow(["UV aprobadas", formatNumber(resumen.apbMatUV)]),
      csvRow(["UV del plan", formatNumber(resumen.planUV)]),
      csvRow(["Materias aprobadas", formatNumber(resumen.apbMatClases)]),
      csvRow(["Materias del plan", formatNumber(resumen.planClases)]),
      csvRow(["Materias por cursar", formatNumber(resumen.porCursarClases)]),
      csvRow(["UV por cursar", formatNumber(resumen.porCursarUV)]),
      "",
      "MATERIAS",
      csvRow(["Año", "Semestre", "Módulo", "Código", "Materia", "Nota", "UV", "Estado", "Sección"]),
      ...materias.map((row) =>
        csvRow([row.anio, row.semestre, row.modulo, row.codigo, row.nombre, row.nota, csvNumber(row.uv), row.estado, row.seccion])
      ),
    ].join("\r\n");
    return { baseName: "informacion-academica", title: "Información Académica", subtitle, sections, csv };
  }

  if (pageKey === "clases_por_cursar") {
    const clases = data.clases || [];
    const sections = [];
    if (data.alerta) {
      sections.push({ heading: "Aviso", lines: ["Registro muestra una alerta de matrícula para tu campus. Revisa el aviso en la página oficial."] });
    }
    sections.push(
      ...clases.map((clase) => ({
        heading: `${clase.codigo} · ${clase.nombre}`,
        lines: [
          `Estado: ${clase.estadoTexto || (clase.estado ? "Sí" : "No")}`,
          ...(clase.requisitos || []).map((req) => `${req.cumple ? "Cumple" : "Pendiente"}: ${req.nombre}`),
        ],
      }))
    );
    const csv = [
      csvRow(["Código", "Materia", "Estado", "Requisitos"]),
      ...clases.map((clase) =>
        csvRow([
          clase.codigo,
          clase.nombre,
          clase.estadoTexto || (clase.estado ? "Sí" : "No"),
          (clase.requisitos || []).map((req) => `${req.cumple ? "Cumple" : "Pendiente"}: ${req.nombre}`).join(" | "),
        ])
      ),
    ].join("\r\n");
    return { baseName: "clases-por-cursar", title: "Clases por Cursar", subtitle, sections, csv };
  }

  if (pageKey === "vinculacion") {
    const requisito = data.requisito || {};
    const horas = data.horas || [];
    const requeridas = Number(requisito.requisitoHoras) || 0;
    const total = Number(data.totalHoras) || 0;
    const percent = requeridas > 0 ? Math.min(100, Math.round((total / requeridas) * 100)) : 0;
    const sections = [
      {
        heading: "Resumen de vinculación",
        lines: [
          `Horas acreditadas: ${formatNumber(total)} de ${formatNumber(requeridas)}`,
          `Progreso: ${percent}%`,
          `Máximo de voluntariado: ${formatNumber(requisito.maximoVoluntariado)} horas`,
          [requisito.carrera, requisito.centro, requisito.anioIngreso ? `Ingreso ${requisito.anioIngreso}` : null].filter(Boolean).join(" · "),
        ].filter(Boolean),
      },
      {
        heading: "Horas registradas",
        lines: horas.map(
          (row) =>
            `${row.periodo || "Sin periodo"} · ${row.tipo} · ${row.clase || "Sin clase"} · ${row.modalidad || "Sin modalidad"} · ${formatNumber(row.horas)} h · ${row.proyecto}`
        ),
      },
    ];
    const csv = [
      "HORAS DE VINCULACIÓN",
      csvRow(["Horas acreditadas", csvNumber(total)]),
      csvRow(["Horas requeridas", csvNumber(requeridas)]),
      csvRow(["Progreso", `${percent}%`]),
      csvRow(["Máximo de voluntariado", csvNumber(requisito.maximoVoluntariado)]),
      "",
      csvRow(["Periodo", "Tipo", "Clase", "Modalidad", "Horas", "Proyecto"]),
      ...horas.map((row) => csvRow([row.periodo, row.tipo, row.clase, row.modalidad, csvNumber(row.horas), row.proyecto])),
    ].join("\r\n");
    return { baseName: "horas-de-vinculacion", title: "Requisitos de Vinculación", subtitle, sections, csv };
  }

  if (pageKey === "distinciones") {
    const distinciones = data.distinciones || [];
    const sections = [
      {
        heading: "Distinciones académicas",
        lines: distinciones.map(
          (row) =>
            `${row.nombreCarrera} (${row.codigoCarrera}) · Rango requerido: ${row.indiceRequerido} · Rango máximo: ${row.indiceMaximo}`
        ),
      },
    ];
    const csv = [
      csvRow(["Código de carrera", "Carrera", "Rango requerido", "Rango máximo"]),
      ...distinciones.map((row) => csvRow([row.codigoCarrera, row.nombreCarrera, row.indiceRequerido, row.indiceMaximo])),
    ].join("\r\n");
    return { baseName: "distinciones-academicas", title: "Distinciones Académicas", subtitle, sections, csv };
  }

  if (pageKey === "requisitos_graduacion") {
    const expediente = data.expediente || {};
    const sections = [
      {
        heading: "Expediente de graduación",
        lines: [
          `Expediente existe: ${expediente.existe ? "Sí" : "No"}`,
          `Estado: ${expediente.completo ? "Completo" : "En proceso"}`,
          expediente.nombreCarrera ? `Carrera: ${expediente.nombreCarrera} (${expediente.codigoCarrera || "sin código"})` : null,
          expediente.mensaje ? `Mensaje: ${expediente.mensaje}` : null,
          expediente.motivo && expediente.motivo !== expediente.mensaje ? `Motivo: ${expediente.motivo}` : null,
        ].filter(Boolean),
      },
    ];
    const csv = [
      csvRow(["Campo", "Valor"]),
      csvRow(["Expediente existe", expediente.existe ? "Sí" : "No"]),
      csvRow(["Estado", expediente.completo ? "Completo" : "En proceso"]),
      csvRow(["Carrera", expediente.nombreCarrera || ""]),
      csvRow(["Código de carrera", expediente.codigoCarrera || ""]),
      csvRow(["Mensaje", expediente.mensaje || ""]),
      csvRow(["Motivo", expediente.motivo || ""]),
    ].join("\r\n");
    return { baseName: "requisitos-de-graduacion", title: "Requisitos de Graduación", subtitle, sections, csv };
  }

  return null;
}

async function downloadRegistroCsv(pageKey, data) {
  const definition = buildRegistroExport(pageKey, data);
  if (!definition) return;
  try {
    const fileName = `${definition.baseName}-${registroExportAccount()}-${todayStamp()}.csv`;
    const file = await invoke("export_csv", { fileName, content: definition.csv });
    showToast(`Descargado en ${file.path}`);
  } catch (error) {
    showToast(errorText(error), "error");
  }
}

async function downloadRegistroPdf(pageKey, data) {
  const definition = buildRegistroExport(pageKey, data);
  if (!definition) return;
  try {
    const fileName = `${definition.baseName}-${registroExportAccount()}-${todayStamp()}.pdf`;
    const file = await invoke("export_pdf", {
      fileName,
      title: definition.title,
      subtitle: definition.subtitle,
      sections: definition.sections,
    });
    showToast(`Descargado en ${file.path}`);
  } catch (error) {
    showToast(errorText(error), "error");
  }
}

function loadingBlock(message) {
  return h(
    "div",
    { class: "loading", role: "status", "aria-live": "polite" },
    h("span", { class: "spinner", "aria-hidden": "true" }),
    h("span", {}, message)
  );
}

function emptyBlock(message, action) {
  return h("div", { class: "empty" }, h("p", {}, message), action || null);
}

function notice(message, tone = "warn") {
  return h(
    "div",
    {
      class: `notice${tone === "error" ? " is-error" : ""}`,
      role: tone === "error" ? "alert" : "status",
    },
    svgIcon("i-alert"),
    h("p", {}, message)
  );
}

function viewCanvas() {
  const page = h("div", { class: "page" });
  page.append(
    h(
      "div",
      { class: "page-head" },
      h(
        "div",
        {},
        h("h1", {}, "Canvas"),
        h(
          "p",
          { class: "page-sub" },
          "Tus cursos, pendientes y anuncios, leídos con la API oficial de Canvas."
        )
      ),
      hasToken()
        ? h(
            "div",
            { class: "page-actions" },
            h(
              "button",
              {
                class: "btn btn-ghost",
                type: "button",
                disabled: state.dashboardLoading,
                onClick: () => loadDashboard(true),
              },
              svgIcon("i-refresh"),
              state.dashboardLoading ? "Actualizando…" : "Actualizar"
            )
          )
        : null
    )
  );

  if (!hasToken()) {
    page.append(connectPanel("Conecta tu cuenta de Canvas"));
    return page;
  }

  if (state.dashboardLoading && !state.dashboard) {
    page.append(loadingBlock("Cargando tus cursos y pendientes…"));
    return page;
  }

  if (state.dashboardError && !state.dashboard) {
    page.append(notice(state.dashboardError.message, "error"));
    page.append(
      h(
        "div",
        { class: "page-actions" },
        h(
          "button",
          { class: "btn btn-ghost", type: "button", onClick: () => loadDashboard(true) },
          svgIcon("i-refresh"),
          "Reintentar"
        ),
        h("a", { class: "btn btn-ghost", href: "#/ajustes" }, "Revisar conexión")
      )
    );
    return page;
  }

  const dashboard = state.dashboard;
  if (!dashboard) {
    page.append(loadingBlock("Preparando tu Canvas…"));
    return page;
  }

  page.append(profileStrip(dashboard.profile));
  for (const warning of dashboard.warnings || []) {
    page.append(notice(warning, "warn"));
  }
  if (state.dashboardError) {
    page.append(notice(state.dashboardError.message, "error"));
  }

  const pending = pendingItems(dashboard);
  page.append(
    h(
      "div",
      { class: "canvas-grid" },
      h(
        "section",
        { "aria-labelledby": "courses-title" },
        h("h2", { id: "courses-title" }, `Cursos activos (${(dashboard.courses || []).length})`),
        (dashboard.courses || []).length
          ? h("ul", { class: "course-list" }, dashboard.courses.map((course) => courseRow(course)))
          : emptyBlock(
              "No aparecen cursos activos. Ábrelos en Canvas para revisar si están ocultos o restringidos.",
              h(
                "button",
                { class: "btn btn-ghost btn-sm", type: "button", onClick: () => openService("canvas") },
                "Abrir Canvas"
              )
            )
      ),
      h(
        "section",
        { "aria-labelledby": "pending-title" },
        h("h2", { id: "pending-title" }, "Pendientes y fechas"),
        pending.length
          ? h("ul", { class: "pending-list" }, pending.map((item) => pendingRow(item, dashboard)))
          : emptyBlock("Nada pendiente por ahora. Cuando haya tareas o eventos, aparecerán aquí.")
      )
    )
  );
  return page;
}

function assignmentStatus(assignment) {
  if (assignment.excused) return { label: "Excusada", tone: "neutral" };
  if (
    assignment.submission_state === "graded" ||
    (assignment.score !== null && assignment.score !== undefined)
  ) {
    return { label: "Calificada", tone: "ok" };
  }
  if (assignment.missing) return { label: "Faltante", tone: "warn" };
  if (assignment.late) return { label: "Entregada tarde", tone: "warn" };
  if (assignment.submission_state === "submitted") return { label: "Entregada", tone: "ok" };
  if (assignment.submission_state === "pending_review") return { label: "En revisión", tone: "neutral" };
  if (assignment.submission_state === "unsubmitted") {
    const due = parseDate(assignment.due_at);
    if (due && due.getTime() < Date.now()) return { label: "Vencida", tone: "warn" };
    return { label: "Sin entregar", tone: "neutral" };
  }
  return null;
}

function byDueAsc(a, b) {
  const aTime = parseDate(a.due_at ?? a.due)?.getTime() ?? Infinity;
  const bTime = parseDate(b.due_at ?? b.due)?.getTime() ?? Infinity;
  return aTime - bTime;
}

function assignmentRow(assignment) {
  const status = assignmentStatus(assignment);
  const due = parseDate(assignment.due_at);
  const gradeText =
    assignment.grade ??
    (assignment.score !== null && assignment.score !== undefined
      ? formatNumber(assignment.score)
      : null);
  return h(
    "li",
    { class: "task-row" },
    h(
      "div",
      { class: "task-main" },
      h("p", { class: "task-name" }, assignment.name),
      h(
        "div",
        { class: "task-meta" },
        h("span", {}, due ? `Entrega: ${formatDue(assignment.due_at)}` : "Sin fecha de entrega"),
        due ? h("span", {}, relativeDue(assignment.due_at)) : null,
        assignment.points_possible !== null && assignment.points_possible !== undefined
          ? h("span", {}, `${formatNumber(assignment.points_possible)} pts`)
          : null
      )
    ),
    h(
      "div",
      { class: "task-side" },
      status ? h("span", { class: `badge is-${status.tone}` }, status.label) : null,
      gradeText ? h("span", { class: "task-score" }, gradeText) : null,
      assignment.html_url
        ? h(
            "button",
            {
              class: "btn btn-ghost btn-sm",
              type: "button",
              onClick: () => openCanvasUrl(assignment.html_url),
            },
            "Abrir"
          )
        : null
    )
  );
}

function moduleItem(mod) {
  const items = mod.items || [];
  return h(
    "details",
    { class: "module" },
    h(
      "summary",
      {},
      svgIcon("i-chevron", "icon chev"),
      h("span", {}, mod.name),
      h(
        "span",
        { class: "module-count" },
        `${items.length} ${items.length === 1 ? "elemento" : "elementos"}`
      )
    ),
    h(
      "ul",
      { class: "module-items" },
      items.map((entry) => {
        const done = entry.completed === true;
        const indent = entry.indent ? `padding-left: ${6 + entry.indent * 16}px` : null;
        return h(
          "li",
          { class: `module-item${done ? " is-done" : ""}`, style: indent },
          done ? svgIcon("i-check", "icon icon-check") : null,
          h("span", { class: "module-kind" }, kindLabel(entry.kind)),
          h("span", { class: "module-title" }, entry.title),
          entry.html_url
            ? h(
                "button",
                {
                  class: "btn btn-ghost btn-sm",
                  type: "button",
                  onClick: () => openCanvasUrl(entry.html_url),
                },
                "Abrir"
              )
            : null
        );
      })
    )
  );
}

function announcementRow(announcement) {
  const posted = parseDate(announcement.posted_at);
  return h(
    "article",
    { class: "announce-row" },
    h(
      "div",
      { class: "announce-head" },
      h("h3", { class: "announce-title" }, announcement.title),
      announcement.html_url
        ? h(
            "button",
            {
              class: "btn btn-ghost btn-sm",
              type: "button",
              onClick: () => openCanvasUrl(announcement.html_url),
            },
            "Abrir"
          )
        : null
    ),
    posted ? h("p", { class: "announce-meta" }, dateFmtDateTime.format(posted)) : null,
    announcement.excerpt ? h("p", { class: "announce-excerpt" }, announcement.excerpt) : null
  );
}

function viewCourse(courseId) {
  const page = h("div", { class: "page" });
  page.append(h("a", { class: "back-link", href: "#/canvas" }, svgIcon("i-back"), "Volver a Canvas"));

  if (!hasToken()) {
    page.append(connectPanel("Conecta tu cuenta de Canvas"));
    return page;
  }

  const entry = state.courses.get(courseId);
  if (!entry || entry.status === "loading") {
    page.append(loadingBlock("Cargando el curso…"));
    return page;
  }
  if (entry.status === "error") {
    page.append(notice(entry.error.message, "error"));
    page.append(
      h(
        "div",
        { class: "page-actions" },
        h(
          "button",
          { class: "btn btn-ghost", type: "button", onClick: () => loadCourse(courseId, true) },
          svgIcon("i-refresh"),
          "Reintentar"
        )
      )
    );
    return page;
  }

  const course = entry.data;
  page.append(
    h(
      "header",
      { class: "course-hero" },
      h(
        "div",
        {},
        h("h1", {}, course.name),
        h(
          "p",
          { class: "meta" },
          [course.course_code, course.term].filter(Boolean).join(" · ") || "Curso de Canvas"
        )
      ),
      h(
        "div",
        { class: "page-actions" },
        gradeChip({ score: course.score, grade: course.grade }),
        h(
          "button",
          { class: "btn btn-ghost", type: "button", onClick: () => openCanvasUrl(course.html_url) },
          svgIcon("i-external"),
          "Abrir en Canvas"
        ),
        h(
          "button",
          { class: "btn btn-ghost", type: "button", onClick: () => loadCourse(courseId, true) },
          svgIcon("i-refresh"),
          "Actualizar"
        )
      )
    )
  );

  for (const warning of course.warnings || []) {
    page.append(notice(warning, "warn"));
  }

  const assignments = [...(course.assignments || [])].sort(byDueAsc);
  page.append(
    h(
      "section",
      { class: "detail-section", "aria-labelledby": "tasks-title" },
      h("h2", { id: "tasks-title" }, "Tareas"),
      assignments.length
        ? h("ul", { class: "task-list" }, assignments.map((assignment) => assignmentRow(assignment)))
        : emptyBlock("No hay tareas publicadas todavía.")
    )
  );

  const modules = [...(course.modules || [])].sort((a, b) => a.position - b.position);
  page.append(
    h(
      "section",
      { class: "detail-section", "aria-labelledby": "modules-title" },
      h("h2", { id: "modules-title" }, "Módulos"),
      modules.length
        ? h("div", { class: "module-list" }, modules.map((mod) => moduleItem(mod)))
        : emptyBlock("Este curso aún no tiene módulos.")
    )
  );

  const announcements = course.announcements || [];
  page.append(
    h(
      "section",
      { class: "detail-section", "aria-labelledby": "announce-title" },
      h("h2", { id: "announce-title" }, "Anuncios"),
      announcements.length
        ? h("div", { class: "announce-list" }, announcements.map((item) => announcementRow(item)))
        : emptyBlock("Sin anuncios recientes.")
    )
  );

  return page;
}

function viewAjustes() {
  const page = h("div", { class: "page" });
  page.append(
    h(
      "div",
      { class: "page-head" },
      h(
        "div",
        {},
        h("h1", {}, "Ajustes"),
        h("p", { class: "page-sub" }, "Conexiones con Portal y Canvas, privacidad y datos de la app.")
      )
    )
  );

  const registroConnected = hasRegistro();
  const registroStorage =
    state.hub?.registro?.storage === "keyring"
      ? "Llavero del sistema operativo"
      : state.hub?.registro?.storage === "file"
        ? "Archivo privado de la app"
        : "Sin guardar";
  const registroBlock = h(
    "section",
    { class: "settings-block", "aria-labelledby": "registro-settings" },
    h("h2", { id: "registro-settings" }, "Registro"),
    h(
      "dl",
      { class: "kv" },
      h("dt", {}, "Estado"),
      h("dd", {}, registroConnected ? "Conectada" : "Sin conectar"),
      h("dt", {}, "Sesión"),
      h("dd", {}, registroConnected ? registroStorage : "No hay sesión guardada")
    ),
    h(
      "p",
      {},
      "La sesión de Registro (cookies de registro.unitec.edu) se guarda en el llavero del sistema o en un archivo privado y solo se envía a registro.unitec.edu. Tu contraseña de Registro no se guarda."
    ),
    registroConnected
      ? h(
          "div",
          { class: "page-actions", style: "margin-top: 14px" },
          h("a", { class: "btn btn-ghost", href: "#/registro" }, "Ir a Registro"),
          h(
            "button",
            { class: "btn btn-quiet", type: "button", onClick: handleRegistroLogout },
            "Cerrar sesión de Registro"
          )
        )
      : h(
          "div",
          { class: "page-actions", style: "margin-top: 14px" },
          h("a", { class: "btn btn-ghost", href: "#/registro" }, "Ir a Registro"),
          h(
            "button",
            {
              class: "btn btn-ghost",
              type: "button",
              onClick: () => openRegistroRoute("login", "Registro"),
            },
            svgIcon("i-external"),
            "Abrir Registro web"
          )
        )
  );

  const portalConnected = hasPortal();
  const portalStorage =
    state.hub?.portal?.storage === "keyring"
      ? "Llavero del sistema operativo"
      : state.hub?.portal?.storage === "file"
        ? "Archivo privado de la app"
        : "Sin guardar";
  const portalBlock = h(
    "section",
    { class: "settings-block", "aria-labelledby": "portal-settings" },
    h("h2", { id: "portal-settings" }, "Portal UNITEC"),
    h(
      "dl",
      { class: "kv" },
      h("dt", {}, "Estado"),
      h("dd", {}, portalConnected ? "Conectada" : "Sin conectar"),
      h("dt", {}, "Sesión"),
      h("dd", {}, portalConnected ? portalStorage : "No hay sesión guardada")
    ),
    h(
      "p",
      {},
      "La sesión del Portal permite leer tus aplicaciones, perfil, reglamentos y recursos y abrirlos con tu acceso. Solo se envía a portal.unitec.edu."
    )
  );
  if (portalConnected) {
    portalBlock.append(
      h(
        "div",
        { class: "page-actions", style: "margin-top: 14px" },
        h(
          "button",
          { class: "btn btn-quiet", type: "button", onClick: handlePortalLogout },
          "Cerrar sesión del Portal"
        )
      )
    );
    const details = h("details", { class: "token-details" }, h("summary", {}, "Cambiar sessionID"));
    if (state.portalSessionError) {
      details.append(h("p", { class: "form-error", role: "alert" }, state.portalSessionError));
    }
    details.append(portalSessionForm("Guardar sessionID nuevo"));
    portalBlock.append(details);
  } else {
    if (state.portalSessionError) {
      portalBlock.append(
        h("p", { class: "form-error", role: "alert" }, state.portalSessionError)
      );
    }
    portalBlock.append(portalSessionForm("Guardar sessionID"));
    portalBlock.append(
      h(
        "div",
        { class: "page-actions", style: "margin-top: 14px" },
        h("a", { class: "btn btn-ghost", href: "#/portal" }, "Ver el Portal en la app"),
        h(
          "button",
          { class: "btn btn-ghost", type: "button", onClick: openPortalWeb },
          svgIcon("i-external"),
          "Abrir Portal web"
        )
      )
    );
    portalBlock.append(
      h(
        "p",
        { class: "fine" },
        "También puedes iniciar sesión en la ventana del Portal y usar «Usar la sesión de esa ventana» desde la pestaña Portal."
      )
    );
  }
  page.append(portalBlock);
  page.append(registroBlock);

  const connected = hasToken();
  const storageLabel =
    state.hub?.canvas?.storage === "keyring"
      ? "Llavero del sistema operativo"
      : state.hub?.canvas?.storage === "file"
        ? "Archivo privado de la app"
        : "Sin guardar";

  const canvasBlock = h(
    "section",
    { class: "settings-block", "aria-labelledby": "canvas-settings" },
    h("h2", { id: "canvas-settings" }, "Cuenta de Canvas"),
    h(
      "dl",
      { class: "kv" },
      h("dt", {}, "Estado"),
      h("dd", {}, connected ? "Conectada" : "Sin conectar"),
      h("dt", {}, "Credenciales"),
      h("dd", {}, connected ? storageLabel : "Sin credenciales guardadas")
    ),
    h(
      "p",
      {},
      "La sesión o el token de Canvas se envían solo a unitechonduras.instructure.com desde el proceso de Rust de la app. La interfaz nunca los vuelve a leer después de guardarlos."
    )
  );
  if (connected) {
    canvasBlock.append(
      h(
        "div",
        { class: "page-actions", style: "margin-top: 14px" },
        h("button", { class: "btn btn-quiet", type: "button", onClick: handleLogout }, "Desconectar Canvas")
      )
    );
    const details = h("details", { class: "token-details" }, h("summary", {}, "Cambiar token"));
    if (state.tokenError) {
      details.append(h("p", { class: "form-error", role: "alert" }, state.tokenError));
    }
    details.append(tokenForm("Guardar token nuevo"));
    canvasBlock.append(details);
  } else {
    canvasBlock.append(connectPanel("Conectar Canvas"));
  }
  page.append(canvasBlock);

  page.append(
    h(
      "section",
      { class: "settings-block", "aria-labelledby": "privacy-settings" },
      h("h2", { id: "privacy-settings" }, "Qué guarda esta app"),
      h(
        "p",
        {},
        "Las sesiones de Portal, Registro y Canvas se guardan en el llavero del sistema o en un archivo privado de la app y se aplican a sus ventanas web. Cerrar sesión desde aquí borra las cookies correspondientes; cada servicio guarda su sesión por separado."
      ),
      h(
        "p",
        {},
        "No hay telemetría ni servidores propios. Las únicas conexiones son a los sitios oficiales de UNITEC y a la API de unitechonduras.instructure.com."
      )
    )
  );

  page.append(
    h(
      "section",
      { class: "settings-block", "aria-labelledby": "about-settings" },
      h("h2", { id: "about-settings" }, "Acerca de"),
      h(
        "dl",
        { class: "kv" },
        h("dt", {}, "Versión"),
        h("dd", {}, state.hub?.version || "0.1.0"),
        h("dt", {}, "Tecnología"),
        h("dd", {}, "Rust + Tauri 2")
      ),
      h(
        "p",
        {},
        "UNITEC Hub es un cliente personal no oficial. No está afiliado a UNITEC, CEUTEC ni Instructure. Los nombres y marcas pertenecen a sus dueños."
      )
    )
  );

  return page;
}

async function init() {
  if (!location.hash) {
    history.replaceState(null, "", "#/inicio");
  }
  state.route = parseRoute();
  window.addEventListener("hashchange", onRouteChange);
  await refreshHub();
  render();
  ensureDataForRoute();
}

init();
