"use strict";
const $ = (s) => document.querySelector(s);
const icon = (name) => `<svg><use href="#i-${name}"/></svg>`;
// Los títulos pueden venir del nombre de una ventana: nunca se insertan tal cual.
const esc = (s) => String(s).replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

// ---------- Idioma ----------
/** Los textos se escriben en español en su sitio; aquí está su traducción. */
const ENGLISH = {
  "Inicio": "Home", "Biblioteca": "Library", "Favoritos": "Favorites", "Ajustes": "Settings",
  "Compactar": "Collapse", "Compactar la barra": "Collapse the sidebar", "Desplegar la barra": "Expand the sidebar",
  "Atrás": "Back", "Adelante": "Forward", "Buscar clips o juegos": "Search clips or games",
  "Minimizar": "Minimize", "Maximizar": "Maximize", "Restaurar": "Restore", "Cerrar": "Close", "Cerrar (sigue grabando)": "Close (keeps recording)",
  "Retroceder 5 segundos": "Back 5 seconds", "Clip anterior": "Previous clip", "Clip siguiente": "Next clip", "Repetir": "Repeat",
  "Posición": "Position", "Volumen": "Volume", "Reproducir": "Play", "Pausar": "Pause", "Activar sonido": "Unmute", "Silenciar": "Mute",
  "Reducir": "Shrink", "Ampliar": "Expand", "Favorito": "Favorite",
  "Añadir a favoritos": "Add to favorites", "Quitar de favoritos": "Remove from favorites", "Editar": "Edit", "Descargar": "Download",
  "Copiar enlace": "Copy link", "Borrar": "Delete",
  "Editar clip": "Edit clip", "Título": "Title", "Juego": "Game", "Cancelar": "Cancel", "Guardar": "Save",
  "Hoy": "Today", "Ayer": "Yesterday", "Buenos días": "Good morning", "Buenas tardes": "Good afternoon", "Buenas noches": "Good evening",
  "Todos": "All", "Sin juego": "No game", "Recientes": "Recent", "Resultados": "Results",
  "Pulsa {0} mientras juegas para guardar tu primer clip.": "Press {0} while you play to save your first clip.",
  "Ningún clip coincide con la búsqueda.": "No clips match your search.",
  "Marca un clip con el corazón para tenerlo aquí.": "Tap the heart on a clip to keep it here.",
  "Grabando": "Recording", "En pausa": "Paused", "Sin grabar": "Not recording", "Empezando…": "Starting…",
  "Pausar la grabación": "Pause recording", "Reanudar la grabación": "Resume recording", "Pulsa para reanudar": "Click to resume",
  "{0} guarda los últimos {1}\u00a0s": "{0} saves the last {1}\u00a0s",
  "Atajo": "Shortcut", "Haz clic y pulsa la tecla que quieras": "Click, then press any key",
  "Guardará un clip cada vez que la pulses, también al escribir": "It will save a clip every time you press it, even while typing",
  "Duración del clip": "Clip length", "Más segundos ocupan más RAM": "Longer clips use more RAM",
  "{0} segundos": "{0} seconds", "1 minuto": "1 minute", "{0} minutos": "{0} minutes",
  "Calidad": "Quality", "Unos {0} MB por clip": "About {0} MB per clip",
  "Codificador": "Encoder", "Automático": "Automatic", "Procesador": "Processor", "Tarjeta gráfica": "Graphics card",
  "Tarjeta gráfica (VAAPI)": "Graphics card (VAAPI)", "Tarjeta gráfica (VAAPI de bajo consumo)": "Graphics card (low-power VAAPI)",
  "Pantalla": "Display", "La principal": "Primary display", "Idioma": "Language",
  "Tema": "Theme", "Colores de tus clips": "Your clips' colors", "Grafito": "Graphite", "Noche": "Night", "Brasa": "Ember",
  "Océano": "Ocean", "Bosque": "Forest", "Aurora": "Aurora",
  "Grabar mi micrófono": "Record my microphone", "Sonido al guardar": "Sound when saving", "Animaciones": "Animations", "Aunque el sistema las tenga desactivadas": "Even if the system has them turned off",
  "Grabar al iniciar sesión": "Record when I log in",
  "Enlaces en la red de casa": "Links on your home network", "Si no, solo se abren en este equipo": "Otherwise they only open on this computer",
  "Carpeta de los clips": "Clips folder", "Cambiar": "Change", "Elegir": "Choose", "Pulsa una tecla…": "Press a key…",
  "Las teclas de acento no se pueden usar": "Accent keys cannot be used",
  "Los clips nuevos irán ahí. Los anteriores siguen en su sitio.": "New clips will go there. Earlier ones stay where they are.",
  "No se puede reproducir este clip": "This clip cannot be played", "La acción ha fallado": "The action failed",
  "fastclips no responde": "fastclips is not responding",
  "Clip borrado": "Clip deleted", "Clip borrado; también se quitará de internet": "Clip deleted; it will be taken offline too",
  "Enlaces públicos": "Public links", "Configurar": "Set up", "Subir a internet": "Upload", "Cancelar la subida": "Cancel upload",
  "Quitar de internet": "Take offline", "Quitar": "Take offline", "Copiar": "Copy", "Enlace público copiado": "Public link copied",
  "Enlace público listo": "Public link ready", "El enlace público dejará de funcionar": "The public link will stop working",
  "Ya no está en internet": "No longer online", "No se pudo subir: {0}": "Could not upload: {0}", "En espera": "Waiting",
  "Para compartir clips con quien quieras, con el equipo apagado": "Share clips with anyone, even with this computer off",
  "Conectado a {0}": "Connected to {0}", "Conectado. Cada clip tiene ahora un botón para subirlo.": "Connected. Each clip now has an upload button.",
  "Los clips que elijas se suben a tu propio espacio, compatible con S3 (por ejemplo, Cloudflare R2). Cualquiera con el enlace podrá verlos.":
    "The clips you choose are uploaded to your own S3-compatible bucket (for example, Cloudflare R2). Anyone with the link can watch them.",
  "Dirección S3 con el nombre del espacio": "S3 address with the bucket name", "Dirección pública": "Public address",
  "ID de clave de acceso": "Access key ID", "Clave secreta": "Secret key", "Guardada; escribe otra para cambiarla": "Saved; type another to change it",
  "Desconectar": "Disconnect", "Comprobar y guardar": "Check and save", "Comprobando…": "Checking…",
  "Desconectado. Lo ya subido sigue en internet.": "Disconnected. Anything already uploaded stays online.", "Deshacer": "Undo", "En Descargas: {0}": "In Downloads: {0}", "Enlace copiado": "Link copied",
  "Espacio": "Space", "Intro": "Enter", "Retroceso": "Backspace", "Supr": "Delete", "Tecla Inicio": "Home", "Fin": "End",
  "Re Pág": "Page Up", "Av Pág": "Page Down", "Pausa": "Pause", "Impr Pant": "Print Screen", "Bloq Despl": "Scroll Lock", "Menú": "Menu",
  "Flecha arriba": "Up arrow", "Flecha abajo": "Down arrow", "Flecha izquierda": "Left arrow", "Flecha derecha": "Right arrow",
  "Num Intro": "Num Enter",
};
let language = document.documentElement.lang;
/** Traduce un texto y rellena sus huecos: {0}, {1}… */
const t = (text, ...values) =>
  ((language === "en" && ENGLISH[text]) || text).replace(/\{(\d)\}/g, (_, i) => values[i]);

/** Textos fijos de la página, con su original en español. */
let fixed = null;
function translatePage() {
  if (!fixed) {
    fixed = [];
    const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    while (walk.nextNode()) {
      const text = walk.currentNode;
      if (ENGLISH[text.data.trim()]) fixed.push([text.data.trim(), (value) => (text.data = value)]);
    }
    for (const name of ["title", "aria-label", "placeholder"])
      for (const element of document.querySelectorAll(`[${name}]`))
        fixed.push([element.getAttribute(name), (value) => element.setAttribute(name, value)]);
  }
  document.documentElement.lang = language;
  for (const [text, put] of fixed) put(t(text));
}

/** Nombre legible de un atajo guardado como «Ctrl+ArrowUp». */
const KEY_NAMES = {
  Space: "Espacio", Enter: "Intro", Backspace: "Retroceso", Delete: "Supr", Home: "Tecla Inicio", End: "Fin",
  PageUp: "Re Pág", PageDown: "Av Pág", Pause: "Pausa", PrintScreen: "Impr Pant", ScrollLock: "Bloq Despl", ContextMenu: "Menú",
  ArrowUp: "Flecha arriba", ArrowDown: "Flecha abajo", ArrowLeft: "Flecha izquierda", ArrowRight: "Flecha derecha",
  NumpadAdd: "Num +", NumpadSubtract: "Num -", NumpadMultiply: "Num *", NumpadDivide: "Num /", NumpadDecimal: "Num .", NumpadEnter: "Num Intro",
};
const keyName = (shortcut) =>
  shortcut.replace(/[A-Za-z0-9]+$/, (key) => (KEY_NAMES[key] ? t(KEY_NAMES[key]) : key.replace(/^Numpad(\d)$/, "Num $1")));

const THEMES = {
  clips: "Colores de tus clips", grafito: "Grafito", noche: "Noche", brasa: "Brasa",
  oceano: "Océano", bosque: "Bosque", aurora: "Aurora",
};
const NO_GAME = "Sin juego";
const VIEWS = {
  inicio: ["home", "Inicio"],
  biblioteca: ["lib", "Biblioteca"],
  favoritos: ["heart", "Favoritos"],
  ajustes: ["gear", "Ajustes"],
};

let state = null;
let history = ["inicio"];
let at = 0;
let game = null; // null = todos
let current = null; // id del clip abierto
let big = false;
const video = $("#video");

// ---------- Movimiento ----------
const reduced = matchMedia("(prefers-reduced-motion: reduce)");
/** Manda lo elegido en Ajustes; si no se ha tocado, lo que diga el sistema. */
const moving = () => state?.config.animations ?? !reduced.matches;
const renderMotion = () => document.documentElement.classList.toggle("motion", moving());
reduced.addEventListener("change", renderMotion);
/** Arranca rápido y frena con suavidad, como macOS. */
const GLIDE = "cubic-bezier(.32,.72,0,1)";

function animate(element, frames, duration = 420, easing = GLIDE) {
  return moving() ? element.animate(frames, { duration, easing }) : null;
}

const box = (element) => element.getBoundingClientRect();
const flights = new WeakMap();
/** Corta el vuelo anterior para poder medir el sitio definitivo. */
function land(element) {
  flights.get(element)?.cancel();
  flights.delete(element);
}

/** Mueve un elemento ya colocado (en `to`) desde el sitio que ocupaba antes. */
function fly(element, from, duration, radius, to) {
  if (!to) {
    land(element);
    to = box(element);
  }
  if (!from.width || !to.width) return;
  const [w, h] = [from.width / to.width, from.height / to.height];
  // Respecto al centro: cambiar `transformOrigin` obligaría a repintar en cada fotograma.
  const x = from.left + from.width / 2 - to.left - to.width / 2;
  const y = from.top + from.height / 2 - to.top - to.height / 2;
  if (Math.abs(x) + Math.abs(y) < 1 && Math.abs(w - 1) < 0.01) return;
  const flight = animate(element, [{ transform: `translate(${x}px,${y}px) scale(${w},${h})` }, { transform: "none" }], duration);
  if (flight) flights.set(element, flight);
  // La escala también agranda las esquinas: se compensa al salir. Va aparte para
  // que el movimiento lo siga haciendo la GPU.
  if (radius) animate(element, [{ borderRadius: `${radius / w}px` }, { borderRadius: getComputedStyle(element).borderRadius }], duration);
}

const cards = () => new Map([...document.querySelectorAll(".card")].map((c) => [c.dataset.key, c]));
const places = () => new Map([...cards()].map(([key, card]) => [key, box(card)]));
const visible = (r) => r.bottom > 0 && r.top < innerHeight && r.right > 0 && r.left < innerWidth;

/** Lo que sigue se desliza a su nuevo sitio y lo nuevo aparece. */
function settle(before) {
  // Primero se mide todo y luego se anima: alternar obliga a recolocar la página cada vez.
  const all = [...cards()];
  all.forEach(([, card]) => land(card));
  const now = all.map(([key, card]) => [card, before.get(key), box(card)]);
  for (const [card, old, to] of now) {
    if (!visible(to) && !(old && visible(old))) continue;
    if (old) fly(card, old, undefined, 0, to);
    else animate(card, [{ opacity: 0, transform: "scale(.86)" }, { opacity: 1, transform: "none" }]);
  }
}

// ---------- Fondo de cristal ----------
/** Color medio de una imagen, en el que cuentan más los píxeles más vivos. */
function dominant(data) {
  const sum = [0, 0, 0];
  let total = 0;
  for (let i = 0; i < data.length; i += 4) {
    const rgb = [data[i], data[i + 1], data[i + 2]];
    const weight = (Math.max(...rgb) - Math.min(...rgb)) ** 2;
    total += weight;
    rgb.forEach((v, k) => (sum[k] += v * weight));
  }
  // Casi en blanco y negro: el naranja del icono.
  if (total / (data.length / 4) < 60) return "#f93814";
  return `rgb(${sum.map((v) => Math.round(v / total)).join(" ")})`;
}

let ambientKey = "";
/** Tiñe el fondo con un clip. Difumina 96x54 píxeles una vez y luego es una imagen fija. */
async function ambient() {
  document.body.dataset.theme = state.config.theme;
  const c = state.config.theme === "clips" && ((current !== null && clip(current)) || state.clips[0]);
  const key = c ? String(c.id) : "";
  if (key === ambientKey) return;
  ambientKey = key;
  const layer = $("#ambient");
  if (!c) {
    for (const canvas of [...layer.children]) {
      const fade = animate(canvas, [{ opacity: 1 }, { opacity: 0 }], 500, "ease");
      if (fade) await fade.finished.catch(() => {});
      canvas.remove();
    }
    return;
  }
  const image = new Image();
  image.src = `/api/clips/${c.id}/thumb`;
  try {
    await image.decode();
  } catch {
    return;
  }
  if (ambientKey !== key) return;
  const canvas = document.createElement("canvas");
  [canvas.width, canvas.height] = [96, 54];
  const context = canvas.getContext("2d", { willReadFrequently: true });
  // Solo el centro: los juegos en 4:3 dejan franjas negras a los lados.
  const [w, h] = [image.naturalWidth, image.naturalHeight];
  context.drawImage(image, w * 0.15, h * 0.08, w * 0.7, h * 0.84, 0, 0, 96, 54);
  const pixels = context.getImageData(0, 0, 96, 54);
  for (let pass = 0; pass < 3; pass++) {
    blur(pixels.data, 96, 54, 4, 96 * 4, 9);
    blur(pixels.data, 54, 96, 96 * 4, 4, 9);
  }
  document.body.style.setProperty("--clip", dominant(pixels.data));
  // Al difuminar se apagan los colores: se recupera algo de viveza.
  for (let i = 0; i < pixels.data.length; i += 4) {
    const grey = (pixels.data[i] + pixels.data[i + 1] + pixels.data[i + 2]) / 3;
    for (let k = i; k < i + 3; k++) pixels.data[k] = grey + (pixels.data[k] - grey) * 1.5;
  }
  context.putImageData(pixels, 0, 0);
  layer.append(canvas);
  const old = [...layer.children].slice(0, -1);
  const fade = animate(canvas, [{ opacity: 0 }, { opacity: 1 }], 700, "ease");
  if (fade) await fade.finished.catch(() => {});
  old.forEach((o) => o.remove());
}

/** Media móvil de radio `r` sobre `lines` líneas de `length` píxeles. */
function blur(data, length, lines, step, stride, r) {
  const copy = new Float32Array(length);
  for (let line = 0; line < lines; line++) {
    for (let channel = 0; channel < 3; channel++) {
      const start = line * stride + channel;
      for (let i = 0; i < length; i++) copy[i] = data[start + i * step];
      const pick = (i) => copy[Math.min(length - 1, Math.max(0, i))];
      let sum = 0;
      for (let i = -r; i <= r; i++) sum += pick(i);
      for (let i = 0; i < length; i++) {
        data[start + i * step] = sum / (2 * r + 1);
        sum += pick(i + r + 1) - pick(i - r);
      }
    }
  }
}

// ---------- Servidor ----------
async function api(method, path, body) {
  const response = await fetch(`/api/${path}`, {
    method,
    headers: { "x-fast-clip": "1", "content-type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  if (!response.ok) throw new Error((await response.text()) || t("La acción ha fallado"));
  return response.status === 204 ? null : response.json();
}

async function attempt(work) {
  try {
    return await work();
  } catch (error) {
    toast(error instanceof TypeError ? t("fastclips no responde") : error.message);
    return undefined;
  }
}

/** Avisa de las subidas que acaban, bien o mal, desde el estado anterior. */
function announce(before) {
  for (const [id, { error }] of Object.entries(before?.uploads ?? {})) {
    if (error) continue;
    const now = state.uploads[id];
    const url = clip(Number(id))?.online;
    if (now?.error) toast(t("No se pudo subir: {0}", now.error));
    else if (!now && url) toast(t("Enlace público listo"), () => toast(copy(url) ? t("Enlace público copiado") : url), "Copiar");
  }
}

async function refresh() {
  const before = state;
  state = await api("GET", "state");
  announce(before);
  if (state.config.language !== language) {
    language = state.config.language;
    translatePage();
  }
  loadVolume();
  if (current !== null && !clip(current)) close();
  render();
}

// ---------- Datos ----------
const clip = (id) => state.clips.find((c) => c.id === id);
const gameOf = (c) => c.game || t(NO_GAME);
const time = (s) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;

function date(seconds) {
  const d = new Date(seconds * 1000);
  const midnight = new Date();
  midnight.setHours(0, 0, 0, 0);
  const hour = d.toLocaleTimeString(language, { hour: "2-digit", minute: "2-digit", hourCycle: "h23" });
  if (d >= midnight) return `${t("Hoy")}, ${hour}`;
  midnight.setDate(midnight.getDate() - 1);
  if (d >= midnight) return `${t("Ayer")}, ${hour}`;
  const options = { day: "numeric", month: "short" };
  if (d.getFullYear() !== new Date().getFullYear()) options.year = "numeric";
  return `${d.toLocaleDateString(language, options)}, ${hour}`;
}

function greeting() {
  const hour = new Date().getHours();
  // En inglés la mañana acaba a las 12 y la tarde, a las 18.
  const [noon, night] = language === "en" ? [12, 18] : [14, 21];
  return t(hour < 6 || hour >= night ? "Buenas noches" : hour < noon ? "Buenos días" : "Buenas tardes");
}

/** Subida en marcha de un clip, si la hay. */
const uploading = (c) => (state.uploads[c.id] && !state.uploads[c.id].error ? state.uploads[c.id] : null);

// ---------- Pintado ----------
/** Marca sobre la miniatura: progreso de la subida o que ya está en internet. */
function net(c) {
  const upload = uploading(c);
  if (upload) return `<i class="net">${icon("cloud")}${upload.percent === null ? t("En espera") : `${upload.percent} %`}</i>`;
  return c.online ? `<i class="net">${icon("globe")}</i>` : "";
}
function card(c, section) {
  const actions = [
    ["favorite", "heart", c.favorite ? "Quitar de favoritos" : "Añadir a favoritos"],
    ["edit", "pen", "Editar"],
    ["download", "down", "Descargar"],
    ["share", "link", "Copiar enlace"],
    ...(uploading(c) ? [["offline", "close", "Cancelar la subida"]]
      : c.online ? [["offline", "globe", "Quitar de internet"]]
      : state.cloud ? [["upload", "cloud", "Subir a internet"]] : []),
    ["delete", "bin", "Borrar"],
  ];
  return `<div class="card${c.id === current ? " on" : ""}" data-key="${section}-${c.id}">
    <button class="open" data-open="${c.id}">
      <span class="thumb"><img src="/api/clips/${c.id}/thumb" alt="" loading="lazy" decoding="async"><i>${time(c.duration)}</i>${net(c)}</span>
      <span class="t">${esc(c.title)}</span><span class="s">${esc(gameOf(c))} · ${date(c.created_at)}</span>
    </button>
    <div class="acts">${actions
      .map(([action, name, label]) =>
        `<button data-act="${action}" data-id="${c.id}"${action === "favorite" && c.favorite ? ' class="fav"' : ""} title="${t(label)}" aria-label="${t(label)}">${icon(name)}</button>`)
      .join("")}</div>
  </div>`;
}
const row = (title, clips) =>
  clips.length ? `<section><h2>${t(title)}</h2><div class="row">${clips.map((c) => card(c, title)).join("")}</div></section>` : "";
const grid = (clips, empty) =>
  clips.length ? `<div class="grid">${clips.map((c) => card(c, "grid")).join("")}</div>` : `<p class="empty">${t(empty)}</p>`;

function filters() {
  const games = [...new Set(state.clips.map(gameOf))].sort((a, b) => (a === t(NO_GAME)) - (b === t(NO_GAME)) || a.localeCompare(b));
  if (game !== null && !games.includes(game)) game = null;
  if (games.length < 2) return '<div class="filters"></div>';
  const pill = (value, label) =>
    `<button class="pill" data-game="${esc(value ?? "")}" ${value === null ? "data-all" : ""} aria-pressed="${value === game}">${esc(label)}</button>`;
  return `<div class="filters">${pill(null, t("Todos"))}${games.map((g) => pill(g, g)).join("")}</div>`;
}

const search = () => $("#q").value.trim().toLowerCase();
const filtered = () =>
  state.clips.filter(
    (c) => (game === null || gameOf(c) === game) && (!search() || `${c.title} ${gameOf(c)}`.toLowerCase().includes(search())),
  );
/** Clips en el orden en que se ven, para pasar de uno a otro. */
function playlist() {
  const clips = filtered().filter((c) => history[at] !== "favoritos" || search() || c.favorite);
  return clips.some((c) => c.id === current) ? clips : state.clips;
}

function clipsPage() {
  const name = history[at];
  const pills = filters();
  const query = search();
  const clips = filtered();
  const favorites = clips.filter((c) => c.favorite);
  const first = t("Pulsa {0} mientras juegas para guardar tu primer clip.", esc(keyName(state.config.hotkey)));
  if (query) return `<h1>${t("Resultados")}</h1>${pills}${grid(clips, "Ningún clip coincide con la búsqueda.")}`;
  if (name === "biblioteca") return `<h1>${t("Biblioteca")}</h1>${pills}${grid(clips, first)}`;
  if (name === "favoritos") return `<h1>${t("Favoritos")}</h1>${pills}${grid(favorites, "Marca un clip con el corazón para tenerlo aquí.")}`;
  return `<h1>${greeting()}</h1>${pills}${clips.length ? row("Recientes", clips.slice(0, 12)) + row("Favoritos", favorites) : `<p class="empty">${first}</p>`}`;
}

const QUALITIES = [[1080, 60, 20], [1080, 60, 18], [1080, 60, 15], [720, 60, 10]];
function settingsPage() {
  const c = state.config;
  const select = (key, title, note, options, value) => {
    if (!options.some(([v]) => v === value)) options.unshift([value, value]);
    return `<label><span>${t(title)}<small>${note}</small></span><span class="sel"><select class="pill" data-set="${key}">${options
      .map(([v, label]) => `<option value="${esc(v)}"${v === value ? " selected" : ""}>${esc(label)}</option>`)
      .join("")}</select></span></label>`;
  };
  const toggle = (key, title, note, on) =>
    `<label><span>${t(title)}<small>${note}</small></span><input type="checkbox" data-set="${key}"${on ? " checked" : ""}></label>`;
  // Una tecla de escribir, sin Ctrl ni Alt, también se pulsa en el chat.
  const typed = !/(Ctrl|Alt|Super)\+/.test(c.hotkey) && /(^|\+)(.|Space|Enter|Tab|Backspace|Delete|Arrow\w+|Numpad\w+)$/u.test(c.hotkey);
  const note = typed ? t("Guardará un clip cada vez que la pulses, también al escribir") : t("Haz clic y pulsa la tecla que quieras");
  // «Nvidia · 1920x1080 · 60 FPS»: solo se traduce quién codifica.
  const [who, ...rest] = (state.status.detail ?? "").split(" · ");
  const seconds = [15, 30, 60, 120, 300].map((s) => [String(s), s < 60 ? t("{0} segundos", s) : s === 60 ? t("1 minuto") : t("{0} minutos", s / 60)]);
  const label = ([h, f, b]) => `${h}p · ${f} FPS · ${b} Mbps`;
  const quality = [c.height, c.fps, c.bitrate_mbps];
  const qualities = QUALITIES.map((q) => [q.join(","), label(q)]);
  if (!qualities.some(([v]) => v === quality.join(","))) qualities.unshift([quality.join(","), label(quality)]);
  const megabytes = Math.round((c.buffer_seconds * c.bitrate_mbps) / 8);
  const monitors = [["", t("La principal")], ...state.monitors.map((m) => [m.name, m.name])];
  return `<h1>${t("Ajustes")}</h1><div class="set">
    <div class="line"><span>${t("Atajo")}<small>${note}</small></span><button class="pill" id="bind">${esc(keyName(c.hotkey))}</button></div>
    ${select("buffer_seconds", "Duración del clip", t("Más segundos ocupan más RAM"), seconds, String(c.buffer_seconds))}
    ${select("quality", "Calidad", t("Unos {0} MB por clip", megabytes), qualities, quality.join(","))}
    ${select("encoder", "Codificador", esc([t(who), ...rest].join(" · ")), [["auto", t("Automático")], ["cpu", t("Procesador")]], c.encoder)}
    ${select("monitor", "Pantalla", "", monitors, c.monitor ?? "")}
    ${select("language", "Idioma", "", [["es", "Español"], ["en", "English"]], c.language)}
    <div class="line"><span>${t("Tema")}<small>${t(THEMES[c.theme])}</small></span><span class="swatches" role="radiogroup" aria-label="${t("Tema")}">${Object.entries(THEMES)
      .map(([key, label]) => `<button class="swatch" role="radio" data-theme="${key}" title="${t(label)}" aria-label="${t(label)}" aria-checked="${key === c.theme}"></button>`)
      .join("")}</span></div>
    ${toggle("microphone", "Grabar mi micrófono", "", c.microphone)}
    ${toggle("sound", "Sonido al guardar", "", c.sound)}
    ${toggle("animations", "Animaciones", t("Aunque el sistema las tenga desactivadas"), moving())}
    ${toggle("autostart", "Grabar al iniciar sesión", "", state.autostart)}
    ${toggle("lan_links", "Enlaces en la red de casa", t("Si no, solo se abren en este equipo"), c.lan_links)}
    <div class="line"><span>${t("Carpeta de los clips")}<small class="path">${esc(state.clips_dir)}</small></span><button class="pill" id="folder">${t("Cambiar")}</button></div>
    <div class="line"><span>${t("Enlaces públicos")}<small class="path">${state.cloud ? esc(t("Conectado a {0}", state.cloud.address.replace(/^https?:\/\//, ""))) : t("Para compartir clips con quien quieras, con el equipo apagado")}</small></span><button class="pill" id="connect">${t(state.cloud ? "Cambiar" : "Configurar")}</button></div>
  </div>`;
}

function renderStatus() {
  const { recording, paused, error } = state.status;
  const s = state.config.buffer_seconds;
  const button = $("#status");
  button.dataset.state = recording ? "on" : paused ? "paused" : "error";
  const label = t(recording ? "Grabando" : paused ? "En pausa" : "Sin grabar");
  button.title = `${label} · ${t(paused ? "Reanudar la grabación" : "Pausar la grabación")}`;
  button.querySelector("b").textContent = label;
  button.querySelector("span").textContent = recording
    ? t("{0} guarda los últimos {1}\u00a0s", keyName(state.config.hotkey), s)
    : t(paused ? "Pulsa para reanudar" : error || "Empezando…");
}

$("#nav").insertAdjacentHTML(
  "beforeend",
  Object.entries(VIEWS)
    .map(([key, [name, label]]) => `<button data-view="${key}" title="${label}">${icon(name)}<span>${label}</span></button>`)
    .join(""),
);
if (language === "en") translatePage();
function renderNav() {
  for (const button of document.querySelectorAll("#nav button")) {
    const on = button.dataset.view === history[at];
    if (!on) button.removeAttribute("aria-current");
    else {
      button.setAttribute("aria-current", "page");
      $("#marker").style.height = `${button.offsetHeight}px`;
      $("#marker").style.transform = `translateY(${button.offsetTop}px)`;
    }
  }
}

// En ventanas estrechas la barra lateral va siempre compacta.
const narrow = matchMedia("(max-width: 820px)");
narrow.addEventListener("change", () => render());
function renderFold() {
  const compact = narrow.matches || state.config.compact;
  document.body.classList.toggle("compact", compact);
  $("#fold").title = t(compact ? "Desplegar la barra" : "Compactar la barra");
}

let folding = null;
/**
 * La página se coloca una sola vez y después todo se desliza hasta su sitio. Un
 * único reloj mueve todas las piezas: con animaciones sueltas, unas las lleva la
 * GPU y otras no, y se descoordinan.
 */
function fold() {
  const [aside, main, search] = ["aside", "main", ".search"].map($);
  const pieces = [...cards().values(), search, ...(big ? [video] : [])];
  const old = { places: pieces.map(box), aside: box(aside).width, main: box(main).left };
  folding?.();
  pieces.forEach(land);
  state.config.compact = !state.config.compact;
  render();
  const [shift, width] = [old.main - box(main).left, box(aside).width];
  document.body.style.setProperty("--spill", `${Math.max(0, -shift)}px`);
  document.body.classList.add("folding");
  const moves = pieces.flatMap((piece, i) => {
    const [from, to] = [old.places[i], box(piece)];
    if (!to.width || !(visible(from) || visible(to))) return [];
    // El contenido ya viaja con `main`: cada pieza solo añade su diferencia.
    const x = from.left + from.width / 2 - to.left - to.width / 2 - (piece === video ? 0 : shift);
    const y = from.top + from.height / 2 - to.top - to.height / 2;
    return [[piece, x, y, from.width / to.width - 1, from.height / to.height - 1]];
  });
  /** `left` va de 1 (sitio anterior) a 0 (definitivo). */
  const put = (left) => {
    main.style.transform = `translateX(${shift * left}px)`;
    aside.style.width = `${width + (old.aside - width) * left}px`;
    for (const [piece, x, y, w, h] of moves)
      piece.style.transform = `translate(${x * left}px,${y * left}px) scale(${1 + w * left},${1 + h * left})`;
  };
  let frame, start;
  folding = () => {
    cancelAnimationFrame(frame);
    folding = null;
    main.style.transform = aside.style.width = "";
    for (const [piece] of moves) piece.style.transform = "";
    document.body.classList.remove("folding");
  };
  const step = (now) => {
    start ??= now;
    const time = (now - start) / 420;
    if (time >= 1) return folding();
    put((1 - time) ** 4);
    frame = requestAnimationFrame(step);
  };
  if (!moving()) folding();
  else {
    put(1);
    frame = requestAnimationFrame(step);
  }
  attempt(() => api("PUT", "settings", { config: state.config, autostart: state.autostart }));
}

/** Pone al día los hijos de `old` sin crearlos de nuevo: así no se cortan sus transiciones. */
function patch(old, fresh) {
  const next = [...fresh.childNodes];
  [...old.childNodes].slice(next.length).forEach((node) => node.remove());
  next.forEach((b, i) => {
    const a = old.childNodes[i];
    if (!a) return old.append(b);
    if (a.nodeName !== b.nodeName) return a.replaceWith(b);
    if (a.nodeType !== Node.ELEMENT_NODE) return a.data !== b.data && (a.data = b.data);
    for (const { name } of [...a.attributes]) if (!b.hasAttribute(name)) a.removeAttribute(name);
    for (const { name, value } of b.attributes) if (a.getAttribute(name) !== value) a.setAttribute(name, value);
    patch(a, b);
    if (a.matches("input")) a.checked = b.checked;
    if (a.matches("select")) a.value = b.value;
  });
}

let painted = "";
let paintedPage = "";
function render() {
  if (!state) return;
  renderMotion();
  ambient();
  renderFold();
  renderNav();
  $("#back").disabled = at === 0;
  $("#fwd").disabled = at === history.length - 1;
  renderStatus();
  // Solo se repinta si algo cambia, para no perder el foco ni el desplazamiento.
  const html = history[at] === "ajustes" && !$("#q").value.trim() ? settingsPage() : clipsPage();
  // Repintar mientras se elige una tecla la interrumpiría.
  if (html !== painted && !stopBinding) {
    const scroll = $("#view").scrollTop;
    const page = $("#q").value.trim() ? "buscar" : history[at];
    if (page === "ajustes" && page === paintedPage) {
      // Aún no se sabe el resultado: repintar devolvería un momento el valor anterior.
      if (saving) return renderPlayer();
      const fresh = document.createElement("template");
      fresh.innerHTML = painted = html;
      patch($("#view"), fresh.content);
      return renderPlayer();
    }
    const before = page === paintedPage ? places() : null;
    const rows = [...document.querySelectorAll(".row")].map((r) => r.scrollLeft);
    $("#view").innerHTML = painted = html;
    $("#view").scrollTop = scroll;
    document.querySelectorAll(".row").forEach((r, i) => (r.scrollLeft = before ? (rows[i] ?? 0) : 0));
    if (before) settle(before);
    else for (const child of $("#view").children) animate(child, [{ opacity: 0, transform: "translateY(14px)" }, { opacity: 1, transform: "none" }]);
    paintedPage = page;
  }
  renderPlayer();
}

function go(view) {
  if (view !== history[at]) {
    history = [...history.slice(0, at + 1), view];
    at++;
  }
  moved();
}

function moved() {
  $("#q").value = "";
  if (big) resize(false);
  else render();
  $("#view").scrollTop = 0;
}

// ---------- Reproductor ----------
function load(id) {
  if (current === id) return;
  current = id;
  video.style.backgroundImage = `url("/api/clips/${id}/thumb")`; // Se ve mientras vuela, hasta el primer fotograma.
  video.src = `/api/clips/${id}/video`;
}

function open(id, from) {
  const shown = !video.hidden && current === id;
  load(id);
  const start = shown ? box(video) : from;
  const radius = shown ? 14 : 22;
  big = true;
  render();
  if (start) fly(video, start, 480, radius);
  video.play().catch(() => {});
}

/** Pasa al clip anterior (-1) o siguiente (1) sin cambiar de tamaño. */
function skip(step) {
  const clips = playlist();
  const target = clips[clips.findIndex((c) => c.id === current) + step];
  if (!target) return;
  load(target.id);
  render();
  video.play().catch(() => {});
}

/** Amplía o recoge el vídeo; se puede interrumpir a mitad de camino. */
function resize(on) {
  if (big === on || video.hidden) return;
  const from = box(video);
  big = on;
  render();
  fly(video, from, 480, on ? 14 : 24);
}

function close() {
  current = null;
  big = false;
  video.pause();
  video.removeAttribute("src");
  video.load(); // Libera el decodificador.
  render();
}

function renderPlayer() {
  const c = current === null ? null : clip(current);
  $("#player").hidden = video.hidden = !c;
  $("#stage").hidden = !c || !big;
  document.body.classList.toggle("watching", Boolean(c) && big);
  document.body.classList.toggle("playing", Boolean(c));
  $("#player .mini").hidden = big;
  if (!c) return;
  $("#player .t").textContent = c.title;
  $("#player .s").textContent = gameOf(c);
  button("#play", video.paused ? "play" : "pause", video.paused ? "Reproducir" : "Pausar");
  const silent = video.muted || video.volume === 0;
  button("#mute", silent ? "mute" : "vol", silent ? "Activar sonido" : "Silenciar");
  const percent = video.muted ? 0 : Math.round(video.volume * 100);
  $("#volume").value = percent;
  $("#volume").style.setProperty("--p", `${percent}%`);
  button("#size", big ? "small" : "big", big ? "Reducir" : "Ampliar");
  for (const b of document.querySelectorAll("#player [data-act]")) b.dataset.id = c.id;
  button("#like", "heart", "Favorito");
  $("#like").classList.toggle("fav", c.favorite);
  $("#like").setAttribute("aria-pressed", c.favorite);
  const clips = playlist();
  $("#prev").disabled = clips[0].id === c.id;
  $("#next").disabled = clips.at(-1).id === c.id;
  $("#loop").setAttribute("aria-pressed", video.loop);
  place();
  progress();
}

function button(selector, name, label) {
  const element = $(selector);
  label = t(label);
  if (element.dataset.icon === name && element.title === label) return;
  element.dataset.icon = name;
  element.innerHTML = icon(name);
  element.title = label;
  element.setAttribute("aria-label", label);
}

/** Coloca el vídeo sobre su hueco: el grande o el de la barra. */
function place() {
  if (video.hidden) return;
  const slot = big ? $("#stage > div") : $("#player .mini");
  // Suma de desplazamientos: no le afectan las animaciones en curso del reproductor.
  let [x, y] = [0, 0];
  for (let e = slot; e && e !== document.body; e = e.offsetParent) {
    x += e.offsetLeft + (e === slot ? 0 : e.clientLeft);
    y += e.offsetTop + (e === slot ? 0 : e.clientTop);
  }
  video.classList.toggle("big", big);
  video.style.left = `${x}px`;
  video.style.top = `${y}px`;
  video.style.width = `${slot.offsetWidth}px`;
  video.style.height = `${slot.offsetHeight}px`;
}
new ResizeObserver(() => {
  place();
  renderNav();
}).observe(document.body);

function progress() {
  const total = Number.isFinite(video.duration) ? video.duration : (clip(current)?.duration ?? 0);
  const seek = $("#seek");
  seek.max = total;
  seek.value = video.currentTime;
  seek.style.setProperty("--p", `${total ? (video.currentTime / total) * 100 : 0}%`);
  $("#now").textContent = time(video.currentTime);
  $("#total").textContent = time(total);
}

for (const event of ["play", "pause", "volumechange", "ended"]) video.addEventListener(event, renderPlayer);
for (const event of ["timeupdate", "loadedmetadata", "seeked"]) video.addEventListener(event, progress);
video.addEventListener("error", () => current !== null && video.src && toast(t("No se puede reproducir este clip")));
video.addEventListener("timeupdate", () => video.currentTime > 0.1 && (video.style.backgroundImage = ""));
video.addEventListener("click", toggle);
$("#seek").addEventListener("input", (e) => {
  video.currentTime = Number(e.target.value);
  progress();
});
function toggle() {
  if (current === null) return;
  if (video.paused) video.play().catch(() => {});
  else video.pause();
}

let volumeLoaded = false;
let level = 1; // Lo que ha elegido el usuario.
let startedAt = 0;
// El sistema de sonido recuerda otro volumen y lo impone al empezar a sonar.
video.addEventListener("play", () => (startedAt = Date.now()));
video.addEventListener("volumechange", () => {
  if (Math.abs(video.volume - level) < 0.01) return;
  if (Date.now() - startedAt < 2000) video.volume = level;
  else level = video.volume;
});
function setLevel(value) {
  level = value;
  video.volume = value;
}
function loadVolume() {
  if (volumeLoaded) return; // Solo al abrir: después manda lo que haga el usuario.
  volumeLoaded = true;
  setLevel(state.config.volume / 100);
}
$("#volume").addEventListener("input", (e) => {
  video.muted = false;
  setLevel(Number(e.target.value) / 100);
});
// Se guarda al soltar, no en cada paso.
$("#volume").addEventListener("change", (e) => save({ volume: Number(e.target.value) }));

function mute() {
  if (video.volume === 0) {
    setLevel(0.5);
    video.muted = false;
    save({ volume: 50 });
  } else video.muted = !video.muted;
}

// ---------- Ajustes ----------
let saving = 0;
let saves = Promise.resolve();
/** De uno en uno: cada cambio parte de lo que dejó guardado el anterior. */
function save(changes, autostart) {
  saving++;
  saves = saves.then(async () => {
    const config = { ...state.config, ...changes };
    await attempt(() => api("PUT", "settings", { config, autostart: autostart ?? state.autostart }));
    saving--;
    painted = ""; // Si ha fallado, vuelve a mostrar el valor real.
    await attempt(refresh);
  });
  return saves;
}

/** La llama la ventana cuando el usuario ha elegido carpeta. */
async function folderChosen(dir) {
  if (dir === state.clips_dir) return;
  await save({ clips_dir: dir });
  if (state.clips_dir === dir) toast(t("Los clips nuevos irán ahí. Los anteriores siguen en su sitio."));
}

/** Convierte una pulsación en un atajo; `null` si solo hay modificadores. */
function shortcutOf(e) {
  if (["Control", "Alt", "Shift", "Meta", "AltGraph", "OS", "Super"].includes(e.key)) return null;
  const printed = [...e.key].length === 1 && e.key !== " ";
  const key = e.code.startsWith("Numpad") ? e.code
    : e.code.startsWith("Digit") ? e.code.slice(5)
    : printed ? e.key.toUpperCase()
    : e.code;
  const modifiers = [[e.ctrlKey, "Ctrl"], [e.altKey, "Alt"], [e.shiftKey, "Shift"], [e.metaKey, "Super"]];
  return [...modifiers.filter(([on]) => on).map(([, name]) => name), key].join("+");
}

let stopBinding = null;
function bind() {
  if (stopBinding) return stopBinding();
  const button = $("#bind");
  button.classList.add("waiting");
  button.textContent = t("Pulsa una tecla…");
  const press = (e) => {
    e.preventDefault();
    e.stopImmediatePropagation();
    if (e.key === "Escape") return stopBinding();
    if (e.key === "Dead") return toast(t("Las teclas de acento no se pueden usar"));
    const shortcut = shortcutOf(e);
    if (!shortcut) return;
    stopBinding();
    if (shortcut !== state.config.hotkey) save({ hotkey: shortcut });
    animate(button, [{ transform: "scale(.9)" }, { transform: "scale(1.07)", offset: 0.45 }, { transform: "none" }]);
  };
  const away = (e) => e.target !== button && stopBinding();
  stopBinding = () => {
    stopBinding = null;
    removeEventListener("keydown", press, true);
    removeEventListener("pointerdown", away, true);
    removeEventListener("blur", away);
    painted = "";
    render();
  };
  addEventListener("keydown", press, true);
  addEventListener("pointerdown", away, true);
  addEventListener("blur", away);
}

// ---------- Acciones ----------
let toastTimer;
function toast(message, action, label = "Deshacer") {
  const element = $("#toast");
  element.textContent = "";
  const text = document.createElement("span");
  text.textContent = message;
  element.append(text);
  if (action) {
    const button = document.createElement("button");
    button.textContent = t(label);
    button.onclick = () => {
      element.hidden = true;
      action();
    };
    element.append(button);
  }
  element.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (element.hidden = true), action ? 8000 : 4000);
}

function copy(text) {
  const area = document.createElement("textarea");
  area.value = text;
  document.body.append(area);
  area.select();
  const done = document.execCommand("copy");
  area.remove();
  return done;
}

const ACTIONS = {
  favorite: (c) => api("PATCH", `clips/${c.id}`, { favorite: !c.favorite }).then(refresh),
  async delete(c) {
    await api("DELETE", `clips/${c.id}`);
    const gone = [...cards()].filter(([key]) => key.endsWith(`-${c.id}`));
    await Promise.all(gone.map(([, card]) => animate(card, [{ opacity: 1 }, { opacity: 0, transform: "scale(.86)" }], 170, "ease-in")?.finished));
    toast(t(c.online ? "Clip borrado; también se quitará de internet" : "Clip borrado"), () => attempt(() => api("POST", `clips/${c.id}/restore`).then(refresh)));
    await refresh();
  },
  async download(c) {
    const { name } = await api("POST", `clips/${c.id}/download`);
    toast(t("En Descargas: {0}", name));
  },
  async share(c) {
    const { url } = await api("POST", `clips/${c.id}/share`);
    toast(copy(url) ? t(c.online ? "Enlace público copiado" : "Enlace copiado") : url);
  },
  upload: (c) => api("PUT", `clips/${c.id}/online`),
  offline(c) {
    const remove = () => attempt(() => api("DELETE", `clips/${c.id}/online`));
    if (!c.online) return remove();
    toast(t("El enlace público dejará de funcionar"), async () => {
      if ((await remove()) !== undefined) toast(t("Ya no está en internet"));
    }, "Quitar");
  },
  edit(c) {
    const dialog = $("#edit");
    const form = dialog.querySelector("form");
    form.title.value = c.title;
    form.game.value = c.game ?? "";
    $("#games").innerHTML = [...new Set(state.clips.map((c) => c.game).filter(Boolean))].map((g) => `<option value="${esc(g)}">`).join("");
    dialog.returnValue = "";
    dialog.onclose = () => {
      if (dialog.returnValue !== "save") return;
      const body = { title: form.title.value, game: form.game.value };
      attempt(() => api("PATCH", `clips/${c.id}`, body).then(refresh));
    };
    dialog.showModal();
    form.title.select();
  },
};

/** Configura el espacio donde se suben los clips. */
function connect() {
  const dialog = $("#cloud");
  const form = dialog.querySelector("form");
  const problem = dialog.querySelector(".problem");
  const main = dialog.querySelector(".main");
  for (const key of ["address", "public_url", "access_key"]) form[key].value = state.cloud?.[key] ?? "";
  form.secret_key.value = problem.textContent = "";
  form.secret_key.required = !state.cloud;
  form.secret_key.placeholder = state.cloud ? t("Guardada; escribe otra para cambiarla") : "";
  $("#forget").hidden = !state.cloud;
  form.onsubmit = async (e) => {
    e.preventDefault();
    main.disabled = true;
    main.textContent = t("Comprobando…");
    problem.textContent = "";
    try {
      await api("PUT", "cloud", Object.fromEntries(new FormData(form)));
      dialog.close();
      toast(t("Conectado. Cada clip tiene ahora un botón para subirlo."));
      await refresh();
    } catch (error) {
      problem.textContent = error instanceof TypeError ? t("fastclips no responde") : error.message;
    } finally {
      main.disabled = false;
      main.textContent = t("Comprobar y guardar");
    }
  };
  dialog.onclose = () => (form.secret_key.value = "");
  dialog.showModal();
}

document.addEventListener("click", (e) => {
  const button = e.target.closest("button");
  if (!button || !state) return;
  const { view, open: id, act, id: target, theme, window: order } = button.dataset;
  if (order) tell({ do: order });
  else if (theme) save({ theme });
  else if (view) go(view);
  else if (id) open(Number(id), button.querySelector(".thumb").getBoundingClientRect());
  else if (act) {
    const c = clip(Number(target));
    if (c) attempt(async () => ACTIONS[act](c));
  } else if ("game" in button.dataset) {
    game = "all" in button.dataset ? null : button.dataset.game;
    render();
  } else if (button.id === "back" || button.id === "fwd") {
    at += button.id === "back" ? -1 : 1;
    moved();
  } else if (button.id === "play") toggle();
  else if (button.id === "mute") mute();
  else if (button.id === "bind") bind();
  else if (button.id === "folder") tell({ do: "folder", dir: state.clips_dir, title: t("Carpeta de los clips"), accept: t("Elegir"), cancel: t("Cancelar") });
  else if (button.id === "fold") fold();
  else if (button.id === "prev") skip(-1);
  else if (button.id === "next") skip(1);
  else if (button.id === "rewind") video.currentTime = Math.max(0, video.currentTime - 5);
  else if (button.id === "loop") {
    video.loop = !video.loop;
    renderPlayer();
  }
  else if (button.id === "size") resize(!big);
  else if (button.id === "status") attempt(() => api("PUT", "pause", !state.status.paused));
  else if (button.id === "cancel") $("#edit").close();
  else if (button.id === "connect") connect();
  else if (button.id === "cloud-cancel") $("#cloud").close();
  else if (button.id === "forget") attempt(async () => {
    await api("DELETE", "cloud");
    $("#cloud").close();
    toast(t("Desconectado. Lo ya subido sigue en internet."));
    await refresh();
  });
});

document.addEventListener("change", (e) => {
  const key = e.target.dataset?.set;
  if (!key) return;
  const value = e.target.type === "checkbox" ? e.target.checked : e.target.value;
  if (key === "autostart") return save({}, value);
  const config = {};
  if (key === "quality") [config.height, config.fps, config.bitrate_mbps] = value.split(",").map(Number);
  else if (key === "buffer_seconds") config.buffer_seconds = Number(value);
  else if (key === "monitor") config.monitor = value || null;
  else config[key] = value;
  save(config);
});

document.addEventListener("keydown", (e) => {
  if (document.querySelector("dialog[open]") || e.target.matches("input:not([type=range]), select")) return;
  if (e.key === "Escape" && big) resize(false);
  else if (e.key === " " && !e.target.closest("button")) {
    e.preventDefault();
    toggle();
  }
});

$("#q").addEventListener("input", render);

// ---------- Ventana sin marco ----------
/** Órdenes para el programa que contiene la página; en un navegador no hay ninguno. */
const tell = (message) => window.ipc?.postMessage(JSON.stringify(message));

/** La llama la ventana al maximizarse o restaurarse. */
function windowState(maximized) {
  $("#edges").hidden = maximized;
  document.documentElement.classList.toggle("rounded", Boolean(window.roundCorners) && !maximized);
  button("#maximize", maximized ? "restore" : "max", maximized ? "Restaurar" : "Maximizar");
}
if (window.ipc) {
  $("#window").hidden = false;
  document.body.classList.toggle("native-frame", Boolean(window.nativeFrame));
  windowState(false);
  tell({ do: "ready" });
}

/** Se arrastra desde lo que no hace otra cosa: la cabecera, el logo y los márgenes. */
const isHandle = (element) =>
  element === document.body || (element.closest("header, #stage, .brand") && !element.closest("button, .search"));
let grip = null;
document.addEventListener("mousedown", (e) => {
  grip = null;
  if (e.button !== 0) return;
  const { edge } = e.target.dataset;
  if (edge) tell({ do: "resize", edge });
  else if (!isHandle(e.target)) return;
  else if (e.detail === 2) tell({ do: "maximize" });
  else grip = [e.screenX, e.screenY];
});
document.addEventListener("mousemove", (e) => {
  if (!grip) return;
  if (!(e.buttons & 1)) grip = null;
  // Un clic que tiembla no debe mover la ventana.
  else if (Math.hypot(e.screenX - grip[0], e.screenY - grip[1]) > 4) {
    grip = null;
    tell({ do: "drag" });
  }
});

// ---------- Arranque ----------
const events = new EventSource("/api/events");
events.onopen = events.onmessage = () => attempt(refresh);
events.onerror = () => {
  if (!state) return;
  state.status = { recording: false, paused: false, error: "fastclips no responde" };
  renderStatus();
};
