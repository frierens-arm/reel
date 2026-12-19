/* Reel interactive UI preview.
   Follows app/reel/ui/app.slint and app/reel/src/{ui,system,browser,fmhy}.rs.
   This static page is a UI demonstration only: no network requests are made,
   playback and uBlock Origin filtering are simulated, and the real Firefox
   browser mode lives in the boot image. */

const $ = (sel, root = document) => root.querySelector(sel);
const $$ = (sel, root = document) => Array.from(root.querySelectorAll(sel));
const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));

const VERSION = "0.3.0";
const STORAGE_KEY = "reel-preview-v7";
const FMHY_REVISION = "563c0ab55a6f5d6b3a21f15513c23e4d0c0a749d";
const FMHY_TOTAL = 16879;
const UBLOCK_VERSION = "1.77.4";
const UBLOCK_SHA = "5ffd52b863d5a02a639423e90252f7a7f8866c5599e360970f4d1f69dfc4b74a";
const BRIDGE_URL = "http://127.0.0.1:38123/return";

/* ------------------------------------------------------------ demo content */

const DEMO_LIBRARY = [
  { id: "lib-1", title: "Arrival (2016).mkv", detail: "2.1 GB", progress: 0 },
  { id: "lib-2", title: "Blade Runner 2049 (2017).mkv", detail: "4.3 GB", progress: 0 },
  { id: "lib-3", title: "Dune Part Two (2024).mkv", detail: "5.8 GB", progress: 55 },
  { id: "lib-4", title: "Perfect Days (2023).mkv", detail: "2.6 GB", progress: 24 },
  { id: "lib-5", title: "Spirited Away (2001).mkv", detail: "1.9 GB", progress: 0 },
  { id: "lib-6", title: "The Bear S03E01.mkv", detail: "S03E01 · 1.2 GB", progress: 0 },
  { id: "lib-7", title: "The Bear S03E02.mkv", detail: "S03E02 · 980 MB", progress: 62 },
  { id: "lib-8", title: "Frieren S01E12.mkv", detail: "S01E12 · 780 MB", progress: 78 },
  { id: "lib-9", title: "Frieren S01E13.mkv", detail: "S01E13 · 810 MB", progress: 0 },
  { id: "lib-10", title: "Past Lives (2023).mkv", detail: "1.7 GB", progress: 0 },
  { id: "lib-11", title: "Aftersun (2022).mkv", detail: "1.4 GB", progress: 0 },
];

const DEMO_WATCH = [
  { id: "watch-1", libraryId: "lib-8", title: "Frieren · The Hero of the Village", show: "Frieren", season: 1, episode: 12, detail: "S01E12 · 9 min left", progress: 78, position: 1320, duration: 6000 },
  { id: "watch-2", libraryId: "lib-7", title: "The Bear · Tomorrow", show: "The Bear", season: 3, episode: 2, detail: "S03E02 · 14 min left", progress: 62, position: 1500, duration: 2400 },
  { id: "watch-3", libraryId: "lib-3", title: "Dune Part Two (2024).mkv", show: "Dune Part Two", season: 0, episode: 0, detail: "41 min left", progress: 55, position: 4980, duration: 9960 },
];

const FMHY_DEMO = [
  { id: "fmhy-0", title: "Vivarium", url: "https://vivarium.st/", category: "Video", section: "Streaming Sites › Stream Aggregators", description: "Catalogue entry: 4K / Dual Audio / External Subs / Ad-Toggle. Site checks and plays streams in its own player.", alternatives: [{ label: "2", url: "https://vivarium.cx/" }, { label: "Sinya", url: "https://sinya.st/" }], starred: true, language: "en" },
  { id: "fmhy-1", title: "ArrowTV", url: "https://arrowtv.net/", category: "Video", section: "Streaming Sites › Stream Aggregators", description: "Catalogue entry: 4K / Dual Audio / External Subs / Ad-Toggle. Opens in browser mode only.", alternatives: [{ label: "2", url: "https://arrowtv.st/" }, { label: "Cinezo", url: "https://www.cinezo.st/" }], starred: true, language: "en" },
  { id: "fmhy-2", title: "Cinejoy", url: "https://cinejoy.pk/", category: "Video", section: "Streaming Sites › Stream Aggregators", description: "Catalogue entry: 4K / Dual Audio / External Subs / Ad-Toggle.", alternatives: [], starred: true, language: "en" },
  { id: "fmhy-3", title: "watched", url: "https://watched.cx/", category: "Video", section: "Streaming Sites › Stream Aggregators", description: "Catalogue entry: 4K / Dual Audio / External Subs / Popup + Redirect Free.", alternatives: [], starred: false, language: "en" },
  { id: "fmhy-4", title: "Open Torrent Demo (magnet)", url: "magnet:?xt=urn:btih:demo-vivarium-2024", category: "Video", section: "Streaming Sites › Torrent links", description: "Supplied magnet link example. Opening this catalogue row never joins a swarm. Choose the torrent manually and confirm the title/episode handoff to use Reel's RAM-only player.", alternatives: [], starred: false, language: "en", magnet: true, handoffTitle: "Vivarium", handoffEpisode: "Film (2024)" },
  { id: "fmhy-5", title: "FMHY Beginners Guide", url: "https://fmhy.net/beginners-guide", category: "Guides", section: "Start Here", description: "How to use the FMHY catalogue and read its warning pages. Curated catalogue, not a safety guarantee.", alternatives: [], starred: true, language: "en" },
  { id: "fmhy-6", title: "FMHY Unsafe Sites", url: "https://fmhy.net/unsafesites", category: "Guides", section: "Start Here", description: "Sites FMHY marks as unsafe or not recommended. Listed as a warning, not as an endorsement.", alternatives: [], starred: false, language: "en" },
  { id: "fmhy-7", title: "FMHY Selfhosting Guide", url: "https://fmhy.net/other/selfhosting", category: "Guides", section: "Start Here", description: "Run a local mirror of the FMHY catalogue.", alternatives: [], starred: false, language: "en" },
  { id: "fmhy-8", title: "uBlock Origin", url: "https://github.com/gorhill/uBlock", category: "Privacy", section: "Adblocking › Extensions", description: "Full uBlock Origin extension project. Reel pins the signed Firefox build 1.77.4 and loads it before web requests start.", alternatives: [], starred: true, language: "en" },
  { id: "fmhy-9", title: "FMHY Filterlist", url: "https://github.com/fmhy/FMHYFilterlist", category: "Privacy", section: "Adblocking › Filter lists", description: "Optional community filter list for unsafe sites. It is not a replacement for uBlock Origin's blocking engine and is not enabled by default in Reel.", alternatives: [], starred: false, language: "en" },
  { id: "fmhy-10", title: "Invidious", url: "https://redirect.invidious.io/", category: "Audio", section: "Video Frontends", description: "Self-hosted and public front-ends. Opening a catalogue page is a browser action.", alternatives: [], starred: false, language: "en" },
  { id: "fmhy-11", title: "LibriVox", url: "https://librivox.org/", category: "Audio", section: "Audiobooks", description: "Public-domain audiobooks read by volunteers.", alternatives: [], starred: false, language: "en" },
  { id: "fmhy-12", title: "Radio Garden", url: "https://radio.garden/", category: "Audio", section: "Radio", description: "Browse live radio stations on a world map.", alternatives: [], starred: false, language: "en" },
  { id: "fmhy-13", title: "Project Gutenberg", url: "https://www.gutenberg.org/", category: "Reading", section: "Books", description: "Free public-domain ebooks.", alternatives: [], starred: true, language: "en" },
  { id: "fmhy-14", title: "Standard Ebooks", url: "https://standardebooks.org/", category: "Reading", section: "Books", description: "Carefully formatted public-domain ebooks.", alternatives: [], starred: false, language: "en" },
  { id: "fmhy-15", title: "youtube-dl / yt-dlp", url: "https://github.com/yt-dlp/yt-dlp", category: "Tools", section: "Downloading › Video tools", description: "Command-line media downloader; listed for the catalogue, not bundled in Reel.", alternatives: [], starred: false, language: "en" },
  { id: "fmhy-16", title: "Nyaa", url: "https://nyaa.si/", category: "Video", section: "Anime › Torrent listings", description: "Catalogue listing for anime torrents. Opening the listing does not download or join a swarm; supplied .torrent or magnet URLs need a manual handoff.", alternatives: [], starred: false, language: "en" },
  { id: "fmhy-17", title: "Jellyfin", url: "https://jellyfin.org/", category: "Tools", section: "Media servers", description: "Free software media server for files you already own.", alternatives: [], starred: true, language: "en" },
];

const UBLOCK_LISTS = [
  ["uBlock filters", "1.9 MB"], ["uBlock filters – Badware risks", "164 KB"], ["uBlock filters – Privacy", "141 KB"],
  ["uBlock filters – Quick fixes", "73 KB"], ["uBlock filters – Unbreak", "179 KB"], ["EasyList", "2.1 MB"],
  ["EasyPrivacy", "1.5 MB"], ["URL Haus filters", "13 MB"],
];

const SCENARIOS = {
  "online-wifi": {
    label: "Wi-Fi online", iface: "wlan0 (Wi-Fi) · connected", addr: "192.168.1.42/24",
    dhcp: "DHCP (automatic) · gateway 192.168.1.1 · DNS 192.168.1.1",
    internet: "Internet reachable (HTTP 204) at 12:40", short: "Online", ok: "good", connected: true,
    last: "reachable at 12:40", batteryText: "No battery", batteryPct: -1, batteryCharging: false,
    cpu: 14, mem: 38, ram: "1.5 / 3.9 GB", uptime: "up 9m", wifiOn: true, strength: 72, btOn: false,
  },
  "ethernet-no-internet": {
    label: "Ethernet, no internet", iface: "eth0 (Ethernet) · connected", addr: "10.20.0.15/24",
    dhcp: "DHCP (automatic) · gateway 10.20.0.1 · DNS 10.20.0.1",
    internet: "No internet: probe got no response at 12:41", short: "No internet", ok: "bad", connected: true,
    last: "reachable at 12:36", batteryText: "No battery", batteryPct: -1, batteryCharging: false,
    cpu: 9, mem: 31, ram: "1.2 / 3.9 GB", uptime: "up 12m", wifiOn: true, strength: 0, btOn: false,
  },
  "wifi-no-lease": {
    label: "Wi-Fi, DHCP gave no lease", iface: "wlan0 (Wi-Fi) · connected", addr: "No IPv4 address",
    dhcp: "DHCP (automatic) · DHCP gave no lease",
    internet: "No connection. Last measured: reachable at 12:35.", short: "No connection", ok: "bad", connected: false,
    last: "reachable at 12:35", batteryText: "No battery", batteryPct: -1, batteryCharging: false,
    cpu: 11, mem: 34, ram: "1.3 / 3.9 GB", uptime: "up 14m", wifiOn: true, strength: 64, btOn: false,
  },
  "no-adapter": {
    label: "No network adapter", iface: "No network interface", addr: "No address", dhcp: "No DHCP lease",
    internet: "No connection. Last measured: not reachable at 12:30.", short: "No connection", ok: "bad", connected: false,
    last: "not reachable at 12:30", batteryText: "No battery", batteryPct: -1, batteryCharging: false,
    cpu: 7, mem: 29, ram: "1.1 / 3.9 GB", uptime: "up 15m", wifiOn: false, strength: 0, btOn: false,
  },
  "offline-last": {
    label: "Offline, with last measurement", iface: "wlan0 (Wi-Fi) · disconnected", addr: "No IPv4 address",
    dhcp: "DHCP (automatic) · no lease while disconnected",
    internet: "No connection. Last measured: reachable at 12:22.", short: "No connection", ok: "bad", connected: false,
    last: "reachable at 12:22", batteryText: "No battery", batteryPct: -1, batteryCharging: false,
    cpu: 6, mem: 27, ram: "1.05 / 3.9 GB", uptime: "up 18m", wifiOn: false, strength: 0, btOn: false,
  },
  "battery-charging": {
    label: "Laptop battery, charging", iface: "wlan0 (Wi-Fi) · connected", addr: "192.168.1.42/24",
    dhcp: "DHCP (automatic) · gateway 192.168.1.1 · DNS 192.168.1.1",
    internet: "Internet reachable (HTTP 204) at 12:40", short: "Online", ok: "good", connected: true,
    last: "reachable at 12:40", batteryText: "72% · charging", batteryPct: 72, batteryCharging: true,
    cpu: 22, mem: 47, ram: "1.8 / 3.9 GB", uptime: "up 1h 06m", wifiOn: true, strength: 72, btOn: true,
  },
};
const SCENARIO_ORDER = ["online-wifi", "ethernet-no-internet", "wifi-no-lease", "no-adapter", "offline-last", "battery-charging"];

/* --------------------------------------------------------------- app state */

function defaultState() {
  return {
    view: "home",
    settings: {
      pointerSize: 24, pointerContrast: false, reduceMotion: false, reduceTransparency: false, highContrast: false,
      glass: "full", motionBackdrop: false, subtitleSize: 44, softwareDecode: false, sleepMinutes: 0,
      tmdbKey: "", traktToken: "", syncEnabled: false,
    },
    catalogue: {
      revision: FMHY_REVISION, language: "en", generatedAt: "2026-12-19T05:04:00Z",
      lastLoadedAt: fmtDateTime(new Date()), refreshError: "",
    },
    catalogueUser: { favourites: ["fmhy-0", "fmhy-8"], history: [], customLinks: [] },
    siteRules: { "demo-stream.example": true },
    storeCategory: "All",
    storeQuery: "",
    scenario: "online-wifi",
    wg: { profile: "home.conf", up: false },
    wifi: { ssid: "", password: "", nets: [] },
    bt: { devices: [] },
    browserOnline: true,
    shares: [
      { id: "share-1", name: "Living room NAS", protocol: "smb", location: "192.168.1.20/media", mounted: false },
      { id: "share-2", name: "Studio WebDAV", protocol: "webdav", location: "https://dav.example.net/reel", mounted: true },
    ],
    extensions: [
      { id: "fmhy", name: "FMHY catalogue", detail: "Bundled official catalogue index with offline search. It is not a browser extension and never receives browser settings.", enabled: true, source: "bundled", locked: true },
      { id: "intro-db", name: "Intro database", detail: "Skips anime openings and endings with public AniSkip timings.", enabled: true, source: "curated" },
      { id: "next-up", name: "Next up", detail: "Picks the next episode from files you already have. No network.", enabled: false, source: "curated" },
    ],
    browserTabs: [
      { id: "tab-fmhy", title: "FMHY directory", url: "https://fmhy.net/", kind: "fmhy", history: ["https://fmhy.net/"], historyIndex: 0 },
      { id: "tab-stream", title: "Demo stream site", url: "https://demo-stream.example/watch/vivarium", kind: "demo-stream", history: ["https://demo-stream.example/watch/vivarium"], historyIndex: 0 },
      { id: "tab-start", title: "Reel start", url: "reel://start", kind: "start", history: ["reel://start"], historyIndex: 0 },
    ],
    activeTabId: "tab-fmhy",
    watch: DEMO_WATCH.map((w) => ({ ...w })),
    library: DEMO_LIBRARY.map((m) => ({ ...m })),
    nextShareId: 3,
    nextTabId: 4,
  };
}

function loadState() {
  const base = defaultState();
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return base;
    const saved = JSON.parse(raw);
    base.settings = { ...base.settings, ...(saved.settings || {}) };
    base.catalogue = { ...base.catalogue, ...(saved.catalogue || {}), refreshError: "" };
    base.catalogueUser = { ...base.catalogueUser, ...(saved.catalogueUser || {}) };
    base.siteRules = { ...base.siteRules, ...(saved.siteRules || {}) };
    for (const k of ["storeCategory", "storeQuery", "scenario", "browserOnline"]) if (saved[k] !== undefined) base[k] = saved[k];
    if (saved.wg) base.wg = { ...base.wg, ...saved.wg, up: false };
    if (saved.shares) base.shares = saved.shares;
    if (saved.extensions) base.extensions = saved.extensions;
    if (saved.library) base.library = saved.library;
    if (saved.watch) base.watch = saved.watch;
    if (saved.browserTabs && saved.browserTabs.length) {
      base.browserTabs = saved.browserTabs.map((t) => ({ ...t, tempOverrideBlockingOff: false, busy: false, stopped: false }));
      base.activeTabId = saved.activeTabId || base.browserTabs[0].id;
    }
    base.nextShareId = saved.nextShareId || base.nextShareId;
    base.nextTabId = saved.nextTabId || base.nextTabId;
    base.nextWatchId = saved.nextWatchId || 100;
  } catch (err) { /* a broken preview store starts fresh */ }
  return base;
}

let state = loadState();
if (!SCENARIOS[state.scenario]) state.scenario = "online-wifi";

const runtime = {
  booted: false, paused: false, oskWasOpen: false, oskTargetId: null, oskShift: false,
  player: { active: false, playing: false, title: "", detail: "", pos: 0, dur: 0, libraryId: null, timer: null },
  sleepDeadline: null, sleepTick: null,
  browserOpen: true, browserUsed: false, browserPausedBySleep: false, ublockPopupOpen: false,
  playerPaused: false, remoteFocusIndex: 0, busyTimer: null, unresponsiveTabId: null,
  pointer: { x: Math.round(innerWidth * 0.5), y: Math.round(innerHeight * 0.5), down: false },
  lastFocusBeforePanel: null,
};

function saveState() {
  try {
    const copy = {
      settings: state.settings, catalogue: { revision: state.catalogue.revision, language: state.catalogue.language, generatedAt: state.catalogue.generatedAt, lastLoadedAt: state.catalogue.lastLoadedAt },
      catalogueUser: state.catalogueUser, siteRules: state.siteRules, storeCategory: state.storeCategory, storeQuery: state.storeQuery,
      scenario: state.scenario, wg: { profile: state.wg.profile }, browserOnline: state.browserOnline,
      shares: state.shares, extensions: state.extensions.map((e) => ({ ...e, enabled: e.locked ? true : e.enabled })),
      browserTabs: state.browserTabs.map((t) => ({ id: t.id, title: t.title, url: t.url, kind: t.kind, history: t.history, historyIndex: t.historyIndex })),
      activeTabId: state.activeTabId, watch: state.watch, library: state.library,
      nextShareId: state.nextShareId, nextTabId: state.nextTabId,
    };
    localStorage.setItem(STORAGE_KEY, JSON.stringify(copy));
  } catch (err) { /* private mode / quota: preview still works in memory */ }
}

function fmtDateTime(d) {
  const p = (n) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`;
}
function nowHM() { const d = new Date(); return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`; }
function fmtPos(sec) { sec = Math.max(0, Math.round(sec)); const m = Math.floor(sec / 60); const s = sec % 60; return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`; }
function fmtSize(kb) { return kb >= 1000 ? `${(kb / 1000).toFixed(1)} MB` : `${kb} KB`; }
function bytesLabel(n) { return n >= 1e6 ? `${(n / 1e6).toFixed(1)} MB` : `${Math.round(n / 1e3)} KB`; }
function scenario() { return SCENARIOS[state.scenario]; }
function currentTab() { return state.browserTabs.find((t) => t.id === state.activeTabId) || state.browserTabs[0]; }

/* ---------------------------------------------------------- status + toast */

let toastTimer = null;
function setStatus(text, tone = "info") {
  $("#barStatus").textContent = text;
  const dot = $("#barShelfDot");
  dot.className = "status-dot" + (tone === "warn" ? " warn" : tone === "bad" ? " bad" : "");
  $("#srLive").textContent = text;
}
function toast(text, tone = "info") {
  setStatus(text, tone);
  const node = $("#toast");
  node.textContent = text;
  node.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { node.hidden = true; }, 3200);
}

/* ------------------------------------------------------------------ pointer */

function applyPointer() {
  const el = $("#pointer");
  const s = state.settings;
  el.dataset.contrast = String(!!s.pointerContrast);
  const size = [24, 32, 40].includes(Number(s.pointerSize)) ? Number(s.pointerSize) : 24;
  el.style.width = `${size}px`;
  el.style.height = `${size}px`;
  movePointer(runtime.pointer.x, runtime.pointer.y);
}
function movePointer(x, y) {
  runtime.pointer.x = x; runtime.pointer.y = y;
  const el = $("#pointer");
  const size = [24, 32, 40].includes(Number(state.settings.pointerSize)) ? Number(state.settings.pointerSize) : 24;
  const hot = Math.max(2, Math.round(size * 0.13));
  el.style.transform = `translate(${Math.round(x - hot)}px, ${Math.round(y - hot)}px)`;
}
window.addEventListener("pointermove", (e) => movePointer(e.clientX, e.clientY), { passive: true });
window.addEventListener("pointerdown", (e) => {
  movePointer(e.clientX, e.clientY);
  $("#pointer").classList.add("pressed");
});
window.addEventListener("pointerup", () => $("#pointer").classList.remove("pressed"));
window.addEventListener("pointercancel", () => $("#pointer").classList.remove("pressed"));
window.addEventListener("resize", () => movePointer(Math.min(runtime.pointer.x, innerWidth - 4), Math.min(runtime.pointer.y, innerHeight - 4)));

/* ------------------------------------------------------------ boot sequence */

let bootDone = false;
let bootRaf = null;
let bootTimer = null;
function startBoot() {
  bootDone = false;
  const boot = $("#boot");
  boot.hidden = false;
  boot.classList.remove("done");
  document.body.classList.add("booting");
  const bar = $("#bootBar"); const pct = $("#bootPct"); const line = $("#bootLine");
  const steps = ["Starting the display", "Reading the library", "Checking extensions", "Loading FMHY catalogue", "Starting Firefox + uBlock Origin", "Ready"];
  const start = performance.now();
  const total = 1400;
  const step = (now) => {
    if (bootDone) return;
    const p = Math.min(1, (now - start) / total);
    bar.style.width = `${Math.round(p * 100)}%`;
    pct.textContent = `${Math.round(p * 100)}%`;
    line.textContent = steps[Math.min(steps.length - 1, Math.floor(p * steps.length))];
    if (p < 1) bootRaf = requestAnimationFrame(step);
    else bootTimer = setTimeout(finishBoot, 420);
  };
  bootRaf = requestAnimationFrame(step);
}
function finishBoot() {
  if (bootDone) return;
  bootDone = true;
  cancelAnimationFrame(bootRaf); clearTimeout(bootTimer);
  const boot = $("#boot");
  boot.classList.add("done");
  document.body.classList.remove("booting");
  setTimeout(() => { boot.hidden = true; }, 340);
  runtime.booted = true;
  setStatus("Ready. Files stay read-only. Watch state lives on the stick.", "info");
  const appEl = $("#app"); appEl.focus({ preventScroll: true });
  renderCurrentView();
}

/* -------------------------------------------------------------- view router */

const VIEWS = [
  ["home", "Home"], ["library", "Library"], ["shares", "Shares"], ["store", "Store"], ["browser", "Browser"], ["settings", "Settings"],
];
function renderNav() {
  $("#nav").innerHTML = VIEWS.map(([id, label]) =>
    `<button class="nav-btn focusable ${state.view === id ? "active" : ""}" data-act="nav" data-view="${id}" aria-current="${state.view === id ? "page" : "false"}">${label}</button>`).join("");
}
function setView(view) {
  if (!VIEWS.some(([id]) => id === view)) view = "home";
  if (view === "browser") runtime.browserUsed = true;
  state.view = view;
  renderNav();
  $$(".view").forEach((v) => { v.hidden = v.id !== `view-${view}`; });
  renderCurrentView();
  saveState();
}
function renderCurrentView() {
  if (!runtime.booted) return;
  switch (state.view) {
    case "home": renderHome(); break;
    case "library": renderLibrary(); break;
    case "shares": renderShares(); break;
    case "store": renderStore(); break;
    case "browser": renderBrowser(); break;
    case "settings": renderSettings(); break;
  }
  updateGlassCost();
}

/* ------------------------------------------------------------------ helpers */

function poster(tone = 0) { return `<span class="poster t${tone % 4}" aria-hidden="true">▶</span>`; }
function signalHTML(strength, on) {
  let s = `<span class="signal" aria-hidden="true">`;
  for (let i = 0; i < 4; i++) s += `<i class="${on && strength > i * 25 ? "on" : ""}" style="height:${4 + i * 3}px"></i>`;
  return s + "</span>";
}

/* --------------------------------------------------------------------- home */

function renderHome() {
  const first = state.watch[0];
  const lib = state.library;
  const html = [];
  if (first) {
    html.push(`<div class="hero prominent">
      <div class="hero-copy">
        <span class="eyebrow">CONTINUE WATCHING</span>
        <span class="hero-title">${esc(first.title)}</span>
        <span class="hero-detail">${esc(first.detail)} · saved on the stick</span>
        <div class="grow"></div>
        <div class="row"><span class="meter" style="width:230px"><span class="meter-fill" style="width:${first.progress}%"></span></span><span class="hint">${first.progress}% watched</span></div>
        <div class="row" style="margin-top:8px">
          <button class="btn primary focusable" data-act="play-watch" data-id="${esc(first.id)}">Resume</button>
          <span class="hint">Reel remembers the exact second. The film plays in the existing player with watch tracking.</span>
        </div>
      </div>
      <div class="hero-play"><button class="play-circle focusable" data-act="play-watch" data-id="${esc(first.id)}" aria-label="Resume ${esc(first.title)}">▶</button></div>
    </div>`);
  }
  if (state.watch.length > 1) {
    html.push(`<div class="section-head"><span class="section-title">CONTINUE WATCHING</span><div class="grow"></div><span class="hint">Saved on the stick</span></div><div class="stack">`);
    state.watch.slice(1).forEach((row, i) => {
      html.push(`<div class="list-row">
        ${poster(i + 1)}
        <div class="row-copy"><span class="row-title">${esc(row.title)}</span><span class="row-detail">${esc(row.detail)}</span></div>
        <span class="meter" style="width:96px"><span class="meter-fill" style="width:${row.progress}%"></span></span>
        <span class="hint">${row.progress}%</span>
        <button class="btn compact focusable" data-act="play-watch" data-id="${esc(row.id)}">Resume</button>
      </div>`);
    });
    html.push("</div>");
  }
  html.push(`<div class="section-head"><span class="section-title">Quick actions</span><div class="grow"></div><span class="hint">${lib.length} titles on this machine</span></div>
    <div class="quick-grid">
      <button class="card quick-card focusable" data-act="nav" data-view="store"><strong>Browse FMHY catalogue</strong><span>16,879 indexed entries, revision ${FMHY_REVISION.slice(0, 8)}, offline search. Curated catalogue, not proof a site is safe.</span></button>
      <button class="card quick-card focusable" data-act="nav" data-view="browser"><strong>Open browser mode</strong><span>Firefox with full uBlock Origin ${UBLOCK_VERSION}, pinned and loaded before web requests. Tabs stay open when you return to Reel.</span></button>
      <button class="card quick-card focusable" data-act="open-search"><strong>Search everything</strong><span>One search across FMHY, library files and watch history. Playable files are clearly separated from catalogue links.</span></button>
    </div>`);
  html.push(`<div class="section-head"><span class="section-title">RECENTLY ADDED</span><div class="grow"></div><span class="hint">read-only media</span><button class="btn compact focusable" data-act="nav" data-view="library">See all</button></div>
    <div class="grid2">`);
  const recent = lib.slice(0, 6);
  for (let i = 0; i < recent.length; i += 2) {
    html.push(`<div class="stack">`);
    for (const item of [recent[i], recent[i + 1]].filter(Boolean)) {
      html.push(`<div class="list-row">
        ${poster(i)}
        <div class="row-copy"><span class="row-title">${esc(item.title)}</span><span class="row-detail">${esc(item.detail)}</span></div>
        ${item.progress > 0 ? `<span class="hint">${item.progress}%</span>` : ""}
        <button class="btn compact primary focusable" data-act="play-library" data-id="${esc(item.id)}" aria-label="Play ${esc(item.title)}">Play</button>
      </div>`);
    }
    html.push("</div>");
  }
  html.push("</div>");
  $("#view-home").innerHTML = html.join("");
}

/* ------------------------------------------------------------------ library */

function renderLibrary() {
  const lib = state.library;
  const q = ($("#libraryQuery") && $("#libraryQuery").value || "").trim().toLowerCase();
  const rows = lib.filter((m) => !q || m.title.toLowerCase().includes(q));
  $("#view-library").innerHTML = `
    <div class="page-head">
      <h1 class="page-title">Library</h1><span class="chip">${lib.length} ${lib.length === 1 ? "title" : "titles"}</span>
      <div class="grow"></div>
      <input class="field focusable" id="libraryQuery" style="max-width:230px" placeholder="Filter library" aria-label="Filter library" value="${esc(q)}" autocomplete="off">
      <button class="btn compact focusable" data-act="refresh-library">Refresh</button>
    </div>
    <div class="card tint-amber torrent-card">
      <div class="row"><span class="eyebrow">STREAM A TORRENT · RAM ONLY</span><span class="hint">Downloads into RAM only. Nothing is written to a disk. Only acts when you choose Stream.</span></div>
      <div class="torrent-row">
        <input class="field focusable" id="magnetInput" placeholder="Magnet link or .torrent URL" aria-label="Magnet link or torrent URL" autocomplete="off">
        <button class="btn primary focusable" data-act="stream-magnet">Stream in RAM</button>
      </div>
      <span class="hint">Read-only media stays read-only. A supplied magnet is not downloaded or seeded until this action.</span>
    </div>
    <div class="stack">
      ${rows.length === 0 ? `<div class="card"><strong>The library is empty</strong><p class="muted">Mount a disk or add a share, then press Refresh. Files are read only.</p></div>` : ""}
      ${rows.map((row, idx) => `<div class="list-row">
        ${poster(idx)}
        <div class="row-copy"><span class="row-title">${esc(row.title)}</span><span class="row-detail">${esc(row.detail)} · mounted read-only</span></div>
        ${row.progress > 0 ? `<span class="chip">${row.progress}% watched</span>` : ""}
        <button class="btn compact focusable" data-act="play-library" data-id="${esc(row.id)}">Play</button>
      </div>`).join("")}
    </div>`;
  const qInput = $("#libraryQuery");
  if (qInput) qInput.addEventListener("input", () => { const pos = qInput.selectionStart; renderLibrary(); const n = $("#libraryQuery"); if (n) { n.focus(); try { n.setSelectionRange(pos, pos); } catch (_) {} } });
}

/* ------------------------------------------------------------------- shares */

function renderShares() {
  $("#view-shares").innerHTML = `
    <div class="page-head"><h1 class="page-title">Shares</h1><span class="chip">read-only</span><div class="grow"></div><span class="hint">SMB · NFS · SFTP · FTP · WebDAV</span></div>
    <div class="card prominent">
      <div class="row"><span class="eyebrow">ADD A SHARE</span><span class="hint">Mounted read-only. Nothing is copied. Share passwords stay in settings.json on the stick (mode 0600).</span></div>
      <div class="form-grid" style="margin-top:10px">
        <label class="field-label">Name<input class="field focusable" id="shareName" placeholder="Name" autocomplete="off"></label>
        <label class="field-label">Protocol<input class="field focusable" id="shareProtocol" value="smb" placeholder="smb, nfs, sftp, ftp, webdav" autocomplete="off"></label>
        <label class="field-label">Server or URL<input class="field focusable" id="shareLocation" placeholder="Server or URL" autocomplete="off"></label>
      </div>
      <div class="form-grid two">
        <label class="field-label">User (optional)<input class="field focusable" id="shareUser" placeholder="User" autocomplete="off"></label>
        <label class="field-label">Password (optional)<input class="field focusable" id="sharePassword" type="password" placeholder="Password" autocomplete="new-password"></label>
        <button class="btn primary focusable" data-act="add-share">Add share</button>
      </div>
      <div class="form-note">Selecting any field opens the on-screen keyboard at its caret. Password fields never show typed characters.</div>
    </div>
    <div class="section-head"><span class="section-title">SAVED SHARES</span><div class="grow"></div><span class="hint">${state.shares.length} saved</span></div>
    ${state.shares.length === 0 ? `<div class="card"><strong>No shares yet</strong><p class="muted">Add a folder from another computer. Reel mounts it read-only.</p></div>` : ""}
    <div class="stack">${state.shares.map((s) => `<div class="list-row">
      <span class="status-dot ${s.mounted ? "" : "warn"}" aria-hidden="true"></span>
      <div class="row-copy"><span class="row-title">${esc(s.name)}</span><span class="row-detail">${esc(s.protocol)} · ${esc(s.location)}</span></div>
      <span class="chip ${s.mounted ? "good" : ""}">${s.mounted ? "✓ mounted" : "offline"}</span>
      <button class="btn compact focusable" data-act="share-toggle" data-id="${esc(s.id)}">${s.mounted ? "Unmount" : "Mount"}</button>
      <button class="btn compact danger focusable" data-act="share-remove" data-id="${esc(s.id)}">Remove</button>
    </div>`).join("")}</div>`;
}

/* ------------------------------------------------------------- FMHY + store */

function fmhyEntries() { return FMHY_DEMO; }

function entryCard(e, inSearch = false) {
  const fav = state.catalogueUser.favourites.includes(e.id);
  return `<div class="entry-card">
    <div class="entry-head">
      <span class="entry-title">${e.starred ? "★ " : ""}${esc(e.title)}</span>
      <span class="badge cat">FMHY catalogue · not playable</span>
      ${e.magnet ? `<span class="badge off">magnet · manual choice</span>` : ""}
      <div class="grow"></div>
      <button class="fav-btn focusable ${fav ? "on" : ""}" data-act="fav" data-id="${esc(e.id)}" aria-label="${fav ? "Remove favourite" : "Add favourite"}: ${esc(e.title)}" aria-pressed="${fav}">${fav ? "★" : "☆"}</button>
    </div>
    <span class="entry-sec">${esc(e.section)}</span>
    <span class="entry-desc">${esc(e.description)}</span>
    ${e.alternatives.length ? `<div class="alt-list">${e.alternatives.map((a) => `<button class="alt-chip link-btn focusable" data-act="open-page" data-url="${esc(a.url)}" data-title="${esc(e.title + " · " + (a.label || "alternative"))}" title="${esc(a.url)}">alt ${esc(a.label)}: ${esc(a.url)}</button>`).join("")}</div>` : ""}
    <div class="entry-links">
      ${e.magnet
        ? `<button class="btn tiny primary focusable" data-act="handoff" data-id="${esc(e.id)}">Choose torrent for handoff…</button><span class="hint">No swarm or download until you confirm.</span>`
        : `<button class="btn tiny focusable" data-act="open-page" data-url="${esc(e.url)}" data-title="${esc(e.title)}">Open page in Browser</button><span class="hint">Browser action only</span>`}
    </div>
  </div>`;
}

function renderStore() {
  const cat = state.catalogue;
  const user = state.catalogueUser;
  const failures = cat.refreshError;
  const cats = ["All", "Favourites", "History", "Custom links", ...new Set(fmhyEntries().map((e) => e.category))];
  if (!cats.includes(state.storeCategory)) state.storeCategory = "All";
  const q = state.storeQuery.trim().toLowerCase();
  let entries = fmhyEntries();
  if (state.storeCategory === "Favourites") entries = entries.filter((e) => user.favourites.includes(e.id));
  else if (state.storeCategory === "History") entries = user.history.map((id) => fmhyEntries().find((e) => e.id === id)).filter(Boolean);
  else if (state.storeCategory === "Custom links") entries = [];
  else if (state.storeCategory !== "All") entries = entries.filter((e) => e.category === state.storeCategory);
  if (q) entries = entries.filter((e) => [e.title, e.description, e.category, e.section, ...e.alternatives.map((a) => a.url)].join(" ").toLowerCase().includes(q));

  const list = [];
  if (state.storeCategory === "Custom links" || state.storeCategory === "All") {
    for (const c of user.customLinks) {
      list.push(`<div class="entry-card"><div class="entry-head"><span class="entry-title">${esc(c.title)}</span><span class="badge cat">Custom link · browser only</span></div><span class="entry-desc">${esc(c.note || c.url)}</span><div class="entry-links"><button class="btn tiny focusable" data-act="open-page" data-url="${esc(c.url)}" data-title="${esc(c.title)}">Open page in Browser</button></div></div>`);
    }
  }
  list.push(...entries.map((e) => entryCard(e)));

  $("#view-store").innerHTML = `
    <div class="page-head">
      <h1 class="page-title">Store</h1><span class="chip">FMHY catalogue</span><span class="chip good">bundled · offline search</span>
      <div class="grow"></div>
      <button class="btn compact focusable" data-act="open-search">Search FMHY + library + history</button>
    </div>
    <div class="store-top">
      <div class="card prominent tint-cyan">
        <div class="row"><span class="eyebrow">FMHY · FREEMEDIAHECKYEAH</span><div class="grow"></div><span class="chip good">${cat.refreshError ? "previous copy kept" : "working copy ready"}</span></div>
        <div class="fmhy-meta">
          <span class="chip mono">revision ${esc(cat.revision.slice(0, 12))}</span>
          <span class="chip">language ${esc(cat.language)}</span>
          <span class="chip">${FMHY_TOTAL.toLocaleString("en-US")} entries indexed</span>
          <span class="chip">last loaded ${esc(cat.lastLoadedAt)}</span>
          <span class="chip">offline browsing</span>
        </div>
        <p class="store-notice">FMHY is a curated catalogue, not proof that a site is safe. Reel lists catalogue links; it does not host media and does not claim a site is playable in Reel. Site logins and payment checks belong to you. An opened page is not a watched film.</p>
        ${failures ? `<div class="protection-note off" style="margin-top:8px"><span>⚠</span><span>Refresh failed: ${esc(failures)} The working copy, favourites, history and custom links were kept.</span></div>` : ""}
        <div class="row gap wrap" style="margin-top:9px">
          <button class="btn compact primary focusable" data-act="refresh-catalogue-ok">Refresh catalogue</button>
          <button class="btn compact focusable" data-act="refresh-catalogue-fail">Test failed refresh</button>
          <span class="hint">Official source: github.com/fmhy/edit · fetched only on request</span>
        </div>
      </div>
      <div class="card">
        <div class="row"><span class="eyebrow">SEARCH & BROWSE</span><div class="grow"></div><span class="hint">${FMHY_DEMO.length} sample entries shown in preview</span></div>
        <div class="row" style="margin-top:8px"><input class="field focusable" id="storeQuery" placeholder="Search the installed catalogue (no network)" aria-label="Search the installed FMHY catalogue" value="${esc(state.storeQuery)}" autocomplete="off"><button class="btn compact focusable" data-act="clear-store-query">Clear</button></div>
        <div class="hint" style="margin-top:8px">Favourites ${user.favourites.length} · History ${user.history.length} · Custom links ${user.customLinks.length}. These live in a separate user file and survive a failed or successful catalogue refresh.</div>
        <div class="section-head" style="margin:10px 0 4px"><span class="section-title">ADD CUSTOM LINK</span></div>
        <div class="row"><input class="field focusable" id="customTitle" placeholder="Title" aria-label="Custom link title" autocomplete="off"><input class="field focusable" id="customUrl" placeholder="https://… or magnet:…" aria-label="Custom link URL" autocomplete="off"><button class="btn compact focusable" data-act="add-custom-link">Add</button></div>
      </div>
    </div>
    <div class="section-head"><span class="section-title">EXTENSIONS</span><div class="grow"></div><span class="hint">separate processes · no browser settings or credentials</span></div>
    <div class="stack" style="margin-bottom:12px">
      ${state.extensions.map((e) => `<div class="ext-row">
        <div class="row-copy"><div class="row"><span class="row-title">${esc(e.name)}</span><span class="badge ${e.source === "bundled" ? "ok" : ""}">${esc(e.source)}</span></div><span class="row-detail">${esc(e.detail)}</span></div>
        <button class="toggle focusable ${e.enabled ? "on" : ""}" role="switch" aria-checked="${e.enabled}" aria-label="${esc(e.name)} enabled" data-act="ext-toggle" data-id="${esc(e.id)}" ${e.locked ? "disabled" : ""}><span></span></button>
      </div>`).join("")}
    </div>
    <div class="store-layout">
      <div class="card pad" style="padding:9px">
        <div class="eyebrow" style="padding:2px 4px 7px">CATEGORIES</div>
        <div class="cat-list" role="listbox" aria-label="FMHY categories">
          ${cats.map((c) => `<button class="cat-btn focusable ${state.storeCategory === c ? "on" : ""}" role="option" aria-selected="${state.storeCategory === c}" data-act="store-cat" data-cat="${esc(c)}"><span>${esc(c)}</span><small>${c === "All" ? FMHY_TOTAL.toLocaleString("en-US") : c === "Favourites" ? user.favourites.length : c === "History" ? user.history.length : c === "Custom links" ? user.customLinks.length : fmhyEntries().filter((e) => e.category === c).length}</small></button>`).join("")}
        </div>
      </div>
      <div class="stack">
        <div class="row"><span class="section-title">${esc(state.storeCategory)}</span><div class="grow"></div><span class="hint">${list.length} shown · catalogue entries open in Browser only</span></div>
        ${list.length ? list.join("") : `<div class="card"><strong>Nothing in this view</strong><p class="muted">${state.storeCategory === "History" ? "Opening a catalogue page adds it here. Playback history is separate and is not affected." : "Use Refresh catalogue or add a custom link."}</p></div>`}
      </div>
    </div>`;
  const sInput = $("#storeQuery");
  if (sInput) sInput.addEventListener("input", () => { state.storeQuery = sInput.value; saveState(); const pos = sInput.selectionStart; renderStore(); const n = $("#storeQuery"); if (n) { n.focus(); try { n.setSelectionRange(pos, pos); } catch (_) {} } });
}

function refreshCatalogue(ok) {
  if (!ok) {
    state.catalogue.refreshError = "network request failed (simulated).";
    saveState(); renderStore();
    toast("FMHY refresh failed. Previous copy and user data kept.", "warn");
    return;
  }
  state.catalogue.revision = `demo-refresh-${Date.now().toString(16)}`;
  state.catalogue.lastLoadedAt = fmtDateTime(new Date());
  state.catalogue.refreshError = "";
  saveState(); renderStore();
  toast(`FMHY catalogue refreshed: ${FMHY_TOTAL.toLocaleString("en-US")} entries. Favourites, history and custom links kept.`, "info");
}

function toggleFavourite(id) {
  const f = state.catalogueUser.favourites;
  const i = f.indexOf(id);
  if (i >= 0) f.splice(i, 1); else f.push(id);
  saveState(); renderStore(); if (!$("#searchPanel").hidden) renderSearch($("#searchInput").value);
  toast(i >= 0 ? "Removed from favourites." : "Saved to favourites.", "info");
}

/* ------------------------------------------------------------------ search */

function openSearch(prefill = "") {
  closeStatus();
  const panel = $("#searchPanel");
  runtime.lastFocusBeforePanel = document.activeElement;
  panel.hidden = false; $("#scrim").hidden = false;
  const input = $("#searchInput");
  input.value = prefill;
  renderSearch(prefill);
  setTimeout(() => { input.focus(); }, 30);
}
function closeSearch() {
  if ($("#searchPanel").hidden) return;
  $("#searchPanel").hidden = true;
  if ($("#statusPanel").hidden) $("#scrim").hidden = true;
  closeOsk();
  if (runtime.lastFocusBeforePanel && document.contains(runtime.lastFocusBeforePanel)) runtime.lastFocusBeforePanel.focus();
}
function combinedSearch(query) {
  const q = query.trim().toLowerCase();
  const out = [];
  if (!q) return out;
  const tokens = q.split(/\s+/);
  const match = (hay) => tokens.every((t) => hay.toLowerCase().includes(t));
  for (const w of state.watch) {
    if (match(`${w.show} ${w.title} S0${w.season}E0${w.episode}`)) out.push({ kind: "watch", title: w.title, detail: `${w.detail} · playback stays in Reel's existing player and watch tracking.`, action: "play-watch", id: w.id });
  }
  for (const m of state.library) {
    if (match(m.title)) out.push({ kind: "play", title: m.title, detail: `${m.detail} · mounted read-only.`, action: "play-library", id: m.id });
  }
  for (const e of fmhyEntries()) {
    if (match(`${e.title} ${e.description} ${e.category} ${e.section} ${e.alternatives.map((a) => a.url).join(" ")}`)) {
      out.push({ kind: "cat", title: e.title, detail: `${e.description} · ${e.section}`, url: e.url, id: e.id, magnet: !!e.magnet });
    }
  }
  return out.slice(0, 40);
}
function renderSearch(query) {
  const results = combinedSearch(query);
  const box = $("#searchResults");
  if (!query.trim()) {
    box.innerHTML = `<div class="search-empty"><strong>Search without a network</strong><br>Catalogue lookup reads the installed FMHY index. Library files are playable; watch history resumes at the saved second. FMHY entries open in Browser only and never start a torrent.</div>`;
    return;
  }
  if (!results.length) {
    box.innerHTML = `<div class="search-empty"><strong>No matches for “${esc(query)}”</strong><br>Try a title, category or site name. FMHY is a curated catalogue, not proof that a site is safe.</div>`;
    return;
  }
  const counts = { watch: results.filter((r) => r.kind === "watch").length, play: results.filter((r) => r.kind === "play").length, cat: results.filter((r) => r.kind === "cat").length };
  box.innerHTML = `<div class="hint">${counts.watch} watch history · ${counts.play} playable files · ${counts.cat} FMHY catalogue links</div>` + results.map((r) => {
    const badge = r.kind === "watch" ? `<span class="badge watch">Resume · watch history</span>` : r.kind === "play" ? `<span class="badge play">Playable in Reel · library file</span>` : `<span class="badge cat">FMHY catalogue · browser only, not playable</span>`;
    const action = r.kind === "cat"
      ? (r.magnet ? `<button class="btn compact primary focusable" data-act="handoff" data-id="${esc(r.id)}">Choose torrent for handoff…</button>` : `<button class="btn compact focusable" data-act="open-page" data-url="${esc(r.url)}" data-title="${esc(r.title)}" data-from-search="1">Open page in Browser</button>`)
      : `<button class="btn compact primary focusable" data-act="${r.action}" data-id="${esc(r.id)}">${r.kind === "watch" ? "Resume in Reel" : "Play in Reel"}</button>`;
    return `<div class="search-result"><div class="sr-head"><span class="sr-title">${esc(r.title)}</span>${badge}</div><span class="sr-detail">${esc(r.detail)}</span><div class="row">${action}</div></div>`;
  }).join("") + `<p class="store-notice">FMHY is a curated catalogue, not proof that a site is safe. Opening a page is not a watched film, and a catalogue link is never marked as playable in Reel.</p>`;
}

/* ------------------------------------------------------- browser + uBlock */

function tabById(id) { return state.browserTabs.find((t) => t.id === id); }
function hostFor(url) {
  try {
    const u = new URL(url);
    if (u.protocol === "magnet:") return "magnet";
    return u.hostname.replace(/^www\./, "");
  } catch (_) { return "reel"; }
}
function siteRuleEnabled(tab) {
  if (!tab) return true;
  const host = hostFor(tab.url);
  if (host !== "demo-stream.example") return true;
  if (tab.tempOverrideBlockingOff) return false;
  return state.siteRules[host] !== false;
}
function blockStateFor(tab) {
  const host = hostFor(tab.url);
  if (host !== "demo-stream.example") return { applies: false, enabled: true };
  if (tab.tempOverrideBlockingOff) return { applies: true, enabled: false, temp: true, host };
  const enabled = state.siteRules[host] !== false;
  return { applies: true, enabled, temp: false, host };
}
function openPageInBrowser(url, title, opts = {}) {
  // A catalogue page opens only on an explicit user action; no history is
  // collected for the catalogue itself, and opening never plays or downloads.
  let tab;
  if (opts.newTab !== false || !currentTab()) {
    tab = { id: `tab-${state.nextTabId++}`, title: title || hostFor(url), url, kind: kindForUrl(url), history: [url], historyIndex: 0, tempOverrideBlockingOff: false, busy: false, stopped: false };
    state.browserTabs.push(tab);
  } else {
    tab = currentTab();
    navigateTab(tab, url, title);
  }
  state.activeTabId = tab.id;
  runtime.browserUsed = true;
  if (opts.recordCatalogue && opts.entryId) {
    state.catalogueUser.history = [opts.entryId, ...state.catalogueUser.history.filter((x) => x !== opts.entryId)].slice(0, 30);
  }
  saveState();
  runtime.browserOpen = true;
  runtime.ublockPopupOpen = false;
  closeSearch(); closeStatus();
  setView("browser");
  toast(`Opened in browser mode: ${title || url}. Opening a page does not start playback or a download.`, "info");
}
function kindForUrl(url) {
  if (url === "reel://start" || url === "about:home") return "start";
  if (url.startsWith("https://fmhy.net") || url === "https://fmhy.net/") return "fmhy";
  if (hostFor(url) === "demo-stream.example") return "demo-stream";
  if (url === "reel-search://") return "search";
  return "external";
}
function navigateTab(tab, url, title) {
  tab.url = url; tab.kind = kindForUrl(url); tab.tempOverrideBlockingOff = false; tab.busy = false; tab.stopped = false;
  tab.title = title || (url === "reel://start" ? "Reel start" : url.startsWith("https://fmhy.net") ? "FMHY directory" : hostFor(url));
  tab.history = tab.history.slice(0, tab.historyIndex + 1);
  tab.history.push(url);
  tab.historyIndex = tab.history.length - 1;
  saveState();
}
function reloadTab(tab) {
  tab.busy = false; tab.stopped = false;
  tab.tempOverrideBlockingOff = false; // a normal reload returns to protection
  renderBrowser();
  const bs = blockStateFor(tab);
  if (bs.applies) toast(bs.enabled ? "Page reloaded. uBlock Origin protection is active before this request." : "Page reloaded. Protection is turned off for this site by your saved choice.", bs.enabled ? "info" : "warn");
  else toast("Page reloaded.", "info");
}
function newTab(url = "reel://start") {
  const tab = { id: `tab-${state.nextTabId++}`, title: url === "reel://start" ? "Reel start" : hostFor(url), url, kind: kindForUrl(url), history: [url], historyIndex: 0, tempOverrideBlockingOff: false, busy: false, stopped: false };
  state.browserTabs.push(tab);
  if (state.browserTabs.length > 8) state.browserTabs.splice(0, state.browserTabs.length - 8);
  state.activeTabId = tab.id;
  runtime.ublockPopupOpen = false;
  saveState(); renderBrowser();
}
function closeTab(id) {
  if (state.browserTabs.length <= 1) { toast("Keep at least one tab open. Use Back to Reel to leave browser mode.", "warn"); return; }
  const idx = state.browserTabs.findIndex((t) => t.id === id);
  state.browserTabs.splice(idx, 1);
  if (state.activeTabId === id) state.activeTabId = state.browserTabs[Math.max(0, idx - 1)].id;
  runtime.ublockPopupOpen = false;
  saveState(); renderBrowser();
}
function backToReel() {
  runtime.browserOpen = true;
  runtime.ublockPopupOpen = false;
  const n = state.browserTabs.length;
  state.view = "home";
  renderNav();
  $$(".view").forEach((v) => { v.hidden = v.id !== "view-home"; });
  renderHome(); updateGlassCost(); saveState();
  const tab = currentTab();
  toast(`Back in Reel. Browser stays open with ${n} tab${n === 1 ? "" : "s"}; current page kept: ${tab ? tab.title : "none"}.`, "info");
}

function browserPageHTML(tab) {
  const blocked = siteRuleEnabled(tab);
  const host = hostFor(tab.url);
  if (tab.busy) {
    return `<div class="page-message"><div class="play-circle" style="margin:0 auto 10px">◌</div><strong>${tab.stopped ? "Page stopped. Tab kept; other tabs are unaffected." : "Page is not responding…"}</strong><p class="muted">${tab.stopped ? "Reel and other tabs still work. Press Reload to try this tab again." : "You can stop only this page without closing other tabs."}</p>${tab.stopped ? `<button class="btn focusable" data-act="reload-tab">Reload tab</button>` : `<button class="btn danger focusable" data-act="stop-page">Stop this page</button>`}</div>`;
  }
  if (tab.stopped) return `<div class="page-message"><strong>Page stopped.</strong><p class="muted">This tab was stopped, its tab is still here, and other tabs were not reloaded or discarded.</p><button class="btn focusable" data-act="reload-tab">Reload tab</button></div>`;
  if (tab.kind === "start") {
    return `<div class="mock-page light"><div class="mock-site-head"><span class="mock-site-logo" style="background:linear-gradient(135deg,#f5a524,#c9760a)">R</span><strong>Reel browser start</strong><span class="chip" style="color:#182238;border-color:#18223840;background:#1822380f">local page</span></div>
      <h2>Firefox with full uBlock Origin ${UBLOCK_VERSION}</h2>
      <p>This dedicated Firefox profile restores your tabs on demand. uBlock Origin is force-installed from the pinned signed package and loads before any page request, including a page reopened at launch or a tab left open from the last session.</p>
      <div class="row gap wrap">
        <button class="btn primary focusable" data-act="open-page" data-url="https://fmhy.net/" data-title="FMHY directory">Open FMHY</button>
        <button class="btn focusable" data-act="open-page" data-url="https://demo-stream.example/watch/vivarium" data-title="Demo stream site">Open blocking test page</button>
        <button class="btn focusable" data-act="back-reel">Back to Reel</button>
      </div>
      <p><strong>Back to Reel</strong> is also a permanent bookmark on Firefox's bookmarks toolbar in the real image. It calls <span class="mono">${BRIDGE_URL}</span> on loopback, and your tabs stay open.</p></div>`;
  }
  if (tab.kind === "fmhy") {
    return `<div class="mock-page light"><div class="mock-site-head"><span class="mock-site-logo">F</span><strong>FMHY · freemediaheckyeah</strong><span class="chip" style="color:#182238;border-color:#18223840;background:#1822380f">demo page</span><span class="grow"></span><span class="hint" style="color:#4b5568">Browser mode test page</span></div>
      <h2>Curated catalogue, not proof a site is safe</h2>
      <p>This page simulates the FMHY home page in browser mode. In the image Firefox loads the real site. Reel's FMHY store index stays in Reel and never receives Firefox cookies, passwords, blocking rules or saved site switches.</p>
      <div class="grid2">
        <div class="card" style="background:#1822380d;border-color:#1822382b;box-shadow:none"><strong>Video</strong><p>Streaming sites, torrent listings and tools. Many entries play only inside their own site, so they are browser actions — not proof that direct playback works in Reel.</p></div>
        <div class="card" style="background:#1822380d;border-color:#1822382b;box-shadow:none"><strong>Privacy</strong><p>Adblocking, VPNs and browser tools. uBlock Origin is the blocking engine in Reel's browser mode; FMHY is the directory.</p></div>
      </div>
      <div class="row gap wrap" style="margin-top:12px">
        <button class="btn primary focusable" data-act="open-page" data-url="https://demo-stream.example/watch/vivarium" data-title="Demo stream site (ad blocking test)">Open ad-blocking test page</button>
        <button class="btn focusable" data-act="new-tab">New tab</button>
      </div>
      <p class="hint" style="color:#5a6476">Tip: this bright page behind Reel's glass controls shows the light-backdrop side of the material. Use the Back to Reel button above, then open Browser again: tabs and this page are still here.</p></div>`;
  }
  if (tab.kind === "demo-stream") {
    const protection = blocked
      ? `<div class="protection-note"><span>🛡</span><span><strong>uBlock Origin ${UBLOCK_VERSION} active:</strong> network requests to 3 ad/tracker hosts were blocked before load, a pop-under script was stopped and 4 cosmetic elements were removed. A visible box alone is not the only thing filtered.</span></div>`
      : tab.tempOverrideBlockingOff
        ? `<div class="protection-note off"><span>⚠</span><span><strong>Blocking is off for this page attempt only.</strong> 3 ad/tracker requests loaded and 4 unwanted elements are visible. Protection returns for the next page or reload.</span></div>`
        : `<div class="protection-note off"><span>⚠</span><span><strong>uBlock Origin is off for this site (your saved choice).</strong> 3 ad/tracker requests loaded, 4 unwanted elements visible. This site rule persists across restarts; use the shield button to turn protection back on.</span></div>`;
    return `<div class="mock-page ${blocked ? "blocked-on" : ""}">
      <div class="mock-site-head"><span class="mock-site-logo">D</span><strong>demo-stream.example</strong><span class="badge ${blocked ? "ok" : "off"}">${blocked ? "blocking on" : "blocking off"}</span><span class="grow"></span><button class="btn tiny focusable" data-act="unresponsive-page">Simulate unresponsive page</button></div>
      ${protection}
      <div class="ad-box mp4-ad"><strong>Pop-under and overlay ad</strong> — would open a new window and cover the player without a filter.</div>
      <div style="display:grid;grid-template-columns:1fr 220px;gap:12px">
        <div>
          <h2>Vivarium (demo page)</h2>
          <p>This is a mock streaming page to test blocking. It is not real content and makes no network requests. A first-party player often works only on the site; Reel does not label it as directly playable.</p>
          <div class="mock-video"><div class="sponsored ad-box" style="position:absolute;left:10px;top:10px;margin:0">Spon<span>sored overlay</span></div><button class="play-big" aria-label="Demo player">▶</button><span class="video-label">Own-site player · browser action</span></div>
          <div class="ad-box">Banner ad slot 1 — third-party request.</div>
          <div class="ad-box">Banner ad slot 2 — third-party request and tracking pixel.</div>
          <p class="hint">With blocking on, the two banners, the in-player overlay and the pop-under ad are gone before paint. With blocking off, they are visible and the page would load extra requests.</p>
        </div>
        <div>
          <div class="ad-slot ad-box"><strong>Sidebar ad</strong> — sticky element.</div>
          <div class="card"><strong>Episode list</strong><p class="small muted">S01E01 · S01E02 · S01E03</p><button class="btn compact focusable block" data-act="handoff-demo">Make a play handoff…</button></div>
        </div>
      </div>
    </div>`;
  }
  if (tab.kind === "search") {
    return `<div class="mock-page light"><div class="mock-site-head"><span class="mock-site-logo" style="background:linear-gradient(135deg,#3b82f6,#1e40af)">⌕</span><strong>Search results (local simulation)</strong></div><h2>Search results for “${esc(tab.query || tab.url)}”</h2><p>The static preview makes no external search request. In the real image Firefox's search engine handles this, with uBlock Origin active before the request starts.</p><div class="row gap wrap"><button class="btn focusable" data-act="back-reel">Back to Reel</button><button class="btn focusable" data-act="open-page" data-url="https://fmhy.net/" data-title="FMHY directory">Open FMHY</button></div></div>`;
  }
  return `<div class="mock-page"><div class="mock-site-head"><span class="mock-site-logo" style="background:linear-gradient(135deg,#5fd4ff,#2563eb)">↗</span><strong>${esc(tab.title || host)}</strong><span class="chip">${esc(tab.url)}</span></div><h2>${esc(tab.title || "Page")}</h2><p>This static preview shows a placeholder for an external page. The real image opens this address in Firefox, with the full uBlock Origin extension active before the request. No page content is fetched by this preview.</p><div class="protection-note"><span>ℹ</span><span>The page is not wrapped in a Reel capture layer. Reel's glass surfaces stay on Reel's own controls only.</span></div><div class="row gap wrap" style="margin-top:12px"><button class="btn primary focusable" data-act="back-reel">Back to Reel</button></div></div>`;
}

function ublockPopupHTML(tab) {
  const bs = blockStateFor(tab);
  const eligible = bs.applies;
  const host = hostFor(tab.url);
  const persistentOn = state.siteRules["demo-stream.example"] !== false;
  const effectiveOn = tab.tempOverrideBlockingOff ? false : persistentOn;
  const online = state.browserOnline;
  return `<div class="ublock-popup glass-heavy" role="dialog" aria-label="uBlock Origin controls">
    <div class="row"><span class="ublock-btn" style="pointer-events:none"><span class="shield">⛨</span> uBlock Origin</span><strong>${UBLOCK_VERSION}</strong><span class="chip good">checksum ✓</span></div>
    <div class="hint">Full extension · pinned signed XPI · ${esc(ublockTextState(eligible, effectiveOn, tab.tempOverrideBlockingOff))}</div>
    <div class="popup-power ${effectiveOn ? "" : "off"}">
      <button class="big-power focusable" data-act="ubo-power" aria-label="${effectiveOn ? "Turn uBlock Origin off for this site" : "Turn uBlock Origin on for this site"}" title="${effectiveOn ? "Power: on for site" : "Power: off for site"}">⏻</button>
      <div class="grow"><strong>${effectiveOn ? "Protection is on for this site" : (tab.tempOverrideBlockingOff ? "Temporary off for this page" : "Protection is off for this site")}</strong><div class="hint">${eligible ? "Power saves the per-site choice; it survives browser and system restarts." : "This page is not a blocked test site. Site state is unchanged."}</div></div>
    </div>
    ${eligible ? `<div class="row gap wrap">
      <button class="btn compact focusable" data-act="ubo-retry-off">Retry this page with blocking off</button>
      <button class="btn compact primary focusable" data-act="ubo-restore">Back to protection</button>
    </div>` : `<div class="hint">Open the demo stream tab to try per-site off, one-page retry and restore.</div>`}
    <div class="popup-row"><span class="chip ${effectiveOn ? "good" : "bad"}">${effectiveOn ? "0 ads visible · 4 elements removed" : "4 unwanted elements visible"}</span><span class="hint">simulated counts</span></div>
    <div class="row gap wrap">
      <button class="btn tiny focusable" data-act="toggle-browser-online">${online ? "Go offline (simulate)" : "Go online (simulate)"}</button>
      <span class="hint">${online ? "Online: filter lists can update from official sources." : "Offline: cached and bundled lists still block; no update attempt."}</span>
    </div>
    <div><div class="eyebrow" style="margin-bottom:4px">RULES INCLUDED · LAST LOADED ${esc(state.catalogue.lastLoadedAt.slice(11, 16) || nowHM())}</div>
      <div class="filter-list">${UBLOCK_LISTS.map(([n, s]) => `<div><span>${esc(n)}</span><span>${s} · bundled</span></div>`).join("")}</div>
      <div class="hint" style="margin-top:4px">Bundled inside the pinned 1.77.4 XPI so a first start offline still blocks. Online, uBO updates these and its official default lists from their publishers.</div></div>
    <div class="hint">Dashboard (real browser): open the per-site rule, dynamic filtering and filter-list settings from this toolbar button. Reel's FMHY catalogue never receives these rules or saved site choices.</div>
    <button class="btn compact focusable" data-act="close-ubo">Close blocking panel</button>
  </div>`;
}
function ublockTextState(eligible, effectiveOn, temp) {
  if (!eligible) return "no site-specific rule on this page";
  if (temp) return "temporary exception for one page attempt";
  return effectiveOn ? "active on this site" : "off on this site by saved choice";
}

function renderBrowser() {
  if (!state.browserTabs.length) newTab("reel://start");
  const tab = currentTab();
  if (!tab) return;
  const view = $("#view-browser");
  const canBack = tab.historyIndex > 0;
  const canForward = tab.historyIndex < tab.history.length - 1;
  const bs = blockStateFor(tab);
  const popupOpen = runtime.ublockPopupOpen;
  view.innerHTML = `<div class="browser-shell">
    ${runtime.browserPausedBySleep ? `<div class="override-banner" role="status"><span>⏸ <strong>Browser paused by sleep timer.</strong> Pages, sessions and tabs are kept; the browser process is stopped like SIGSTOP on the image, not closed.</span><button class="btn compact primary focusable" data-act="resume-browser">Resume browser</button></div>` : ""}
    <div class="browser-window prominent">
      <div class="browser-tabs" role="tablist" aria-label="Browser tabs">
        ${state.browserTabs.map((t) => `<button class="browser-tab focusable ${t.id === state.activeTabId ? "active" : ""} ${t.url.includes("demo-stream") && !t.busy ? "audible" : ""}" role="tab" aria-selected="${t.id === state.activeTabId}" data-act="select-tab" data-id="${esc(t.id)}"><span>${esc(t.title || hostFor(t.url))}</span><span class="tab-close" role="button" aria-label="Close tab ${esc(t.title || "")}" data-act="close-tab" data-id="${esc(t.id)}">×</span></button>`).join("")}
        <button class="new-tab-btn focusable" data-act="new-tab" aria-label="New tab">＋</button>
        <div class="grow"></div>
        <span class="hint" style="padding:0 8px 8px">${state.browserTabs.length} tabs kept when you return to Reel</span>
      </div>
      <div class="browser-toolbar">
        <button class="browser-navbtn focusable" data-act="browser-back" aria-label="Back" ${canBack ? "" : "disabled"}>◀</button>
        <button class="browser-navbtn focusable" data-act="browser-forward" aria-label="Forward" ${canForward ? "" : "disabled"}>▶</button>
        <button class="browser-navbtn focusable" data-act="reload-tab" aria-label="Reload page">↻</button>
        <input class="browser-address focusable" id="browserAddress" value="${esc(tab.url)}" aria-label="Address or search bar" placeholder="Address or search" autocomplete="off" spellcheck="false">
        <button class="btn compact focusable" data-act="browser-go">Go</button>
        <button class="ublock-btn focusable ${bs.applies && !siteRuleEnabled(tab) ? "off" : ""}" data-act="toggle-ubo" aria-expanded="${popupOpen}" aria-label="Blocking controls: uBlock Origin ${UBLOCK_VERSION}">${bs.applies && !siteRuleEnabled(tab) ? "⚠" : "🛡"} <span>Blocking</span><span class="count">${bs.applies ? (bs.enabled ? "on · 4 blocked" : "off") : "uBO on"}</span></button>
        <button class="btn compact back-to-reel focusable" data-act="back-reel" aria-label="Back to Reel, keep browser tabs">◀ Back to Reel</button>
      </div>
      <div class="browser-page ${tab.kind === "fmhy" || tab.kind === "start" || tab.kind === "search" ? "light-page" : ""}">
        ${tab.tempOverrideBlockingOff && !tab.busy ? `<div class="override-banner" role="status"><span>⚠ Temporary exception: blocking is off for this one page retry. This will not persist.</span><button class="btn compact primary focusable" data-act="ubo-restore">Back to protection</button></div>` : ""}
        ${(tab.kind === "demo-stream" && state.siteRules["demo-stream.example"] === false && !tab.tempOverrideBlockingOff) ? `<div class="override-banner" role="status"><span>⚠ Protection is off for this site because of your saved choice.</span><button class="btn compact primary focusable" data-act="ubo-restore">Turn protection back on</button></div>` : ""}
        ${popupOpen ? ublockPopupHTML(tab) : ""}
        ${browserPageHTML(tab)}
      </div>
    </div>
    <div class="row"><span class="hint">Browser mode is a separate Firefox process in the real image. Reel does not claim a hardened sandbox for it; Firefox keeps its own profile, passwords, sessions and downloads.</span><div class="grow"></div><span class="hint">FMHY catalogue search lives in Store and Search all.</span></div>
  </div>`;
  const addr = $("#browserAddress");
  if (addr) {
    addr.addEventListener("keydown", (e) => { if (e.key === "Enter") { e.preventDefault(); goAddress(); } });
  }
}
function goAddress() {
  const addr = $("#browserAddress");
  if (!addr) return;
  const raw = addr.value.trim();
  if (!raw) return;
  const tab = currentTab(); if (!tab) return;
  let url = raw, title = raw;
  if (!/^[a-z]+:\/\//i.test(raw) && !raw.startsWith("about:")) {
    if (raw.includes(".") || raw.includes("localhost")) url = `https://${raw}`;
    else { url = "reel-search://"; tab.query = raw; tab.kind = "search"; title = `Search: ${raw}`; }
  }
  if (url === "reel-search://") { tab.url = `Search: ${raw}`; tab.title = title; saveState(); renderBrowser(); closeOsk(); return; }
  navigateTab(tab, url, title);
  closeOsk(); renderBrowser();
  toast(`Loading ${url} with uBlock Origin active before the request.`, "info");
}
function stopUnresponsivePage() {
  const tab = tabById(runtime.unresponsiveTabId) || currentTab();
  $("#busyPage").hidden = true;
  if (!tab) return;
  tab.busy = false; tab.stopped = true;
  runtime.unresponsiveTabId = null;
  saveState(); renderBrowser();
  toast("Stopped this page only. Its tab is kept; other tabs were not reloaded or discarded.", "warn");
}

/* ---------------------------------------------------------------- handoff */

let handoffEntry = null;
function openHandoff(entryId) {
  const e = fmhyEntries().find((x) => x.id === entryId);
  if (!e) { toast("Pick a catalogue entry or a supplied magnet link first.", "warn"); return; }
  handoffEntry = e;
  const base = e.handoffTitle || e.title;
  const ep = e.handoffEpisode || "Film";
  $("#handoffTitle").value = `${base} · ${ep}`;
  $("#handoffSource").textContent = `Source: ${e.url.slice(0, 70)} · RAM-only, nothing joins a swarm before you confirm.`;
  const matches = [
    { label: `${base} (film)`, title: `${base} (film)` },
    { label: `${base} · S01E01`, title: `${base} · S01E01` },
    { label: `${base} · S01E02`, title: `${base} · S01E02` },
  ];
  $("#handoffMatches").innerHTML = `<span class="hint">Choose the match:</span>` + matches.map((m) => `<button class="btn compact focusable" data-act="handoff-match" data-title="${esc(m.title)}">${esc(m.label)}</button>`).join("") + `<span class="hint">Episode match is yours to choose; nothing is auto-selected.</span>`;
  $("#handoffModal").hidden = false;
}
function closeHandoff() { $("#handoffModal").hidden = true; handoffEntry = null; }
function confirmHandoff() {
  if (!handoffEntry) return;
  const title = $("#handoffTitle").value.trim() || handoffEntry.title;
  const source = handoffEntry.url;
  closeHandoff();
  const libId = `torrent-${Date.now()}`;
  state.library.unshift({ id: libId, title, detail: "RAM-only torrent stream · not written to disk", progress: 0 });
  openPlayer(title, "RAM-only torrent stream · existing Reel player and watch tracking", { libraryId: libId, duration: 5340, start: 0, isTorrent: true });
  toast(`Torrent handoff confirmed for “${title}”. Streaming in RAM only; watch tracking is on.`, "info");
}

/* ---------------------------------------------------------------- settings */

function pointerPreviewHTML() {
  const s = state.settings;
  const size = [24, 32, 40].includes(Number(s.pointerSize)) ? Number(s.pointerSize) : 24;
  return `<div class="pointer-stage" aria-label="Pointer preview on light and dark backgrounds">
    <span class="stage-light">over a bright page</span>
    <span class="pointer-preview" id="pointerPreview" data-contrast="${!!s.pointerContrast}" style="width:${size}px;height:${size}px;margin-left:${-size / 2}px;margin-top:${-size / 2}px">
      <svg viewBox="0 0 24 24" aria-hidden="true"><path class="ptr-shadow" d="M3.2 2.4 L3.2 19.1 L7.7 15.2 L10.7 21.3 L13.4 20.0 L10.4 14.1 L16.4 14.1 Z"/><path class="ptr-body" d="M3.2 2.4 L3.2 19.1 L7.7 15.2 L10.7 21.3 L13.4 20.0 L10.4 14.1 L16.4 14.1 Z"/></svg>
    </span>
    <span class="stage-dark">over dark video</span>
  </div>`;
}

function renderSettings() {
  const s = state.settings;
  const sc = scenario();
  $("#view-settings").innerHTML = `
    <div class="page-head"><h1 class="page-title">Settings</h1><div class="grow"></div><span class="hint">Stored on this stick only (localStorage in this preview)</span><button class="btn compact primary focusable" data-act="save-settings">Save</button></div>
    <div class="settings-layout">
      <div class="stack">
        <div class="section-title">Pointer</div>
        <div class="card">
          <div class="setting-row"><div class="setting-copy"><span class="setting-label">Pointer size</span><span class="setting-hint">Logical pixels at normal display scale. 24 is the conventional desktop size; 32 or 40 help on a TV or touch screen. One coloured pointer is used for every control; the OS arrow is never substituted.</span></div>
            <div class="setting-control"><div class="seg" role="group" aria-label="Pointer size">${[24, 32, 40].map((n) => `<button class="focusable ${Number(s.pointerSize) === n ? "on" : ""}" data-act="pointer-size" data-size="${n}" aria-pressed="${Number(s.pointerSize) === n}">${n}px</button>`).join("")}</div></div></div>
          <div class="hair"></div>
          <div class="setting-row"><div class="setting-copy"><span class="setting-label">High-contrast pointer</span><span class="setting-hint">Yellow on a thicker black keyline. Stays visible over bright pages, dark video and Reel's panels.</span></div>
            <div class="setting-control"><button class="toggle focusable ${s.pointerContrast ? "on" : ""}" role="switch" aria-checked="${!!s.pointerContrast}" aria-label="High-contrast pointer" data-act="toggle-setting" data-key="pointerContrast"><span></span></button></div></div>
          <div class="hair"></div>
          <div style="padding:10px 14px">${pointerPreviewHTML()}<div class="field-note">Live preview. If the selected pointer image cannot load, the readable fallback is this same shaped pointer at 24px with an outline. Text fields also show a visible caret and focus outline.</div></div>
        </div>

        <div class="section-title">Accessibility</div>
        <div class="card">
          <div class="setting-row"><div class="setting-copy"><span class="setting-label">Reduce motion</span><span class="setting-hint">Removes large automatic movement, springs and glitch motion. The boot screen becomes still.</span></div>
            <div class="setting-control"><button class="toggle focusable ${s.reduceMotion ? "on" : ""}" role="switch" aria-checked="${!!s.reduceMotion}" aria-label="Reduce motion" data-act="toggle-setting" data-key="reduceMotion"><span></span></button></div></div>
          <div class="hair"></div>
          <div class="setting-row"><div class="setting-copy"><span class="setting-label">Reduced transparency</span><span class="setting-hint">Uses readable tinted solid surfaces instead of backdrop blur. Bright page content no longer shows through text.</span></div>
            <div class="setting-control"><button class="toggle focusable ${s.reduceTransparency ? "on" : ""}" role="switch" aria-checked="${!!s.reduceTransparency}" aria-label="Reduced transparency" data-act="toggle-setting" data-key="reduceTransparency"><span></span></button></div></div>
          <div class="hair"></div>
          <div class="setting-row"><div class="setting-copy"><span class="setting-label">High contrast</span><span class="setting-hint">Makes boundaries and focus unambiguous. Messages always include words or icons, never colour alone.</span></div>
            <div class="setting-control"><button class="toggle focusable ${s.highContrast ? "on" : ""}" role="switch" aria-checked="${!!s.highContrast}" aria-label="High contrast" data-act="toggle-setting" data-key="highContrast"><span></span></button></div></div>
          <div class="hair"></div>
          <div class="setting-row"><div class="setting-copy"><span class="setting-label">Keyboard focus and screen reader names</span><span class="setting-hint">Focus is outlined on every control; controls carry meaningful ARIA names. A screen reader was not tested in this preview.</span></div><div class="setting-control"><span class="chip">always on</span></div></div>
        </div>

        <div class="setting-copy" style="padding:4px 2px 0"><span class="section-title">PLAYER & SESSION</span></div>
        <div class="card">
          <div class="setting-row"><div class="setting-copy"><span class="setting-label">Subtitle size</span><span class="setting-hint">mpv subtitle size.</span></div><div class="setting-control"><select class="field focusable" id="subtitleSize" aria-label="Subtitle size" style="width:96px" data-setting-input="subtitleSize"><option ${Number(s.subtitleSize) === 44 ? "selected" : ""}>44</option><option ${Number(s.subtitleSize) === 52 ? "selected" : ""}>52</option><option ${Number(s.subtitleSize) === 60 ? "selected" : ""}>60</option></select></div></div>
          <div class="hair"></div>
          <div class="setting-row"><div class="setting-copy"><span class="setting-label">Software decoding (Compatibility mode)</span><span class="setting-hint">On every boot. The boot menu Compatibility entry still works when this is off.</span></div><div class="setting-control"><button class="toggle focusable ${s.softwareDecode ? "on" : ""}" role="switch" aria-checked="${!!s.softwareDecode}" aria-label="Software decoding" data-act="toggle-setting" data-key="softwareDecode"><span></span></button></div></div>
          <div class="hair"></div>
          <div class="setting-row"><div class="setting-copy"><span class="setting-label">Sleep timer</span><span class="setting-hint">Whole viewing session. Also on the playback screen and the top bar. Stops a film and saves its position; pauses a browser and keeps its page.</span></div><div class="setting-control"><span class="chip ${s.sleepMinutes > 0 ? "warn" : ""}">${s.sleepMinutes > 0 ? `● ${s.sleepMinutes} min` : "Off"}</span><button class="btn compact focusable" data-act="open-sleep">Set timer…</button></div></div>
        </div>

        <div class="section-title">METADATA & SYNC</div>
        <div class="card">
          <div class="setting-row"><div class="setting-copy"><span class="setting-label">TMDB API key</span><span class="setting-hint">Optional. Never passed to extensions or the FMHY catalogue.</span></div><div class="setting-control" style="width:220px"><input class="field focusable" type="password" id="tmdbKey" data-setting-input="tmdbKey" value="${esc(s.tmdbKey)}" placeholder="TMDB v3 key (optional)" autocomplete="off"></div></div>
          <div class="hair"></div>
          <div class="setting-row"><div class="setting-copy"><span class="setting-label">Trakt token</span><span class="setting-hint">Only needed for optional sync.</span></div><div class="setting-control" style="width:220px"><input class="field focusable" type="password" id="traktToken" data-setting-input="traktToken" value="${esc(s.traktToken)}" placeholder="Trakt access token" autocomplete="off"></div></div>
          <div class="hair"></div>
          <div class="setting-row"><div class="setting-copy"><span class="setting-label">Sync watch state</span><span class="setting-hint">Your own WebDAV folder or S3 bucket. No paid Reel server.</span></div><div class="setting-control"><button class="toggle focusable ${s.syncEnabled ? "on" : ""}" role="switch" aria-checked="${!!s.syncEnabled}" aria-label="Sync watch state" data-act="toggle-setting" data-key="syncEnabled"><span></span></button></div></div>
          <div class="hair"></div>
          <div class="setting-row"><div class="setting-copy"><span class="setting-label">Bug report</span><span class="setting-hint">Secrets are replaced with “set (hidden)”.</span></div><div class="setting-control"><button class="btn compact focusable" data-act="bug-report">Save bug report</button></div></div>
        </div>
      </div>

      <div class="stack">
        <div class="section-title">Liquid glass</div>
        <div class="card prominent">
          <div class="setting-row"><div class="setting-copy"><span class="setting-label">Effect quality</span><span class="setting-hint">Full samples the backdrop with restrained blur, edge light and optional colour fringe. Reduced lowers blur and layers. Off uses solid tinted surfaces (non-glass fallback).</span></div></div>
          <div style="padding:0 14px 10px"><div class="seg" role="group" aria-label="Glass quality">${["full", "reduced", "off"].map((g) => `<button class="focusable ${s.glass === g ? "on" : ""}" data-act="glass-mode" data-mode="${g}" aria-pressed="${s.glass === g}">${g === "full" ? "Full" : g === "reduced" ? "Reduced" : "Off"}</button>`).join("")}</div></div>
          <div class="hair"></div>
          <div class="setting-row"><div class="setting-copy"><span class="setting-label">Simulate moving backdrop</span><span class="setting-hint">For checking glass over moving content. Glass cost is shown live; motion stops automatically if Reduce motion is on or a film plays.</span></div><div class="setting-control"><button class="toggle focusable ${s.motionBackdrop ? "on" : ""}" role="switch" aria-checked="${!!s.motionBackdrop}" aria-label="Simulate moving backdrop" data-act="toggle-setting" data-key="motionBackdrop"><span></span></button></div></div>
          <div class="hair"></div>
          <div style="padding:10px 14px">
            <div class="glass-meter" id="glassMeter"></div>
            <div class="hint" style="margin-top:7px">Only Reel's own surfaces are glassed. The effect is limited to the window, frozen when nothing behind it changes, suspended behind video, and never wraps page text, videos or site controls. The browser page stays sharp and untouched.</div>
          </div>
        </div>

        <div class="section-title">Browser & blocking</div>
        <div class="card">
          <div class="row"><span class="row-title">Firefox + full uBlock Origin ${UBLOCK_VERSION}</span><div class="grow"></div><span class="chip good" title="Pinned signed XPI checksum">${UBLOCK_SHA.slice(0, 8)}… ✓</span></div>
          <p class="small muted" style="line-height:1.45">Pinned signed XPI from addons.mozilla.org, force-installed by Firefox policy before web requests start. Engine, rules and per-site controls are the real upstream uBlock Origin extension, not Firefox's built-in tracking protection and not a homemade list.</p>
          <div class="row gap wrap" style="margin-top:8px"><button class="btn compact focusable" data-act="nav" data-view="browser">Open Browser</button><span class="hint">${state.browserOnline ? "online · lists can update" : "offline · bundled lists kept"}</span></div>
          <pre class="code" style="margin-top:8px">- uBlock filters + Badware, Privacy, Quick fixes, Unbreak
- EasyList, EasyPrivacy, URL Haus
- Loaded from inside the 1.77.4 package; online updates keep caching
- Last loaded ${esc(state.catalogue.lastLoadedAt)} · policy at /usr/lib/firefox/distribution</pre>
        </div>

        <div class="section-title">WireGuard & network</div>
        <div class="card">
          <div class="row"><span class="row-title">${state.wg.up ? "Tunnel interface up" : "WireGuard off"}</span><div class="grow"></div><span class="chip ${state.wg.up ? "warn" : ""}">${state.wg.up ? "interface up" : "not started"}</span></div>
          <p class="small muted" style="line-height:1.45">A profile on the stick never starts a tunnel at boot. ${state.wg.up ? `Interface ${state.wg.profile.replace(/\.conf$/, "")} may be up, but that is not proof that all traffic, DNS or WebRTC queries use it. The internet probe is shown separately in System status.` : `Profile ${state.wg.profile} is available but stopped. Start it manually only when you choose.`}</p>
          <div class="row gap wrap" style="margin-top:8px">${state.wg.up ? `<button class="btn compact danger focusable" data-act="wg-down">Stop WireGuard</button>` : `<button class="btn compact focusable" data-act="wg-up">Start WireGuard (${esc(state.wg.profile)})</button>`}<button class="btn compact focusable" data-act="open-status">Open network details</button></div>
        </div>

        <div class="section-title">Shortcuts without a pointer</div>
        <div class="card">
          <pre class="code">Arrows / Tab   move focus between visible entries
Enter / OK     open the selected item
Esc / Back     leave menu or go back; Close button leaves menus
Backspace      erase one character; Backspace remote key works in fields
P              pause/resume the interface (“Paused” overlay)
Ctrl+K         search FMHY + library + history
l              cycle sleep timer on playback screen · q/Esc stops and saves</pre>
        </div>
      </div>
    </div>`;
  updateGlassCost();
}

function applySettings() {
  const s = state.settings;
  document.body.dataset.glass = ["full", "reduced", "off"].includes(s.glass) ? s.glass : "full";
  document.body.dataset.reducedTransparency = String(!!s.reduceTransparency);
  document.body.dataset.highContrast = String(!!s.highContrast);
  document.body.dataset.reduceMotion = String(!!s.reduceMotion);
  applyPointer();
  const wallpaper = $(".wallpaper");
  if (wallpaper) wallpaper.classList.toggle("moving", !!s.motionBackdrop && !s.reduceMotion && s.glass !== "off" && !runtime.player.active);
  updateGlassCost();
}
function glassStats() {
  const s = state.settings;
  if (s.glass === "off") return { blur: 0, layers: 1, label: "off · solid fallback", state: "Off: no blur, no refraction, solid tinted surfaces", suspended: false };
  const suspended = runtime.player.active || document.body.dataset.video === "true";
  if (s.reduceTransparency) return { blur: 0, layers: 2, label: "reduced transparency · tinted solid", state: "Reduced transparency: blur off, readable tinted surfaces, 2 layers", suspended };
  if (s.glass === "reduced") return { blur: 6, layers: 2, label: "reduced · blur 6px", state: suspended ? "Suspended during video" : "Reduced: blur 6px, 2 layers, no colour fringe", suspended };
  return { blur: 14, layers: 3, label: "full · blur 14px", state: suspended ? "Suspended during video" : "Full: blur 14px, 3 layers, edge light + optional chromatic fringe", suspended };
}
function updateGlassCost() {
  const st = glassStats();
  const gl = $("#glassCost");
  if (gl) gl.textContent = `glass: ${st.label}${st.suspended ? " · paused for video" : ""}`;
  const bar = $("#statusbar");
  if (bar) bar.classList.toggle("suspended", st.suspended);
  const meter = $("#glassMeter");
  if (meter) {
    const s = state.settings;
    const active = !st.suspended && s.glass !== "off" && !s.reduceTransparency;
    const motionOn = s.motionBackdrop && !s.reduceMotion && s.glass !== "off" && !st.suspended;
    meter.innerHTML = `<div class="glass-stat"><b>${st.blur}px</b>backdrop blur ${st.suspended ? "(suspended)" : ""}</div>
      <div class="glass-stat"><b>${st.layers}</b>glass layers drawn per surface</div>
      <div class="glass-stat"><b>${active ? (motionOn ? "moving sample" : "idle-stopped") : "0 work"}</b>backdrop sampling state</div>
      <div class="glass-stat"><b>${s.reduceMotion ? "motion off" : (st.suspended ? "video: off" : "bounded")}</b>motion / suspension</div>
      <div class="hint" style="grid-column:1/-1">${esc(st.state)}. Measures here are descriptive, not benchmark numbers; real CPU, memory and frame-time numbers need the built image.</div>`;
  }
}

/* --------------------------------------------------------- status panel */

function sp(label, value, cls = "") {
  return `<div class="fact-row"><span class="fact-key">${esc(label)}</span><span class="fact-val ${cls}">${value}</span></div>`;
}
function renderStatusPanel() {
  const sc = scenario();
  const date = new Date();
  $("#panelDate").textContent = `${date.toDateString()} · guest clock`;
  const wgUp = state.wg.up;
  const wgIface = state.wg.profile.replace(/\.conf$/, "");
  const wgText = wgUp
    ? `Interface ${wgIface} up · handshake 18s ago. <span class="sub">An up tunnel is not proof that all traffic, DNS or WebRTC queries use it. The internet result above is measured separately.</span>`
    : `WireGuard off. <span class="sub">Profile ${esc(state.wg.profile)} exists on the stick but is not started automatically.</span>`;
  const battCls = sc.batteryPct >= 0 ? "" : "";
  const body = $("#statusBody");
  body.innerHTML = `
    <div class="scenario-row">
      <span class="hint">Preview scenario:</span>
      <select class="field focusable" id="scenarioSelect" aria-label="Preview network and power scenario" style="height:30px;flex:1;min-width:180px">${SCENARIO_ORDER.map((k) => `<option value="${k}" ${state.scenario === k ? "selected" : ""}>${esc(SCENARIOS[k].label)}</option>`).join("")}</select>
    </div>
    <div class="hint">These facts come from the guest: Linux /proc and NetworkManager in the image. They are not the host Mac's totals. The static preview lets you switch scenarios to show real failure states.</div>
    <div class="section-title">NETWORK · SEPARATE FACTS</div>
    <div class="tray-group">
      ${sp("Interface", `${signalHTML(sc.strength, sc.wifiOn)} <span>${esc(sc.iface)}</span>`)}
      ${sp("Address", `<span class="mono">${esc(sc.addr)}</span>${sc.addr === "No IPv4 address" || sc.addr === "No address" ? `<span class="sub">Shown separately from the interface and DHCP, so one fact cannot hide another.</span>` : ""}`)}
      ${sp("DHCP / method", esc(sc.dhcp))}
      ${sp("Internet", `<span class="${sc.ok === "good" ? "good" : "bad"}">${esc(sc.internet)}</span><span class="sub">HTTP 204 probe through normal routing. Interface state alone is not used.</span>`, sc.ok === "good" ? "good" : "bad")}
      ${sp("Last measured", esc(sc.last) + ` · shown even when the network is down`)}
      ${sp("WireGuard", wgText, wgUp ? "warn" : "")}
      <div class="row gap wrap"><button class="btn compact focusable" data-act="${wgUp ? "wg-down" : "wg-up"}" ${!sc.connected && !wgUp ? "disabled" : ""}>${wgUp ? "Stop WireGuard" : `Start WireGuard (${esc(state.wg.profile)})`}</button><span class="hint">${wgUp ? "Stopping restores the interface state." : "Never auto-started from a profile file."}</span></div>
    </div>

    <div class="section-title">WI-FI & BLUETOOTH</div>
    <div class="tray-group">
      <div class="tray-inline"><span class="fact-key">Wi-Fi</span>${signalHTML(sc.strength, sc.wifiOn)}<span class="grow small">${sc.wifiOn ? `on · ${state.wifi.ssid || "not joined"}` : "off"}</span><button class="toggle focusable ${sc.wifiOn ? "on" : ""}" role="switch" aria-checked="${sc.wifiOn}" aria-label="Wi-Fi radio" data-act="wifi-toggle"><span></span></button></div>
      <div class="hair"></div>
      <div class="tray-inline"><span class="fact-key">Bluetooth</span><span class="grow small">${sc.btOn ? "on" : "off"}</span><button class="toggle focusable ${sc.btOn ? "on" : ""}" role="switch" aria-checked="${sc.btOn}" aria-label="Bluetooth radio" data-act="bt-toggle"><span></span></button></div>
      <div class="hair"></div>
      <div class="row"><input class="field focusable" id="wifiPassword" type="password" placeholder="${state.wifi.ssid ? `Password for ${esc(state.wifi.ssid)}` : "Select a network, then enter its password"}" aria-label="Wi-Fi password" autocomplete="new-password" style="height:32px"><button class="btn compact primary focusable" data-act="wifi-connect">Connect</button></div>
      <div class="row gap wrap"><button class="btn compact focusable" data-act="wifi-scan">Scan</button><button class="btn compact focusable" data-act="wifi-disconnect">Disconnect</button><button class="btn compact focusable" data-act="wifi-forget">Forget</button></div>
      <div class="stack" style="gap:4px">${state.wifi.nets.length ? state.wifi.nets.map((n) => `<button class="wifi-item cat-btn ${state.wifi.ssid === n.ssid ? "on" : ""} focusable" data-act="wifi-pick" data-ssid="${esc(n.ssid)}">${signalHTML(n.strength, true)}<span class="grow" style="text-align:left">${esc(n.ssid)}</span><small>${esc(n.detail)}</small></button>`).join("") : `<span class="hint">${sc.wifiOn ? "Press Scan to list nearby networks." : "Turn Wi-Fi on to scan."}</span>`}</div>
      <div class="row gap wrap"><button class="btn compact focusable" data-act="bt-scan">Scan Bluetooth</button>${state.bt.devices.length ? `<span class="hint">${state.bt.devices.map((d) => `${d.name} (${d.status})`).join(" · ")}</span>` : `<span class="hint">No devices listed yet.</span>`}</div>
    </div>

    <div class="section-title">GUEST RESOURCES & POWER</div>
    <div class="tray-group">
      <div class="tray-inline"><span class="fact-key">CPU</span><span class="meter grow"><span class="meter-fill" style="width:${sc.cpu}%"></span></span><span class="res-num mono">${sc.cpu}%</span></div>
      <div class="tray-inline"><span class="fact-key">Memory</span><span class="meter grow"><span class="meter-fill" style="width:${sc.mem}%"></span></span><span class="res-num mono">${sc.mem}%</span></div>
      <div class="tray-inline"><span class="fact-key">RAM</span><span class="grow small">${esc(sc.ram)} · ${esc(sc.uptime)}</span></div>
      <div class="tray-inline"><span class="fact-key">Battery</span><span class="grow small">${sc.batteryPct >= 0 ? `${sc.batteryPct}% · ${sc.batteryCharging ? "charging" : "on battery"}` : (sc.batteryText === "AC power · No battery" ? "AC power · No battery" : "No battery")}</span></div>
      <div class="hint">No battery reading is invented. With no battery, Reel says “No battery” or “AC”.</div>
    </div>
    <div class="row gap wrap" style="margin-top:2px"><button class="btn compact focusable" data-act="bug-report">Save bug report</button><div class="grow"></div><button class="btn compact danger focusable" data-act="power-off">Power off</button></div>`;
  const sel = $("#scenarioSelect");
  if (sel) sel.addEventListener("change", () => {
    state.scenario = sel.value;
    applySettings(); saveState(); updateStatusBar(); renderStatusPanel();
    setStatus(`Preview scenario: ${SCENARIOS[state.scenario].label}. ${SCENARIOS[state.scenario].internet}`, "info");
  });
}

function openStatus() {
  closeSearch();
  runtime.lastFocusBeforePanel = document.activeElement;
  renderStatusPanel();
  $("#statusPanel").hidden = false; $("#scrim").hidden = false;
}
function closeStatus() {
  if ($("#statusPanel").hidden) return;
  $("#statusPanel").hidden = true;
  if ($("#searchPanel").hidden) $("#scrim").hidden = true;
  closeOsk();
}

function updateStatusBar() {
  const sc = scenario();
  const d = new Date();
  const hm = nowHM();
  $("#barClock").textContent = hm;
  $("#barNet").textContent = sc.short;
  $("#barNetIcon").textContent = sc.short === "Online" ? "≋" : sc.short === "No internet" ? "⚠" : "⊘";
  $("#barNetIcon").title = sc.short;
  const netBtn = $("#statusOpen");
  if (netBtn) netBtn.setAttribute("aria-label", `System status: ${sc.short}. ${sc.addr}. ${sc.batteryText}. CPU ${sc.cpu}%, memory ${sc.mem}%. Open details.`);
  const pw = $("#barPower");
  if (pw) {
    pw.textContent = sc.batteryPct >= 0 ? `${sc.batteryPct}%${sc.batteryCharging ? " ⚡" : ""}` : "AC";
    pw.title = sc.batteryPct >= 0 ? `Battery ${sc.batteryPct}% ${sc.batteryCharging ? "charging" : "on battery"}` : sc.batteryText;
  }
  $("#barCpu").textContent = `${sc.cpu}%`;
  $("#barMem").textContent = `${sc.mem}%`;
  const chip = $("#sleepChip");
  if (chip) chip.textContent = state.settings.sleepMinutes > 0 ? `${state.settings.sleepMinutes}m` : "Off";
  const ps = $("#playerSleepLabel"); if (ps) ps.textContent = state.settings.sleepMinutes > 0 ? `${state.settings.sleepMinutes} min` : "Off";
  updateSleepLabels();
}

/* ------------------------------------------------------------ sleep timer */

const SLEEP_OPTIONS = [0, 15, 30, 45, 60, 90];
function openSleep() {
  runtime.lastFocusBeforePanel = document.activeElement;
  renderSleepModal();
  $("#sleepModal").hidden = false;
}
function closeSleep() { $("#sleepModal").hidden = true; }
function renderSleepModal() {
  const cur = Number(state.settings.sleepMinutes) || 0;
  $("#sleepOptions").innerHTML = SLEEP_OPTIONS.map((m) => `<button class="timer-opt focusable ${cur === m ? "on" : ""}" data-act="sleep-set" data-min="${m}" aria-pressed="${cur === m}">${m === 0 ? "Off" : `${m} min`}</button>`).join("");
  $("#sleepTest").hidden = !(cur > 0);
  renderSleepState();
}
function renderSleepState() {
  const box = $("#sleepState");
  if (!box) return;
  const cur = Number(state.settings.sleepMinutes) || 0;
  if (!cur || !runtime.sleepDeadline) {
    box.textContent = "Sleep timer is off. Clearing the timer takes effect immediately; playback and browser pages continue.";
    box.classList.remove("on");
    return;
  }
  const left = Math.max(0, runtime.sleepDeadline - Date.now());
  const mm = Math.floor(left / 60000); const ss = Math.floor((left % 60000) / 1000);
  const end = new Date(runtime.sleepDeadline);
  const where = runtime.player.active ? "the current film" : (state.view === "browser" || runtime.browserOpen ? "browser mode (current page is paused, not lost)" : "the viewing session");
  box.textContent = `Sleep timer: ${cur} min · ${mm}m ${String(ss).padStart(2, "0")}s left · ends ${String(end.getHours()).padStart(2, "0")}:${String(end.getMinutes()).padStart(2, "0")} · applies to ${where}.`;
  box.classList.add("on");
}
function updateSleepLabels() { if (!$("#sleepModal").hidden) renderSleepState(); }
function setSleepTimer(min) {
  min = Number(min) || 0;
  state.settings.sleepMinutes = min;
  if (runtime.sleepTick) { clearInterval(runtime.sleepTick); runtime.sleepTick = null; }
  if (min > 0) {
    runtime.sleepDeadline = Date.now() + min * 60000;
    runtime.sleepTick = setInterval(() => {
      renderSleepState();
      updateStatusBar();
      if (runtime.sleepDeadline && Date.now() >= runtime.sleepDeadline) expireSleepTimer();
    }, 1000);
  } else runtime.sleepDeadline = null;
  saveState();
  if (state.view === "settings") { /* update chip only; modal remains if open */ }
  if (!$("#sleepModal").hidden) renderSleepModal(); else renderSleepState();
  updateStatusBar();
  if ($("#view-player") && runtime.player.active) { /* labels updated above */ }
  const msg = min > 0 ? `Sleep timer set to ${min} minutes. Ends at ${new Date(runtime.sleepDeadline).toTimeString().slice(0, 5)}.` : "Sleep timer off. Playback and browser pages continue.";
  setStatus(msg, min > 0 ? "warn" : "info");
  toast(msg, min > 0 ? "warn" : "info");
  if (state.view === "settings" && $("#sleepModal").hidden) renderSettings();
}
function cycleSleepFromPlayer() {
  const i = SLEEP_OPTIONS.indexOf(Number(state.settings.sleepMinutes) || 0);
  const next = SLEEP_OPTIONS[(i + 1) % SLEEP_OPTIONS.length];
  setSleepTimer(next);
  if (runtime.player.active) {
    const box = $("#playerSleepLabel"); if (box) box.textContent = next > 0 ? `${next} min` : "Off";
    const hint = $("#playerHint"); if (hint) hint.textContent = next > 0 ? `Sleep timer: ${next} min — stops the film and saves position · l changes` : "Sleep timer off · l cycles sleep timer · q / Esc stops and saves";
  }
}
function expireSleepTimer() {
  if (runtime.sleepTick) { clearInterval(runtime.sleepTick); runtime.sleepTick = null; }
  runtime.sleepDeadline = null;
  state.settings.sleepMinutes = 0;
  saveState();
  closeSleep();
  if (runtime.player.active) {
    stopPlayer("Sleep timer ended: film stopped. Position saved on the stick.", true);
    setStatus("Sleep timer ended: film stopped and its position was saved. Timer is off.", "warn");
    toast("Sleep timer ended: film stopped and its position was saved.", "warn");
  } else if (runtime.browserUsed) {
    runtime.browserPausedBySleep = true;
    setView("browser");
    renderBrowser();
    setStatus("Sleep timer ended: browser paused. Tabs and current page were kept; resume when you are ready. Timer is off.", "warn");
    toast("Sleep timer ended: browser paused, page kept. Timer is off.", "warn");
  } else {
    setStatus("Sleep timer ended: session idle. Timer is off.", "info");
    toast("Sleep timer ended. Timer is off.", "info");
  }
  updateStatusBar();
  if (state.view === "settings") renderSettings();
}

/* ---------------------------------------------------------------- player */

function openPlayer(title, detail, opts = {}) {
  runtime.player.active = true;
  runtime.player.playing = true;
  runtime.player.title = title;
  runtime.player.detail = detail;
  runtime.player.libraryId = opts.libraryId || null;
  runtime.player.dur = opts.duration || 5400;
  runtime.player.pos = opts.start || 0;
  runtime.player.watchId = opts.watchId || null;
  runtime.playerSaveId = opts.watchId || (opts.libraryId ? `watch-${opts.libraryId}` : null);
  runtime.playerPaused = false;
  document.body.dataset.video = "true";
  $("#player").hidden = false;
  $("#playerTitle").textContent = title;
  $("#playerDetail").textContent = detail;
  $("#playerMode").textContent = state.settings.softwareDecode ? "software decode · Compatibility" : "hardware decode";
  $("#playerPicture").classList.remove("paused");
  $("#playerPause").textContent = "Pause";
  updatePlayerUI();
  clearInterval(runtime.player.timer);
  runtime.player.timer = setInterval(() => {
    if (!runtime.player.active || !runtime.player.playing) return;
    runtime.player.pos = Math.min(runtime.player.dur, runtime.player.pos + 2);
    updatePlayerUI();
    if (runtime.player.pos >= runtime.player.dur) stopPlayer("Film finished. Watch state saved on the stick.", true);
  }, 1000);
  applySettings(); updateGlassCost();
  setStatus(`Playing “${title}”. ${state.settings.softwareDecode ? "Software decoding." : "Hardware decoding."}`, "info");
  setTimeout(() => { const b = $("#playerBack"); if (b) b.focus({ preventScroll: true }); }, 20);
}
function updatePlayerUI() {
  const p = runtime.player;
  $("#playerPos").textContent = fmtPos(p.pos);
  $("#playerDur").textContent = fmtPos(p.dur);
  $("#playerMeter").style.width = `${Math.min(100, (p.pos / Math.max(1, p.dur)) * 100)}%`;
  const sl = $("#playerSleepLabel"); if (sl) sl.textContent = state.settings.sleepMinutes > 0 ? `${state.settings.sleepMinutes} min` : "Off";
  const hint = $("#playerHint");
  if (hint) hint.textContent = state.settings.sleepMinutes > 0
    ? `Sleep timer: ${state.settings.sleepMinutes} min — stops the film and saves position · l changes · q / Esc stops`
    : "Sleep timer off · l cycles sleep timer · q / Esc stops and saves position";
}
function togglePlayerPause() {
  const p = runtime.player; if (!p.active) return;
  p.playing = !p.playing;
  runtime.playerPaused = !p.playing;
  $("#playerPicture").classList.toggle("paused", !p.playing);
  $("#playerPause").textContent = p.playing ? "Pause" : "Resume";
  updatePlayerUI();
  if (!p.playing) toast("Film paused. Position stays saved in watch state.", "info");
}
function saveWatchProgress(title, libraryId, pos, dur, watchId, finished = false) {
  const progress = Math.min(100, Math.round((pos / Math.max(1, dur)) * 100));
  let row = watchId ? state.watch.find((w) => w.id === watchId) : null;
  if (!row) row = state.watch.find((w) => w.libraryId === libraryId);
  if (!row) {
    row = { id: `watch-${state.nextWatchId++}`, libraryId: libraryId || null, title, show: title.split(" · ")[0].replace(/\.\w+$/, ""), season: 1, episode: 1, progress: 0, position: 0, duration: dur, detail: "" };
    state.watch.push(row);
  }
  row.position = pos; row.duration = dur; row.progress = progress;
  const left = Math.max(0, Math.ceil((dur - pos) / 60));
  row.detail = finished ? "Finished" : `${left} min left`;
  const lib = libraryId ? state.library.find((m) => m.id === libraryId) : null;
  if (lib) lib.progress = progress;
  state.watch.sort((a, b) => (a.id === "watch-1" ? -1 : 0) - (b.id === "watch-1" ? -1 : 0));
  saveState();
}
function stopPlayer(message = "Stopped. Watch state saved on the stick.", fromTimer = false) {
  const p = runtime.player; if (!p.active) return;
  clearInterval(p.timer); p.timer = null;
  saveWatchProgress(p.title, p.libraryId, p.pos, p.dur, p.watchId, p.pos >= p.dur - 2);
  p.active = false; p.playing = false;
  document.body.dataset.video = "false";
  $("#player").hidden = true;
  applySettings(); updateGlassCost();
  runtime.playerPaused = false;
  setStatus(message, fromTimer ? "warn" : "info");
  if (!fromTimer) toast(message, "info");
  renderCurrentView();
  if (runtime.booted) $("#app").focus({ preventScroll: true });
  if (fromTimer && state.settings.sleepMinutes === 0) { /* timer UI refreshed by caller */ }
}

function playLibrary(libraryId) {
  const item = state.library.find((m) => m.id === libraryId);
  if (!item) return;
  const w = state.watch.find((x) => x.libraryId === libraryId);
  openPlayer(item.title, w ? `Resume at ${fmtPos(w.position)} · saved on the stick` : "Read-only file · progress saved on the stick", { libraryId, duration: w ? w.duration : 5400, start: w ? w.position : 0, watchId: w ? w.id : null });
}
function playWatch(watchId) {
  const w = state.watch.find((x) => x.id === watchId);
  if (!w) return;
  openPlayer(w.title, `Resume at ${fmtPos(w.position)} · S0${w.season}E0${w.episode}`, { libraryId: w.libraryId, duration: w.duration, start: w.position, watchId: w.id });
}

/* ------------------------------------------------------------- OSK (touch) */

const OSK_ROWS = [
  ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "-", "_"],
  ["q", "w", "e", "r", "t", "y", "u", "i", "o", "p", "@"],
  ["a", "s", "d", "f", "g", "h", "j", "k", "l", ":", "/"],
  ["shift", "z", "x", "c", "v", "b", "n", "m", ".", "backspace"],
  ["hide", "space", "enter"],
];
function isEditable(el) {
  return !!el && (el.tagName === "TEXTAREA" || (el.tagName === "INPUT" && !["checkbox", "radio", "button", "submit", "range", "file"].includes(el.type)));
}
function fieldLabel(el) {
  if (!el) return "";
  if (el.getAttribute("aria-label")) return el.getAttribute("aria-label");
  const lab = el.closest("label");
  if (lab && lab.childNodes[0] && lab.childNodes[0].textContent) return lab.childNodes[0].textContent.trim();
  return el.placeholder || el.id || "text field";
}
function openOsk(el) {
  if (!isEditable(el)) return;
  if (!el.id) el.id = `edit-${Date.now()}-${Math.floor(Math.random() * 1000)}`;
  runtime.oskTargetId = el.id;
  const secret = el.type === "password";
  $("#oskTarget").textContent = `Typing in: ${fieldLabel(el)}${secret ? " · password hidden" : ""}`;
  renderOsk();
  const osk = $("#osk");
  if (osk.hidden) { osk.hidden = false; document.body.classList.add("osk-open"); }
  setTimeout(() => { try { el.scrollIntoView({ block: "center", behavior: state.settings.reduceMotion ? "auto" : "smooth" }); } catch (_) {} }, 20);
}
function closeOsk() {
  if ($("#osk").hidden) return;
  $("#osk").hidden = true;
  document.body.classList.remove("osk-open");
  runtime.oskTargetId = null;
}
function renderOsk() {
  const keys = $("#oskKeys");
  const shift = runtime.oskShift;
  keys.innerHTML = OSK_ROWS.map((row) => `<div class="osk-row">${row.map((k) => {
    if (k === "shift") return `<button class="osk-key special focusable ${shift ? "shift-on" : ""}" data-osk="shift" aria-pressed="${shift}" aria-label="Shift">${shift ? "⇧ Shift on" : "⇧ Shift"}</button>`;
    if (k === "backspace") return `<button class="osk-key special focusable" data-osk="backspace" aria-label="Backspace, erase one character">⌫ Backspace</button>`;
    if (k === "hide") return `<button class="osk-key special focusable" data-osk="hide" aria-label="Hide on-screen keyboard">Hide</button>`;
    if (k === "space") return `<button class="osk-key space focusable" data-osk=" " aria-label="Space">Space</button>`;
    if (k === "enter") return `<button class="osk-key special focusable" data-osk="enter" aria-label="Enter">Enter ↵</button>`;
    const ch = shift && /[a-z]/.test(k) ? k.toUpperCase() : k;
    return `<button class="osk-key focusable" data-osk="${esc(ch)}" aria-label="${esc(ch)}">${esc(ch)}</button>`;
  }).join("")}</div>`).join("");
}
function oskTarget() {
  const el = runtime.oskTargetId ? document.getElementById(runtime.oskTargetId) : null;
  if (!el || !document.contains(el) || !isEditable(el)) return null;
  return el;
}
function insertAtCaret(el, text) {
  if (!el || el.disabled || el.readOnly) return;
  const value = el.value ?? "";
  let start = typeof el.selectionStart === "number" ? el.selectionStart : value.length;
  let end = typeof el.selectionEnd === "number" ? el.selectionEnd : start;
  if (start > value.length) start = value.length;
  if (end > value.length) end = value.length;
  if (end < start) end = start;
  el.value = value.slice(0, start) + text + value.slice(end);
  const pos = start + text.length;
  try { el.setSelectionRange(pos, pos); } catch (_) {}
  el.dispatchEvent(new Event("input", { bubbles: true }));
  el.dispatchEvent(new Event("change", { bubbles: true }));
}
function eraseAtCaret(el) {
  if (!el || el.disabled || el.readOnly) return;
  const value = el.value ?? "";
  let start = typeof el.selectionStart === "number" ? el.selectionStart : value.length;
  let end = typeof el.selectionEnd === "number" ? el.selectionEnd : start;
  if (start === end) {
    if (start === 0) return;
    start -= 1;
  }
  el.value = value.slice(0, start) + value.slice(end);
  try { el.setSelectionRange(start, start); } catch (_) {}
  el.dispatchEvent(new Event("input", { bubbles: true }));
  el.dispatchEvent(new Event("change", { bubbles: true }));
}
function pressOsk(key) {
  const el = oskTarget();
  if (!el) { closeOsk(); return; }
  if (key === "hide") { closeOsk(); return; }
  if (key === "shift") { runtime.oskShift = !runtime.oskShift; renderOsk(); return; }
  if (key === "backspace") {
    if (typeof el.setRangeText === "function") {
      // Use the same caret logic as physical Backspace, never touching another field.
      eraseAtCaret(el);
    }
    return;
  }
  if (key === "enter") {
    el.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", code: "Enter", bubbles: true, cancelable: true }));
    if (el.id === "searchInput") { /* live search already; hide keyboard on Enter */ closeOsk(); }
    if (el.id === "browserAddress") { goAddress(); }
    return;
  }
  insertAtCaret(el, key);
  if (el.type !== "password" && /^[A-Z]$/.test(key)) { runtime.oskShift = false; renderOsk(); }
}

/* --------------------------------------------------------------- UI pause */

function setUiPaused(paused) {
  if (runtime.paused === paused) return;
  runtime.paused = paused;
  $("#pauseOverlay").hidden = !paused;
  if (paused) {
    runtime.oskWasOpen = !$("#osk").hidden;
    runtime.oskTargetAtPause = runtime.oskTargetId;
    setStatus("Paused. Interface stopped; pointer and text entry recover when you resume.", "warn");
    setTimeout(() => { const r = $("#pauseResume"); if (r) r.focus(); }, 20);
  } else {
    if (runtime.oskWasOpen && runtime.oskTargetAtPause) {
      const el = document.getElementById(runtime.oskTargetAtPause);
      if (el) { el.focus({ preventScroll: true }); openOsk(el); }
    }
    setStatus("Resumed. Pointer and text entry are active again.", "info");
    if (runtime.player.active) { const b = $("#playerBack"); if (b) b.focus({ preventScroll: true }); }
    else { const a = $("#app"); if (a) a.focus({ preventScroll: true }); }
  }
}

/* ------------------------------------------------------------ remote keys */

function visibleFocusables() {
  // Follow the topmost layer so arrows and Select work inside dialogs, the
  // playback controls, panels and the on-screen keyboard without a pointer.
  const layers = ["#osk", "#handoffModal", "#sleepModal", "#busyPage", "#player", "#statusPanel", "#searchPanel"];
  let root = null;
  for (const sel of layers) {
    const node = $(sel);
    if (node && !node.hidden) { root = node; break; }
  }
  if (!root) root = $("#app");
  return $$(".focusable", root).filter((el) => !el.disabled && el.offsetParent !== null && el.getAttribute("aria-hidden") !== "true" && !el.closest("[hidden]"));
}
function moveRemoteFocus(dir) {
  const list = visibleFocusables();
  if (!list.length) return;
  const current = document.activeElement;
  let idx = list.indexOf(current);
  if (idx < 0) idx = dir > 0 ? -1 : list.length;
  idx = (idx + dir + list.length) % list.length;
  const next = list[idx];
  next.focus({ preventScroll: false });
  next.classList.add("remote-focus");
  setTimeout(() => next.classList.remove("remote-focus"), 900);
  try { next.scrollIntoView({ block: "nearest", behavior: state.settings.reduceMotion ? "auto" : "smooth" }); } catch (_) {}
}
function remoteSelect() {
  const el = document.activeElement;
  if (el && (el.classList.contains("focusable") || el.tagName === "INPUT" || el.tagName === "SELECT")) {
    if (isEditable(el)) { openOsk(el); return; }
    el.click();
  } else {
    const list = visibleFocusables();
    if (list.length) { list[0].focus(); list[0].classList.add("remote-focus"); }
  }
}
function remoteBackspace() {
  const el = document.activeElement;
  if (isEditable(el)) { eraseAtCaret(el); return; }
  const t = oskTarget();
  if (t) { eraseAtCaret(t); return; }
  toast("No text field is selected. Select a field first, then Backspace erases at its caret.", "info");
}
function closeTop() {
  if (!$("#handoffModal").hidden) { closeHandoff(); return; }
  if (!$("#sleepModal").hidden) { closeSleep(); return; }
  if (!$("#busyPage").hidden) { $("#busyPage").hidden = true; return; }
  if (!$("#osk").hidden) { closeOsk(); return; }
  if (!$("#statusPanel").hidden) { closeStatus(); return; }
  if (!$("#searchPanel").hidden) { closeSearch(); return; }
  if (runtime.ublockPopupOpen) { runtime.ublockPopupOpen = false; renderBrowser(); return; }
  if (runtime.player.active) { stopPlayer("Stopped. Watch state saved on the stick."); return; }
  if (state.view !== "home") { setView("home"); return; }
  toast("Nothing to close. Choose an item or open a menu.", "info");
}
function remoteAction(kind) {
  switch (kind) {
    case "back": if (state.view === "browser" && $("#statusPanel").hidden && $("#searchPanel").hidden && !runtime.player.active) browserBack(); else if (state.view !== "home") setView("home"); else toast("Already at Home.", "info"); break;
    case "up": moveRemoteFocus(-1); break;
    case "down": moveRemoteFocus(1); break;
    case "select": remoteSelect(); break;
    case "backspace": remoteBackspace(); break;
    case "close": closeTop(); break;
    case "pause": setUiPaused(!runtime.paused); break;
  }
}
function browserBack() {
  const tab = currentTab(); if (!tab) return;
  if (!$("#statusPanel").hidden || !$("#searchPanel").hidden || runtime.ublockPopupOpen) { runtime.ublockPopupOpen = false; closeStatus(); closeSearch(); renderBrowser(); return; }
  if (tab.historyIndex > 0) { tab.historyIndex--; tab.url = tab.history[tab.historyIndex]; tab.kind = kindForUrl(tab.url); tab.title = tab.kind === "fmhy" ? "FMHY directory" : tab.kind === "start" ? "Reel start" : hostFor(tab.url); tab.tempOverrideBlockingOff = false; tab.busy = false; tab.stopped = false; saveState(); renderBrowser(); }
  else backToReel();
}
function browserForward() {
  const tab = currentTab(); if (!tab) return;
  if (tab.historyIndex < tab.history.length - 1) { tab.historyIndex++; tab.url = tab.history[tab.historyIndex]; tab.kind = kindForUrl(tab.url); tab.title = tab.kind === "fmhy" ? "FMHY directory" : tab.kind === "start" ? "Reel start" : hostFor(tab.url); tab.tempOverrideBlockingOff = false; tab.busy = false; tab.stopped = false; saveState(); renderBrowser(); }
}

/* ----------------------------------------------------------- event wiring */

function onActClick(e) {
  const el = e.target.closest("[data-act]");
  if (!el) return;
  if (el.closest("#osk")) return;
  const act = el.dataset.act;
  switch (act) {
    case "nav": setView(el.dataset.view); break;
    case "open-search": openSearch(""); break;
    case "open-status": openStatus(); break;
    case "open-sleep": openSleep(); break;
    case "play-watch": playWatch(el.dataset.id); break;
    case "play-library": playLibrary(el.dataset.id); break;
    case "refresh-library": state.library = DEMO_LIBRARY.map((m) => ({ ...m })); saveState(); renderLibrary(); toast(`Found ${state.library.length} playable files. Read-only media stays read-only.`, "info"); break;
    case "stream-magnet": {
      const input = $("#magnetInput"); const v = input ? input.value.trim() : "";
      if (!v) { toast("Paste a magnet link or a .torrent URL first.", "warn"); break; }
      openHandoff("fmhy-4");
      break;
    }
    case "handoff": openHandoff(el.dataset.id); break;
    case "handoff-demo": openHandoff("fmhy-4"); break;
    case "handoff-match": $("#handoffTitle").value = el.dataset.title; break;
    case "add-share": {
      const loc = ($("#shareLocation") && $("#shareLocation").value.trim()) || "";
      if (!loc) { toast("A share needs a server or URL.", "warn"); break; }
      const name = ($("#shareName") && $("#shareName").value.trim()) || loc;
      const proto = (($("#shareProtocol") && $("#shareProtocol").value.trim().toLowerCase()) || "smb");
      state.shares.push({ id: `share-${state.nextShareId++}`, name, protocol: proto, location: loc, mounted: false });
      saveState(); closeOsk(); renderShares(); toast("Share saved. Press Mount. Credentials stay in settings.json on the stick.", "info"); break;
    }
    case "share-toggle": { const sh = state.shares.find((s) => s.id === el.dataset.id); if (sh) { sh.mounted = !sh.mounted; saveState(); renderShares(); toast(sh.mounted ? `Mounted ${sh.name} read-only.` : `Unmounted ${sh.name}.`, "info"); } break; }
    case "share-remove": state.shares = state.shares.filter((s) => s.id !== el.dataset.id); saveState(); renderShares(); toast("Share removed.", "info"); break;
    case "fav": toggleFavourite(el.dataset.id); break;
    case "store-cat": state.storeCategory = el.dataset.cat; saveState(); renderStore(); break;
    case "refresh-catalogue-ok": refreshCatalogue(true); break;
    case "refresh-catalogue-fail": refreshCatalogue(false); break;
    case "clear-store-query": state.storeQuery = ""; saveState(); renderStore(); break;
    case "add-custom-link": {
      const t = $("#customTitle") ? $("#customTitle").value.trim() : "";
      const u = $("#customUrl") ? $("#customUrl").value.trim() : "";
      if (!/^(https?:\/\/|magnet:)/i.test(u)) { toast("A custom link needs an http(s):// or magnet: address.", "warn"); break; }
      state.catalogueUser.customLinks.push({ title: t || u.slice(0, 48), url: u, note: "User custom link · browser action only" });
      saveState(); closeOsk(); renderStore(); toast("Custom link saved. A catalogue refresh never replaces it.", "info"); break;
    }
    case "ext-toggle": {
      const ext = state.extensions.find((x) => x.id === el.dataset.id);
      if (ext && !ext.locked) { ext.enabled = !ext.enabled; saveState(); renderStore(); toast(`${ext.name} ${ext.enabled ? "enabled" : "disabled"}. Extension host gets no settings, browser profile or API keys.`, "info"); }
      break;
    }
    case "open-page": {
      const entry = fmhyEntries().find((x) => x.url === el.dataset.url);
      openPageInBrowser(el.dataset.url, el.dataset.title, { recordCatalogue: !!entry, entryId: entry && entry.id });
      break;
    }
    case "back-reel": backToReel(); break;
    case "select-tab": { state.activeTabId = el.dataset.id; runtime.ublockPopupOpen = false; saveState(); renderBrowser(); break; }
    case "close-tab": e.stopPropagation(); closeTab(el.dataset.id); break;
    case "new-tab": newTab("reel://start"); break;
    case "browser-back": browserBack(); break;
    case "browser-forward": browserForward(); break;
    case "reload-tab": reloadTab(currentTab()); break;
    case "browser-go": goAddress(); break;
    case "toggle-ubo": runtime.ublockPopupOpen = !runtime.ublockPopupOpen; renderBrowser(); break;
    case "close-ubo": runtime.ublockPopupOpen = false; renderBrowser(); break;
    case "ubo-power": {
      const tab = currentTab();
      if (tab && hostFor(tab.url) === "demo-stream.example") {
        const effectiveOn = tab.tempOverrideBlockingOff ? false : state.siteRules["demo-stream.example"] !== false;
        state.siteRules["demo-stream.example"] = !effectiveOn;
        tab.tempOverrideBlockingOff = false; // explicit site choice replaces a temporary exception
        saveState(); renderBrowser();
        toast(!effectiveOn ? "uBlock Origin turned off for this site. Saved choice; survives restarts." : "uBlock Origin turned on for this site. Protection restored.", !effectiveOn ? "warn" : "info");
      } else toast("No site-specific blocking rule applies to this page.", "info");
      break;
    }
    case "ubo-retry-off": {
      const tab = currentTab();
      if (tab && hostFor(tab.url) === "demo-stream.example") {
        if (state.siteRules["demo-stream.example"] === false) state.siteRules["demo-stream.example"] = true;
        tab.tempOverrideBlockingOff = true;
        saveState(); renderBrowser();
        toast("Retrying this page with blocking off for one page attempt. This override will not persist.", "warn");
      }
      break;
    }
    case "ubo-restore": {
      const tab = currentTab();
      if (tab) {
        tab.tempOverrideBlockingOff = false;
        if (hostFor(tab.url) === "demo-stream.example") state.siteRules["demo-stream.example"] = true;
        saveState(); renderBrowser();
        toast("Back to protection: uBlock Origin is active for this site again.", "info");
      }
      break;
    }
    case "toggle-browser-online": state.browserOnline = !state.browserOnline; saveState(); renderBrowser(); toast(state.browserOnline ? "Browser online: filter lists can update." : "Browser offline: bundled/cached lists still block; no update attempt.", "info"); break;
    case "unresponsive-page": {
      const tab = currentTab(); if (!tab) break;
      tab.busy = true; tab.stopped = false; runtime.unresponsiveTabId = tab.id;
      renderBrowser();
      setTimeout(() => { if (tabById(runtime.unresponsiveTabId) && tabById(runtime.unresponsiveTabId).busy) $("#busyPage").hidden = false; }, 900);
      break;
    }
    case "stop-page": stopUnresponsivePage(); break;
    case "resume-browser": runtime.browserPausedBySleep = false; renderBrowser(); toast("Browser resumed. Pages and tabs kept.", "info"); break;
    case "pointer-size": state.settings.pointerSize = Number(el.dataset.size) || 24; saveState(); applySettings(); renderSettings(); break;
    case "toggle-setting": {
      const k = el.dataset.key; if (!(k in state.settings)) break;
      state.settings[k] = !state.settings[k];
      saveState(); applySettings();
      if (state.view === "settings") renderSettings();
      if (state.view === "home") renderHome();
      break;
    }
    case "glass-mode": state.settings.glass = el.dataset.mode; saveState(); applySettings(); if (state.view === "settings") renderSettings(); toast(`Glass quality: ${el.dataset.mode}. ${el.dataset.mode === "off" ? "Non-glass solid fallback." : el.dataset.mode === "reduced" ? "Lower blur and layers; no fringe." : "Full backdrop blur and layered glass."}`, "info"); break;
    case "save-settings": saveState(); toast("Settings saved on the stick (localStorage in this preview).", "info"); break;
    case "bug-report": toast("Bug report saved to reel-state/reports (simulated). Secrets replaced with “set (hidden)”.", "info"); break;
    case "power-off": closeStatus(); closeSearch(); closeSleep(); closeOsk(); runtime.player.active = false; document.body.dataset.video = "false"; $("#player").hidden = true; setView("home"); setTimeout(startBoot, 80); break;
    case "wg-up": {
      const sc = scenario();
      if (!sc.connected) { toast("WireGuard needs a working interface. Connect Wi-Fi or Ethernet first.", "warn"); break; }
      state.wg.up = true; saveState(); if (state.view === "settings") renderSettings(); if (!$("#statusPanel").hidden) renderStatusPanel(); updateStatusBar(); toast("WireGuard interface started manually. Internet probe stays separate; interface state is not proof all traffic uses the tunnel.", "warn"); break;
    }
    case "wg-down": state.wg.up = false; saveState(); if (state.view === "settings") renderSettings(); if (!$("#statusPanel").hidden) renderStatusPanel(); toast("WireGuard stop requested. Interface is going down.", "info"); break;
    case "sleep-set": setSleepTimer(Number(el.dataset.min)); break;
    case "wifi-toggle": {
      const sc = scenario();
      sc.wifiOn = !sc.wifiOn; sc.strength = sc.wifiOn ? 55 : 0;
      if (!sc.wifiOn) { sc.short = "No connection"; sc.ok = "bad"; sc.connected = false; sc.internet = `No connection. Last measured: ${sc.last}.`; }
      state.wifi.nets = []; renderStatusPanel(); updateStatusBar();
      toast(sc.wifiOn ? "Wi-Fi radio on. Press Scan to list networks." : "Wi-Fi radio off. The last measured result stays visible.", "info"); break;
    }
    case "bt-toggle": { const sc = scenario(); sc.btOn = !sc.btOn; if (!sc.btOn) state.bt.devices = []; renderStatusPanel(); updateStatusBar(); toast(sc.btOn ? "Bluetooth on. Scan for devices." : "Bluetooth off.", "info"); break; }
    case "wifi-scan": {
      const sc = scenario();
      if (!sc.wifiOn) { toast("Turn Wi-Fi on first.", "warn"); break; }
      state.wifi.nets = [{ ssid: "HomeNet", detail: "WPA2 · 82%", strength: 82 }, { ssid: "HomeNet-5G", detail: "WPA2 · 64%", strength: 64 }, { ssid: "Studio-guest", detail: "WPA2 · 46%", strength: 46 }, { ssid: "Cafe open", detail: "open · 28%", strength: 28 }];
      renderStatusPanel(); toast(`${state.wifi.nets.length} networks found (simulated scan).`, "info"); break;
    }
    case "wifi-pick": state.wifi.ssid = el.dataset.ssid; renderStatusPanel(); break;
    case "wifi-connect": {
      const pw = $("#wifiPassword");
      if (!state.wifi.ssid) { toast("Pick a network in the list first. Press Scan if the list is empty.", "warn"); break; }
      const ssid = state.wifi.ssid;
      if (pw) pw.value = "";
      state.wifi.password = "";
      const sc = scenario();
      sc.wifiOn = true; sc.strength = 76; sc.connected = true; sc.ok = "good"; sc.short = "Online";
      sc.iface = "wlan0 (Wi-Fi) · connected"; sc.addr = "192.168.1.42/24";
      sc.dhcp = "DHCP (automatic) · gateway 192.168.1.1 · DNS 192.168.1.1";
      const at = nowHM(); sc.internet = `Internet reachable (HTTP 204) at ${at}`; sc.last = `reachable at ${at}`;
      state.wifi.nets = state.wifi.nets.map((n) => ({ ...n }));
      renderStatusPanel(); updateStatusBar();
      toast(`Connected to ${ssid}. Saved for the next boot; the password field was cleared.`, "info"); break;
    }
    case "wifi-disconnect": {
      const sc = scenario(); const prev = sc.last;
      sc.wifiOn = false; sc.strength = 0; sc.connected = false; sc.ok = "bad"; sc.short = "No connection";
      sc.iface = "wlan0 (Wi-Fi) · disconnected"; sc.addr = "No IPv4 address"; sc.dhcp = "DHCP (automatic) · no lease while disconnected";
      sc.internet = `No connection. Last measured: ${prev}.`;
      renderStatusPanel(); updateStatusBar(); toast("Wi-Fi disconnected. Last measured internet result is kept with its time.", "info"); break;
    }
    case "wifi-forget": state.wifi.ssid = ""; state.wifi.password = ""; state.wifi.nets = []; renderStatusPanel(); toast("Saved Wi-Fi network forgotten. Password removed from settings.", "info"); break;
    case "bt-scan": {
      const sc = scenario();
      if (!sc.btOn) { toast("Turn Bluetooth on first.", "warn"); break; }
      state.bt.devices = [{ name: "WH-1000XM5", status: "connected" }, { name: "MX Master 3S", status: "not paired" }];
      renderStatusPanel(); toast(`${state.bt.devices.length} Bluetooth devices found (simulated scan).`, "info"); break;
    }
    default: break;
  }
}

function bindStatic() {
  $("#boot").addEventListener("click", finishBoot);
  $("#boot").addEventListener("pointerdown", finishBoot);
  $("#brandHome").addEventListener("click", () => setView("home"));
  $("#openSearch").addEventListener("click", () => openSearch(""));
  $("#openSleep").addEventListener("click", openSleep);
  $("#statusOpen").addEventListener("click", openStatus);
  $("#statusDone").addEventListener("click", closeStatus);
  $("#scrim").addEventListener("click", () => { closeStatus(); closeSearch(); });
  $("#searchClose").addEventListener("click", closeSearch);
  $("#searchInput").addEventListener("input", (e) => renderSearch(e.target.value));
  $("#sleepClose").addEventListener("click", closeSleep);
  $("#sleepClear").addEventListener("click", () => setSleepTimer(0));
  $("#sleepTest").addEventListener("click", expireSleepTimer);
  $("#handoffClose").addEventListener("click", closeHandoff);
  $("#handoffCancel").addEventListener("click", closeHandoff);
  $("#handoffConfirm").addEventListener("click", confirmHandoff);
  $("#handoffModal").addEventListener("click", (e) => { if (e.target === $("#handoffModal")) closeHandoff(); });
  $("#sleepModal").addEventListener("click", (e) => { if (e.target === $("#sleepModal")) closeSleep(); });
  $("#oskHide").addEventListener("click", closeOsk);
  $("#playerBack").addEventListener("click", () => stopPlayer("Stopped. Watch state saved on the stick."));
  $("#playerPause").addEventListener("click", togglePlayerPause);
  $("#playerSleep").addEventListener("click", () => { openSleep(); });
  $("#pauseResume").addEventListener("click", () => setUiPaused(false));
  $("#busyWait").addEventListener("click", () => { $("#busyPage").hidden = true; });
  $("#busyStop").addEventListener("click", stopUnresponsivePage);
  document.addEventListener("click", onActClick);

  // OSK keys: prevent focus loss from the current field, then insert only to
  // the stored target. Focus moving to another field updates the target in focusin.
  $("#osk").addEventListener("pointerdown", (e) => { if (e.target.closest("[data-osk], #oskHide")) e.preventDefault(); });
  $("#osk").addEventListener("click", (e) => {
    const keyEl = e.target.closest("[data-osk]");
    if (keyEl) { pressOsk(keyEl.dataset.osk); return; }
    if (e.target.closest("#oskHide")) closeOsk();
  });
  // Dynamic setting inputs such as selects (subtitle size) use change events.
  document.addEventListener("input", (e) => {
    const t = e.target;
    if (t.id === "libraryQuery" || t.id === "storeQuery") return; // handled by view binder
    if (t.dataset && t.dataset.settingInput) {
      state.settings[t.dataset.settingInput] = t.value; saveState();
    }
  });
  document.addEventListener("change", (e) => {
    const t = e.target;
    if (t.dataset && t.dataset.settingInput) {
      const k = t.dataset.settingInput;
      state.settings[k] = t.type === "checkbox" ? t.checked : (k === "subtitleSize" ? Number(t.value) : t.value);
      saveState(); applySettings();
    }
  });

  document.addEventListener("focusin", (e) => {
    const t = e.target;
    if (t.closest && t.closest("#osk")) return;
    if (isEditable(t)) openOsk(t);
    else if (!t.closest || !t.closest("#osk")) {
      // Tabbing or clicking to a button leaves the editable field: hide the
      // keyboard so stale text cannot go to the previous field.
      if (!$("#osk").hidden) closeOsk();
    }
  });
  document.addEventListener("focusout", (e) => {
    const t = e.target;
    if (isEditable(t)) {
      // If focus moves to OSK (we prevent that on pointerdown) keep keyboard;
      // clicking a different field is handled by focusin and updates target.
      setTimeout(() => {
        const a = document.activeElement;
        if (a && isEditable(a)) { openOsk(a); return; }
        if (a && a.closest && a.closest("#osk")) return;
        if (!$("#osk").hidden) closeOsk();
      }, 0);
    }
  });

  $$(".remote-btn").forEach((b) => b.addEventListener("click", () => remoteAction(b.dataset.remote)));
  // Remote directional pad also works with pointer hover/click, and does not
  // require hover: buttons are labelled, always reachable with Tab.
  window.addEventListener("keydown", onKeyDown);
  window.addEventListener("beforeunload", () => { saveState(); });
}

function onKeyDown(e) {
  if (!runtime.booted) {
    // Any key continues from the boot screen; pointer is not required.
    if (!e.ctrlKey && !e.metaKey && !e.altKey) { e.preventDefault(); finishBoot(); }
    return;
  }
  if (runtime.paused) {
    if (e.key === "p" || e.key === "P" || e.key === "Escape") { e.preventDefault(); setUiPaused(false); }
    return;
  }
  const t = e.target;
  const inField = isEditable(t) || t.tagName === "SELECT" || t.tagName === "TEXTAREA";
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") { e.preventDefault(); openSearch(""); return; }
  if (e.key === "P" && !inField) { e.preventDefault(); setUiPaused(true); return; }
  if (e.key === "p" && !inField) { e.preventDefault(); setUiPaused(true); return; }

  if (runtime.player.active) {
    if (e.key === "Escape" || e.key === "q" || e.key === "Q") { e.preventDefault(); stopPlayer("Stopped. Watch state saved on the stick."); return; }
    if (e.key === "l" || e.key === "L") { e.preventDefault(); cycleSleepFromPlayer(); return; }
    if (e.key === " " && !inField) { e.preventDefault(); togglePlayerPause(); return; }
    return;
  }
  if (!$("#handoffModal").hidden || !$("#sleepModal").hidden || !$("#busyPage").hidden) {
    if (e.key === "Escape") { e.preventDefault(); closeTop(); }
    return;
  }
  if (e.key === "Escape") {
    e.preventDefault(); closeTop(); return;
  }
  if (inField) {
    // Physical keyboard still works. Backspace and arrows stay native in fields.
    if (e.key === "Enter" && (t.id === "searchInput")) { e.preventDefault(); closeOsk(); }
    return;
  }
  if (e.key === "Backspace") { e.preventDefault(); remoteBackspace(); return; }
  if (e.key === "ArrowDown" || e.key === "ArrowRight") { e.preventDefault(); moveRemoteFocus(1); return; }
  if (e.key === "ArrowUp" || e.key === "ArrowLeft") { e.preventDefault(); moveRemoteFocus(-1); return; }
  if (e.key === "Enter" || e.key === " ") {
    const el = document.activeElement;
    if (el && el !== document.body && el !== $("#app") && (el.classList.contains("focusable") || el.tagName === "BUTTON")) {
      if (e.key === " ") e.preventDefault();
      // Native buttons already activate on Enter/Space; non-buttons click here.
      if (el.tagName !== "BUTTON") { e.preventDefault(); el.click(); }
    }
  }
}

/* ------------------------------------------------------------------- start */

function init() {
  $("#barVersion").textContent = `REEL ${VERSION}`;
  applySettings();
  renderNav();
  updateStatusBar();
  // Status bar clock and sleep countdown refresh once per second.
  setInterval(() => { updateStatusBar(); if (!$("#sleepModal").hidden) renderSleepState(); }, 1000);
  bindStatic();
  setInterval(() => { if (state.view === "home" && runtime.booted && !runtime.player.active && !runtime.paused) { /* keep dynamic watch progress visible without heavy redraws */ } }, 15000);
  startBoot();
}
init();
