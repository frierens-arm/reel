/* Reel web preview. The views, copy and behaviour follow app/reel/ui/app.slint
   and app/reel/src/ui.rs. The player itself is not part of the page. */

const $ = (sel, root = document) => root.querySelector(sel);
const $$ = (sel, root = document) => Array.from(root.querySelectorAll(sel));
const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));

const VERSION = "0.2.0";

const DEMO_LIBRARY = [
  { title: "Arrival (2016).mkv", detail: "2.1 GB", progress: 0 },
  { title: "Blade Runner 2049 (2017).mkv", detail: "4.3 GB", progress: 0 },
  { title: "Dune Part Two (2024).mkv", detail: "5.8 GB", progress: 0 },
  { title: "Everything Everywhere All at Once (2022).mkv", detail: "3.4 GB", progress: 0 },
  { title: "Perfect Days (2023).mkv", detail: "2.6 GB", progress: 0 },
  { title: "Spirited Away (2001).mkv", detail: "1.9 GB", progress: 0 },
  { title: "The Bear S03E01.mkv", detail: "S03E01 · 1.2 GB", progress: 0 },
  { title: "The Bear S03E02.mkv", detail: "S03E02 · 980 MB", progress: 0 },
  { title: "Frieren S01E12.mkv", detail: "S01E12 · 780 MB", progress: 0 },
  { title: "Frieren S01E13.mkv", detail: "S01E13 · 810 MB", progress: 0 },
  { title: "Past Lives (2023).mkv", detail: "1.7 GB", progress: 0 },
  { title: "Aftersun (2022).mkv", detail: "1.4 GB", progress: 0 },
];

const state = {
  view: 0,
  library: DEMO_LIBRARY,
  continueList: [
    { title: "Frieren · The Hero of the Village", detail: "S01E12 · 9 min left", progress: 78 },
    { title: "The Bear · Tomorrow", detail: "S03E02 · 14 min left", progress: 62 },
    { title: "Dune Part Two (2024).mkv", detail: "41 min left", progress: 55 },
    { title: "Perfect Days (2023).mkv", detail: "87 min left", progress: 24 },
  ],
  shares: [
    { id: "share-1", name: "Living room NAS", protocol: "smb", location: "192.168.1.20/media", mounted: false },
    { id: "share-2", name: "Studio WebDAV", protocol: "webdav", location: "https://dav.example.net/reel", mounted: true },
  ],
  extensions: [
    { id: "intro-db", name: "Intro database", detail: "Skips anime openings and endings with public AniSkip timings.", enabled: true, source: "curated" },
    { id: "next-up", name: "Next up", detail: "Picks the next episode from the files you already have. No network.", enabled: false, source: "curated" },
  ],
  wifiOn: true,
  wifiStrength: 68,
  wifiList: [],
  ssid: "",
  btOn: false,
  btList: [],
  panelStatus: "",
  syncEnabled: false,
  netLabel: "wlan0 · up",
  ip: "192.168.1.42/24",
  trayOpen: false,
};

/* --------------------------------------------------------------- helpers */

function signalHTML(strength, on) {
  let bars = "";
  for (let i = 0; i < 4; i++) {
    const lit = on && strength > i * 25;
    bars += `<i class="${lit ? "on" : ""}"></i>`;
  }
  return bars;
}

function setSignal(node, strength, on) {
  if (!node) return;
  node.innerHTML = signalHTML(strength, on);
}

function poster(tone, size) {
  const style = size === "sm" ? "width:30px;height:40px;flex-basis:30px;font-size:10px" : size === "md" ? "width:32px;height:42px;flex-basis:32px;font-size:11px" : "";
  return `<span class="poster tone-${tone}" style="${style}">▶</span>`;
}

function playCircle(size, primary) {
  return `<button class="play-circle ${primary ? "primary" : ""}" style="width:${size}px;height:${size}px;font-size:${Math.round(size * 0.36)}px" aria-label="Play">▶</button>`;
}

function setStatus(text) {
  $("#shelfStatus").textContent = text;
}

function setPanelStatus(text) {
  state.panelStatus = text;
  const node = $("#panelStatus");
  node.textContent = text;
  node.hidden = text === "";
}

function setBanner(text) {
  const node = $("#banner");
  if (!text) {
    node.hidden = true;
    $("#shelfDot").classList.remove("warn");
    return;
  }
  $("#bannerText").textContent = text;
  node.hidden = false;
  $("#shelfDot").classList.add("warn");
}

function play(title) {
  setStatus("Playing with software decoding.");
  window.clearTimeout(play.timer);
  play.timer = window.setTimeout(() => {
    setStatus("Stopped. Watch state saved on the stick.");
    void title;
  }, 2600);
}

/* ------------------------------------------------------------------ home */

function renderHome() {
  const stack = $("#homeStack");
  const first = state.continueList[0];
  let html = "";

  if (first) {
    html += `
      <div class="hero">
        <div class="hero-inner">
          <div class="hero-copy">
            <span class="hero-eyebrow">CONTINUE WATCHING</span>
            <span class="hero-title">${esc(first.title)}</span>
            <span class="hero-detail">${esc(first.detail)}</span>
            <div class="grow"></div>
            <div class="hero-progress">
              <span class="meter"><span class="meter-fill" style="width:${first.progress}%"></span></span>
              <span>${first.progress}% watched</span>
            </div>
            <div class="hero-actions">
              <button class="btn primary" data-play="${esc(first.title)}">Resume</button>
              <span class="hero-note">Reel remembers the exact second.</span>
            </div>
          </div>
          <div class="hero-play">${playCircle(62, true)}</div>
        </div>
      </div>`;
  } else {
    html += `
      <div class="glass hero-empty">
        <span class="hero-title">Nothing to continue yet</span>
        <span class="hero-detail">Open the library, pick a file, and Reel remembers where you stop.</span>
        <button class="btn primary" data-nav="1">Open Library</button>
      </div>`;
  }

  const rest = state.continueList.slice(1);
  if (rest.length) {
    html += `
      <div class="section-head">
        <span class="section-title">CONTINUE WATCHING</span>
        <div class="grow"></div>
        <span class="hint-105">Saved on the stick</span>
      </div>`;
    html += `<div class="list continue-list">`;
    rest.forEach((row, idx) => {
      html += `
        <div class="glass continue-row" data-play="${esc(row.title)}">
          ${poster((idx + 1) % 4)}
          <div class="continue-copy">
            <span class="continue-title">${esc(row.title)}</span>
            <span class="continue-detail">${esc(row.detail)}</span>
          </div>
          <div class="continue-progress">
            <span class="meter"><span class="meter-fill" style="width:${row.progress}%"></span></span>
            <span>${row.progress}%</span>
          </div>
          ${playCircle(30, false)}
        </div>`;
    });
    html += `</div>`;
  }

  const count = state.library.length;
  html += `
    <div class="section-head">
      <span class="section-title">RECENTLY ADDED</span>
      <div class="grow"></div>
      <span class="hint-105">${count === 1 ? "1 title on this machine" : `${count} titles on this machine`}</span>
      <button class="btn compact" data-nav="1">See all</button>
    </div>`;

  if (count === 0) {
    html += `<div class="empty-card"><span class="empty-title">No video files found</span>
      <span class="empty-body">Mount a disk or a network share, then press Refresh in the Library.</span></div>`;
  } else {
    const recent = state.library.slice(0, 4);
    const left = recent.filter((_, i) => i % 2 === 0);
    const right = recent.filter((_, i) => i % 2 === 1);
    const tile = (row, idx, tone) => `
      <div class="glass recent-tile" data-play="${esc(row.title)}">
        ${poster(tone, "sm")}
        <div class="recent-copy">
          <span class="recent-title">${esc(row.title)}</span>
          <span class="recent-detail">${esc(row.detail)}</span>
        </div>
        ${playCircle(24, false)}
      </div>`;
    html += `
      <div class="recent-grid">
        <div class="recent-col">${left.map((row, i) => tile(row, i, (i * 2) % 4)).join("")}</div>
        <div class="recent-col">${right.map((row, i) => tile(row, i, (i * 2 + 1) % 4)).join("")}</div>
      </div>`;
  }

  stack.innerHTML = html;
}

/* --------------------------------------------------------------- library */

function renderLibrary() {
  const count = state.library.length;
  $("#libraryChip").textContent = count === 1 ? "1 title" : `${count} titles`;
  $("#libraryEmpty").hidden = count !== 0;
  const list = $("#libraryList");
  list.innerHTML = state.library.map((row, idx) => `
    <div class="glass library-row" data-play="${esc(row.title)}">
      ${poster(idx % 4, "md")}
      <div class="row-copy">
        <span class="row-title">${esc(row.title)}</span>
        <span class="row-detail">${esc(row.detail)}</span>
      </div>
      ${row.progress > 0 ? `<span class="row-pct">${row.progress}%</span>` : ""}
      <button class="btn compact primary" data-play="${esc(row.title)}">Play</button>
    </div>`).join("");
}

/* ---------------------------------------------------------------- shares */

function renderShares() {
  $("#sharesEmpty").hidden = state.shares.length !== 0;
  $("#sharesList").innerHTML = state.shares.map((s) => `
    <div class="glass share-row">
      <span class="share-dot ${s.mounted ? "mounted" : ""}"></span>
      <div class="share-copy">
        <span class="share-name">${esc(s.name)}</span>
        <span class="share-detail">${esc(s.protocol + " · " + s.location)}</span>
      </div>
      <span class="chip ${s.mounted ? "on" : ""}">${s.mounted ? "mounted" : "offline"}</span>
      <button class="btn compact" data-share-toggle="${s.id}">${s.mounted ? "Unmount" : "Mount"}</button>
      <button class="btn compact danger" data-share-remove="${s.id}">Remove</button>
    </div>`).join("");
}

/* ----------------------------------------------------------------- store */

function renderExtensions() {
  $("#extEmpty").hidden = state.extensions.length !== 0;
  $("#extList").innerHTML = state.extensions.map((e) => `
    <div class="glass ext-row">
      <span class="ext-icon"><i></i><i></i><i></i><i></i></span>
      <div class="ext-copy">
        <div class="ext-head">
          <span class="ext-name">${esc(e.name)}</span>
          <span class="chip">${esc(e.source)}</span>
        </div>
        <span class="ext-detail">${esc(e.detail)}</span>
      </div>
      <button class="btn compact" data-ext-settings="${e.id}">Settings</button>
      <button class="toggle ${e.enabled ? "on" : ""}" role="switch" aria-checked="${e.enabled}" data-ext-flip="${e.id}"><span></span></button>
    </div>`).join("");
}

/* --------------------------------------------------------------- the tray */

const WIFI_NETWORKS = [
  { ssid: "HomeNet", detail: "WPA2", strength: 82, active: true, secured: true },
  { ssid: "HomeNet-5G", detail: "WPA2", strength: 64, active: false, secured: true },
  { ssid: "Studio-guest", detail: "WPA2", strength: 46, active: false, secured: true },
  { ssid: "Cafe open", detail: "open", strength: 28, active: false, secured: false },
];

const BT_DEVICES = [
  { id: "a0:1b:2c:3d:4e:5f", name: "WH-1000XM5", detail: "connected", connected: true, paired: true },
  { id: "b1:2c:3d:4e:5f:60", name: "MX Master 3S", detail: "not paired", connected: false, paired: false },
];

function renderWifi() {
  $("#wifiEmpty").hidden = state.wifiList.length !== 0;
  $("#wifiEmpty").textContent = state.wifiOn ? "No networks yet. Press Scan." : "Turn Wi-Fi on to scan.";
  $("#wifiList").innerHTML = state.wifiList.map((n) => `
    <div class="wifi-item ${state.ssid === n.ssid ? "active" : ""}" data-ssid="${esc(n.ssid)}">
      <span class="signal">${signalHTML(n.strength, true)}</span>
      <span class="wifi-name">${esc(n.ssid)}</span>
      ${n.active ? '<span class="wifi-on-dot"></span>' : ""}
      <span class="wifi-note">${esc(n.detail)}</span>
    </div>`).join("");
  $("#wifiPassword").placeholder = state.ssid === "" ? "Pick a network first" : `Password for ${state.ssid}`;
  setSignal($("#traySignal"), state.wifiStrength, state.wifiOn);
  setSignal($("#chipSignal"), state.wifiStrength, state.wifiOn);
}

function renderBluetooth() {
  $("#btEmpty").hidden = state.btList.length !== 0;
  $("#btEmpty").textContent = state.btOn ? "No devices. Press Scan." : "Turn Bluetooth on to scan.";
  $("#btList").innerHTML = state.btList.map((d) => `
    <div class="bt-item">
      <div class="bt-copy">
        <span class="bt-name">${esc(d.name)}</span>
        <span class="bt-detail">${esc(d.detail)}</span>
      </div>
      <div class="grow"></div>
      ${!d.paired
        ? `<button class="btn compact" data-bt-pair="${d.id}">Pair</button>`
        : `<button class="btn compact" data-bt-action="${d.id}">${d.connected ? "Disconnect" : "Connect"}</button>`}
    </div>`).join("");
  $("#btState").textContent = state.btOn ? "on" : "off";
  $("#btState").classList.toggle("on", state.btOn);
  $("#chipBt").classList.toggle("on", state.btOn);
}

function openTray(open) {
  state.trayOpen = open;
  $("#tray").hidden = !open;
  $("#scrim").hidden = !open;
  $("#chip").setAttribute("aria-expanded", String(open));
  if (open) {
    setPanelStatus("");
    renderWifi();
    renderBluetooth();
  }
}

/* ------------------------------------------------------------------ clock */

function tickClock() {
  const now = new Date();
  const hh = String(now.getHours()).padStart(2, "0");
  const mm = String(now.getMinutes()).padStart(2, "0");
  $("#chipClock").textContent = `${hh}:${mm}`;
  $("#trayClock").textContent = `${hh}:${mm}`;
  $("#trayDate").textContent = `${now.toLocaleDateString("en-GB", { weekday: "short", day: "2-digit", month: "short" })}  ·  UTC`;
}

/* ------------------------------------------------------------------- view */

function setView(view) {
  state.view = view;
  $$(".nav-btn").forEach((b) => b.classList.toggle("is-active", Number(b.dataset.view) === view));
  $$(".view").forEach((v, i) => { v.hidden = i !== view; });
  if (view === 1) renderLibrary();
  if (view === 2) renderShares();
  if (view === 3) renderExtensions();
}

/* ------------------------------------------------------------------- boot */

const BOOT_STEPS = [
  "Starting the player",
  "Reading the library",
  "Checking extensions",
  "Mounting media read-only",
  "Ready",
];

function setBootStage(stage) {
  $("#boot").className = `boot stage-${stage}`;
}

function finishBoot() {
  $("#boot").hidden = true;
  document.body.classList.remove("booting");
}

function startBoot() {
  const boot = $("#boot");
  const bar = $("#bootBar");
  const pctText = $("#bootPct");
  const line = $("#bootLine");

  boot.hidden = false;
  document.body.classList.add("booting");
  setBootStage(0);

  bar.style.width = "0%";
  pctText.textContent = "0%";
  line.textContent = BOOT_STEPS[0];

  const total = 1700;
  const start = performance.now();
  let frame = 0;
  let done = false;

  const finish = () => {
    if (done) return;
    done = true;
    window.cancelAnimationFrame(frame);
    setBootStage(4);
    window.setTimeout(finishBoot, 500);
  };

  const step = (now) => {
    const p = Math.min(1, (now - start) / total);
    const pct = Math.round(p * 100);
    bar.style.width = `${pct}%`;
    pctText.textContent = `${pct}%`;
    line.textContent = BOOT_STEPS[Math.min(BOOT_STEPS.length - 1, Math.floor(p * BOOT_STEPS.length))];
    if (p < 1) frame = window.requestAnimationFrame(step);
    else window.setTimeout(finish, 280);
  };
  frame = window.requestAnimationFrame(step);

  boot.onclick = finish;
}

/* ----------------------------------------------------------------- events */

function bind() {
  $$(".nav-btn").forEach((b) => b.addEventListener("click", () => setView(Number(b.dataset.view))));

  document.addEventListener("click", (e) => {
    const nav = e.target.closest("[data-nav]");
    if (nav) {
      setView(Number(nav.dataset.nav));
      return;
    }
    const shareToggle = e.target.closest("[data-share-toggle]");
    if (shareToggle) {
      const share = state.shares.find((s) => s.id === shareToggle.dataset.shareToggle);
      if (!share) return;
      share.mounted = !share.mounted;
      renderShares();
      setStatus(share.mounted ? `Mounted at /reel/mnt/${share.id}` : `Unmounted ${share.name}.`);
      return;
    }
    const shareRemove = e.target.closest("[data-share-remove]");
    if (shareRemove) {
      state.shares = state.shares.filter((s) => s.id !== shareRemove.dataset.shareRemove);
      renderShares();
      return;
    }
    const flip = e.target.closest("[data-ext-flip]");
    if (flip) {
      const ext = state.extensions.find((x) => x.id === flip.dataset.extFlip);
      if (!ext) return;
      ext.enabled = !ext.enabled;
      renderExtensions();
      return;
    }
    const extSettings = e.target.closest("[data-ext-settings]");
    if (extSettings) {
      setView(4);
      return;
    }
    const btPair = e.target.closest("[data-bt-pair]");
    if (btPair) {
      const dev = state.btList.find((d) => d.id === btPair.dataset.btPair);
      if (!dev) return;
      setPanelStatus("Pairing...");
      window.setTimeout(() => {
        dev.paired = true;
        dev.connected = true;
        dev.detail = "connected";
        renderBluetooth();
        setPanelStatus("Paired and connected.");
      }, 700);
      return;
    }
    const btAction = e.target.closest("[data-bt-action]");
    if (btAction) {
      const dev = state.btList.find((d) => d.id === btAction.dataset.btAction);
      if (!dev) return;
      dev.connected = !dev.connected;
      dev.detail = dev.connected ? "connected" : "paired";
      renderBluetooth();
      return;
    }
    const wifi = e.target.closest("[data-ssid]");
    if (wifi) {
      state.ssid = wifi.dataset.ssid;
      renderWifi();
      return;
    }
    const playBtn = e.target.closest("[data-play]");
    if (playBtn) {
      play(playBtn.dataset.play);
      return;
    }
    const toggle = e.target.closest(".toggle");
    if (toggle && toggle.id !== "wifiToggle" && toggle.id !== "btToggle") {
      const on = !toggle.classList.contains("on");
      toggle.classList.toggle("on", on);
      toggle.setAttribute("aria-checked", String(on));
      if (toggle.id === "hwdecToggle" || toggle.id === "syncToggle") {
        if (toggle.id === "syncToggle") state.syncEnabled = on;
      }
      return;
    }
  });

  $("#refreshLibrary").addEventListener("click", () => {
    renderHome();
    renderLibrary();
    setStatus(`Found ${state.library.length} playable files.`);
  });

  $("#streamBtn").addEventListener("click", () => {
    const magnet = $("#magnet").value.trim();
    if (!magnet) {
      setStatus("Paste a magnet link or a .torrent URL first.");
      return;
    }
    setStatus("Adding the torrent. Metadata can take a few seconds.");
  });

  $("#addShare").addEventListener("click", () => {
    const location = $("#shareLocation").value.trim();
    if (!location) {
      setStatus("A share needs a server or URL.");
      return;
    }
    const name = $("#shareName").value.trim() || location;
    const protocol = $("#shareProtocol").value.trim().toLowerCase() || "smb";
    state.shares.push({ id: `share-${Date.now()}`, name, protocol, location, mounted: false });
    $("#shareName").value = "";
    $("#shareLocation").value = "";
    $("#shareUser").value = "";
    $("#sharePassword").value = "";
    renderShares();
    setStatus("Share saved. Press Mount.");
  });

  $("#refreshStore").addEventListener("click", () => {
    const index = $("#storeIndex").value.trim();
    setStatus("Reading the extension list...");
    window.setTimeout(() => {
      setStatus(index ? `${state.extensions.length} extensions in the store.` : "Store: no community index set.");
    }, 600);
  });

  const saveSettings = () => setStatus("Settings saved on the stick.");
  $("#saveTop").addEventListener("click", saveSettings);
  $("#saveSettings").addEventListener("click", saveSettings);

  $("#syncNow").addEventListener("click", () => {
    if (!state.syncEnabled) {
      setStatus("Turn on sync and fill in your own folder first.");
      return;
    }
    setStatus("Syncing watch state...");
    window.setTimeout(() => setStatus("Sync complete. Watch state updated."), 900);
  });

  const report = () => {
    const stamp = Math.floor(Date.now() / 1000);
    setStatus(`Bug report saved: /reel/reel-state/reports/reel-report-${stamp}.txt`);
  };
  $("#bugReport").addEventListener("click", report);
  $("#trayReport").addEventListener("click", report);

  const powerOff = () => {
    if (state.trayOpen) openTray(false);
    window.clearTimeout(play.timer);
    setStatus("Ready. Files stay read-only. Watch state lives on the stick.");
    setView(0);
    setPanelStatus("");
    renderHome();
    window.setTimeout(startBoot, 120);
  };
  $("#quitReel").addEventListener("click", powerOff);
  $("#trayPower").addEventListener("click", powerOff);

  $("#chip").addEventListener("click", () => openTray(!state.trayOpen));
  $("#trayDone").addEventListener("click", () => openTray(false));
  $("#scrim").addEventListener("click", () => openTray(false));

  $("#wifiToggle").addEventListener("click", () => {
    state.wifiOn = !state.wifiOn;
    $("#wifiToggle").classList.toggle("on", state.wifiOn);
    $("#wifiToggle").setAttribute("aria-checked", String(state.wifiOn));
    if (!state.wifiOn) state.wifiStrength = 0;
    else state.wifiStrength = state.wifiStrength || 68;
    renderWifi();
    setPanelStatus(state.wifiOn ? "Turning Wi-Fi on..." : "Turning Wi-Fi off...");
    window.setTimeout(() => setPanelStatus(state.wifiOn ? "Wi-Fi on." : "Wi-Fi off."), 500);
  });

  $("#btToggle").addEventListener("click", () => {
    state.btOn = !state.btOn;
    $("#btToggle").classList.toggle("on", state.btOn);
    $("#btToggle").setAttribute("aria-checked", String(state.btOn));
    if (!state.btOn) state.btList = [];
    renderBluetooth();
    setPanelStatus(state.btOn ? "Turning Bluetooth on..." : "Turning Bluetooth off...");
    window.setTimeout(() => setPanelStatus(state.btOn ? "Bluetooth on." : "Bluetooth off."), 500);
  });

  $("#wifiScan").addEventListener("click", () => {
    setPanelStatus("Scanning for Wi-Fi networks...");
    window.setTimeout(() => {
      if (!state.wifiOn) {
        setPanelStatus("Turn Wi-Fi on first.");
        return;
      }
      state.wifiList = WIFI_NETWORKS.slice();
      renderWifi();
      setPanelStatus(`${state.wifiList.length} networks found.`);
    }, 700);
  });

  $("#wifiConnect").addEventListener("click", () => {
    if (!state.ssid) {
      setPanelStatus("Pick a network in the list first.");
      return;
    }
    const ssid = state.ssid;
    $("#wifiPassword").value = "";
    setPanelStatus(`Connecting to ${ssid}...`);
    window.setTimeout(() => {
      state.wifiOn = true;
      state.wifiStrength = 82;
      state.netLabel = `${ssid} · up`;
      $("#netLabel").textContent = state.netLabel;
      $("#wifiToggle").classList.add("on");
      state.wifiList = state.wifiList.map((n) => ({ ...n, active: n.ssid === ssid }));
      renderWifi();
      setPanelStatus(`Connected to ${ssid}.`);
    }, 800);
  });

  $("#wifiDisconnect").addEventListener("click", () => {
    setPanelStatus("Disconnecting...");
    window.setTimeout(() => {
      state.wifiStrength = 0;
      state.netLabel = "wlan0 · down";
      $("#netLabel").textContent = state.netLabel;
      state.wifiList = state.wifiList.map((n) => ({ ...n, active: false }));
      renderWifi();
      setPanelStatus("Disconnected.");
    }, 600);
  });

  $("#wifiForget").addEventListener("click", () => {
    state.ssid = "";
    $("#wifiPassword").value = "";
    renderWifi();
    setPanelStatus("Saved network forgotten.");
  });

  $("#btScan").addEventListener("click", () => {
    if (!state.btOn) {
      setPanelStatus("Turn Bluetooth on first.");
      return;
    }
    setPanelStatus("Scanning for Bluetooth devices...");
    window.setTimeout(() => {
      state.btList = BT_DEVICES.map((d) => ({ ...d }));
      renderBluetooth();
      setPanelStatus(`${state.btList.length} Bluetooth devices found.`);
    }, 700);
  });

  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && state.trayOpen) openTray(false);
  });
}

/* ------------------------------------------------------------------- init */

function init() {
  $("#shelfVersion").textContent = `REEL ${VERSION}`;
  setSignal($("#chipSignal"), state.wifiStrength, state.wifiOn);
  renderHome();
  renderLibrary();
  renderShares();
  renderExtensions();
  renderWifi();
  renderBluetooth();
  tickClock();
  window.setInterval(tickClock, 1000);
  bind();
  startBoot();
}

init();
