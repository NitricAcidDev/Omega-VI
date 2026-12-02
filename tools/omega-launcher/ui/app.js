// The launcher's page. It keeps no settings of its own: it shows what the
// window (Web/Backend.cs) sends and sends changes back. Messages:
//   page -> window  {id, cmd, args}       window -> page  {id, ok, result|error}
//   window -> page  {event, data}         events: values, state, caps, toast, confirm
"use strict";

const $ = (s, root = document) => root.querySelector(s);
const $$ = (s, root = document) => [...root.querySelectorAll(s)];
const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };

// ---- Bridge ----
const host = window.chrome && window.chrome.webview;
const waiting = new Map();
let seq = 0;
function call(cmd, args = {}) {
  const id = ++seq;
  return new Promise((resolve, reject) => {
    waiting.set(id, { resolve, reject });
    if (host) host.postMessage({ id, cmd, args });
    else mock(id, cmd, args);
  });
}
function receive(m) {
  if (m.id != null && waiting.has(m.id)) {
    const w = waiting.get(m.id); waiting.delete(m.id);
    m.ok ? w.resolve(m.result) : w.reject(new Error(m.error));
  } else if (m.event && events[m.event]) events[m.event](m.data);
}
if (host) host.addEventListener("message", e => receive(e.data));
function run(cmd, args) { return call(cmd, args).then(handle, e => toast(e.message)); }
function handle(r) {
  if (!r) return r;
  if (r.toast) toast(r.toast);
  if (r.message) toast(r.message);
  if (r.confirm) confirmBox(r.confirm);
  if (r.show) show(r.show);
  if (r.then) run(r.then);
  return r;
}

// ---- State ----
let info = {}, values = {}, state = { enabled: {}, checks: { list: [] }, shaders: {}, trainer: {}, update: {} };
const rows = new Map();          // key -> [refresh functions]
const recent = new Map();        // keys this page set in the last second (no flash for those)
const allItems = SECTIONS.flatMap(s => s.items);
const byKey = Object.fromEntries(allItems.map(i => [i.key, i]));

function raw(key) { return values[key]; }
function current(item) {
  const v = raw(item.key);
  if (item.key.startsWith("VICTORY_")) return v == null ? item.def ?? "" : String(v);
  return v ?? LAUNCHER_DEFAULTS[item.key] ?? "";
}
function isDefault(item) {
  if (item.key.startsWith("VICTORY_")) return raw(item.key) == null || String(raw(item.key)) === String(item.def ?? "");
  return (raw(item.key) ?? LAUNCHER_DEFAULTS[item.key]) === LAUNCHER_DEFAULTS[item.key] || (item.type === "folder" && !raw(item.key));
}
function enabled(item) {
  if (item.key.startsWith("VICTORY_") && !BOTH_RUNNERS.has(item.key) && !state.enabled.usingNvidia) return false;
  return !item.needs || !!state.enabled[item.needs];
}
function set(key, value) {
  recent.set(key, Date.now());
  values[key] = value;
  refreshAll();
  return run("set", { key, value });
}

// ---- Controls ----
const ICON = {
  chevron: '<svg viewBox="0 0 24 24"><path d="m6 9 6 6 6-6"/></svg>',
  reset: '<svg viewBox="0 0 24 24"><path d="M4 12a8 8 0 1 0 2.4-5.7M4 4v4h4"/></svg>',
  display: '<svg viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="12" rx="2"/><path d="M8 20h8M12 16v4"/></svg>',
  keyboard: '<svg viewBox="0 0 24 24"><rect x="2" y="6" width="20" height="12" rx="2"/><path d="M6 10h0M10 10h0M14 10h0M18 10h0M7 14h10"/></svg>',
  sun: '<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/></svg>',
  gauge: '<svg viewBox="0 0 24 24"><path d="M4 18a9 9 0 1 1 16 0"/><path d="m12 13 4-5"/></svg>',
  rocket: '<svg viewBox="0 0 24 24"><path d="M5 15c-1.5 1.5-2 5-2 5s3.5-.5 5-2M9 15l-3-3c1-4 5-9 13-9 0 8-5 12-9 13z"/><circle cx="15" cy="9" r="1.5"/></svg>',
  folder: '<svg viewBox="0 0 24 24"><path d="M3 6a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>',
};

function toggle(item, onChange) {
  const b = el("button", "switch control");
  b.setAttribute("role", "switch");
  b.setAttribute("aria-label", item.label);
  const launcher = !item.key.startsWith("VICTORY_");
  const [off, on] = item.choices || ON;
  b.onclick = () => {
    const checked = b.getAttribute("aria-checked") === "true";
    onChange(launcher ? !checked : (checked ? off : on));
  };
  b.refresh = () => {
    const v = current(item);
    b.setAttribute("aria-checked", String(launcher ? !!v : v !== off));
  };
  return b;
}

let openMenu = null;
function closeMenu() { if (openMenu) { openMenu.menu.remove(); openMenu.wrap.classList.remove("open"); openMenu = null; } }
document.addEventListener("pointerdown", e => { if (openMenu && !openMenu.menu.contains(e.target) && !openMenu.wrap.contains(e.target)) closeMenu(); });
window.addEventListener("resize", closeMenu);
document.addEventListener("scroll", e => { if (openMenu && !openMenu.menu.contains(e.target)) closeMenu(); }, true);

function select(item, onChange) {
  const wrap = el("div", "select control");
  const b = el("button");
  b.innerHTML = "<span></span>" + ICON.chevron;
  b.setAttribute("aria-haspopup", "listbox");
  b.setAttribute("aria-label", item.label);
  wrap.append(b);
  const label = v => (item.choices.find(c => c[0] === v) || [v, v === "" ? "Default" : `Custom (${v})`])[1];
  b.onclick = () => {
    if (openMenu && openMenu.wrap === wrap) return closeMenu();
    closeMenu();
    const menu = el("div", "menu");
    menu.setAttribute("role", "listbox");
    const v = current(item);
    let hot = Math.max(0, item.choices.findIndex(c => c[0] === v));
    item.choices.forEach(([value, text], i) => {
      const o = el("button", value === v ? "on" : "", text);
      o.setAttribute("role", "option");
      o.onclick = () => { closeMenu(); if (value !== current(item)) onChange(value); b.focus(); };
      o.onpointerenter = () => mark(i);
      menu.append(o);
    });
    function mark(i) { hot = i; [...menu.children].forEach((c, j) => c.classList.toggle("hot", j === i)); }
    document.body.append(menu);
    const r = b.getBoundingClientRect();
    menu.style.minWidth = r.width + "px";
    const h = menu.offsetHeight;
    const up = r.bottom + h + 12 > innerHeight && r.top - h - 12 > 0;
    menu.classList.toggle("up", up);
    menu.style.left = Math.min(r.left, innerWidth - menu.offsetWidth - 10) + "px";
    menu.style.top = (up ? r.top - h - 6 : r.bottom + 6) + "px";
    wrap.classList.add("open");
    mark(hot);
    menu.children[hot]?.scrollIntoView({ block: "nearest" });
    openMenu = { wrap, menu, key(e) {
      if (e.key === "ArrowDown") mark(Math.min(item.choices.length - 1, hot + 1));
      else if (e.key === "ArrowUp") mark(Math.max(0, hot - 1));
      else if (e.key === "Enter" || e.key === " ") menu.children[hot].click();
      else if (e.key === "Home") mark(0);
      else if (e.key === "End") mark(item.choices.length - 1);
      else if (e.key === "Escape") { closeMenu(); b.focus(); }
      else if (e.key === "Tab") { closeMenu(); return; }
      else return;
      e.preventDefault();
      menu.children[hot]?.scrollIntoView({ block: "nearest" });
    } };
  };
  // On the closed control: Alt+Down or F4 opens it, Up/Down/Home/End step through the choices.
  b.onkeydown = e => {
    if (openMenu && openMenu.wrap === wrap) return;
    const at = item.choices.findIndex(c => c[0] === current(item));
    let to = null;
    if ((e.altKey && e.key === "ArrowDown") || e.key === "F4") { e.preventDefault(); b.click(); return; }
    if (e.key === "ArrowDown") to = Math.min(item.choices.length - 1, at + 1);
    else if (e.key === "ArrowUp") to = Math.max(0, at < 0 ? 0 : at - 1);
    else if (e.key === "Home") to = 0;
    else if (e.key === "End") to = item.choices.length - 1;
    else return;
    e.preventDefault();
    if (to !== at && item.choices[to]) onChange(item.choices[to][0]);
  };
  wrap.refresh = () => { b.firstChild.textContent = label(current(item)); };
  return wrap;
}
document.addEventListener("keydown", e => { if (openMenu) openMenu.key(e); });

function pathInput(label, placeholder, onChange) {
  const path = el("input", "path");
  path.type = "text";
  path.spellcheck = false;
  path.autocomplete = "off";
  path.placeholder = placeholder;
  path.setAttribute("aria-label", label);
  path.onchange = () => onChange(path.value.trim());
  path.onkeydown = e => {
    if (e.key === "Enter") path.blur();
    else if (e.key === "Escape") { path.value = path.dataset.value || ""; path.blur(); }
  };
  path.show = v => {
    path.dataset.value = v;
    if (document.activeElement !== path) path.value = v;
    path.title = v;
    path.classList.toggle("set", !!v);
  };
  return path;
}

function folder(item, onChange) {
  const wrap = el("div", "folder control");
  const path = pathInput(item.label, item.placeholder || "Default", v => { if (v !== current(item)) onChange(v); });
  const browse = el("button", "btn", "Browse…");
  const clear = el("button", "btn ghost x", "✕");
  clear.title = "Use the default";
  clear.setAttribute("aria-label", "Use the default " + item.label.toLowerCase());
  browse.onclick = () => run("browseFolder", { key: item.key, title: item.label });
  clear.onclick = () => onChange("");
  wrap.append(path, browse, clear);
  wrap.refresh = () => {
    const v = current(item);
    path.show(v);
    clear.hidden = !v;
  };
  return wrap;
}

function row(item, compact) {
  const r = el("div", "setting");
  r.dataset.key = item.key;
  const text = el("div", "text");
  const name = el("span", "name");
  name.append(el("span", "label", item.label));
  if (item.live) name.append(el("span", "chip live", "LIVE"));
  if (item.test) name.append(el("span", "chip test", "TEST"));
  text.append(name);
  if (item.help && !compact) text.append(el("small", "help", item.help));
  const change = v => set(item.key, v);
  const control = item.type === "toggle" ? toggle(item, change) : item.type === "folder" ? folder(item, change) : select(item, change);
  const reset = el("button", "reset");
  reset.innerHTML = ICON.reset;
  reset.title = "Back to the default";
  reset.onclick = () => change(item.key.startsWith("VICTORY_") ? item.def ?? "" : LAUNCHER_DEFAULTS[item.key]);
  r.append(text, reset, control);
  r.search = (item.label + " " + (item.help || "") + " " + item.key).toLowerCase();
  const refresh = () => {
    control.refresh();
    const off = !enabled(item);
    r.classList.toggle("off", off);
    $$("button, input", r).forEach(x => { x.disabled = off; });
    if (off && openMenu && r.contains(openMenu.wrap)) closeMenu();
    const changed = !isDefault(item);
    r.classList.toggle("changed", changed);
    reset.hidden = !changed;
    r.hidden = !!(item.when && !info[item.when]) || r.filtered;
  };
  if (!rows.has(item.key)) rows.set(item.key, []);
  rows.get(item.key).push({ refresh, row: r });
  refresh();
  return r;
}

function refreshAll() {
  rows.forEach(list => list.forEach(x => x.refresh()));
  refreshPresets();
}

// ---- Pages ----
let page = "home";
function show(name) {
  if (!$("#page-" + name)) return;
  closeMenu();
  page = name;
  $$(".page").forEach(p => p.classList.toggle("shown", p.id === "page-" + name));
  $$(".tab").forEach(t => t.classList.toggle("active", t.dataset.page === name));
  moveIndicator();
  if (name === "system" && !state.checks.list.length && !state.checks.checking) run("checks");
}
function moveIndicator() {
  const t = $(".tab.active"), i = $(".indicator");
  if (!t) return;
  i.style.height = t.offsetHeight + "px";
  i.style.transform = `translateY(${t.offsetTop}px)`;
}
window.omega = { show };
$$("[data-page]").forEach(b => b.onclick = () => show(b.dataset.page));
document.addEventListener("click", e => {
  const go = e.target.closest("[data-go]");
  if (go) show(go.dataset.go);
  const open = e.target.closest("[data-open]");
  if (open) run("open", { what: open.dataset.open });
});

// ---- Home ----
function buildHome() {
  const box = $("#presets");
  for (const p of PRESETS) {
    const b = el("button", "preset");
    b.dataset.key = p.key;
    b.append(el("b", null, p.label), el("small", null, p.note));
    if (p.tag) b.append(el("em", null, p.tag));
    b.onclick = () => {
      for (const [k, v] of [["VICTORY_MENU_CONSOLE", p.console], ["VICTORY_MENU_DLSS", p.dlss]]) values[k] = v;
      if (p.res) values.VICTORY_MENU_RES = p.res;
      ["VICTORY_MENU_CONSOLE", "VICTORY_MENU_DLSS", "VICTORY_MENU_RES"].forEach(k => recent.set(k, Date.now()));
      refreshAll();
      run("preset", { key: p.key });
    };
    box.append(b);
  }
  const quick = $("#quick");
  for (const key of ["Nvidia", "VICTORY_MENU_DLSS", "VICTORY_MENU_FRAMEGEN", "VICTORY_MENU_FPS", "VICTORY_BVH_BUILDER", "VICTORY_FULLSCREEN", "VICTORY_OMEGA_MOUSE_LOOK", "VICTORY_PANEL"])
    quick.append(row(byKey[key], true));
  const game = pathInput("Xbox game folder", "Choose your own Xbox game folder with game_scarlett_master.exe", v => { if (v !== (raw("Folder") || "")) set("Folder", v); });
  game.id = "gamePath";
  $("#gamePath").replaceWith(game);
  $("#browseGame").onclick = () => run("browseGame");
  $("#openLogs").onclick = () => run("open", { what: "logs" });
  $("#launch").onclick = () => run("launch");
  $("#updatePill").onclick = () => run("update");
}
function refreshPresets() {
  const c = current(byKey.VICTORY_MENU_CONSOLE), d = current(byKey.VICTORY_MENU_DLSS), r = current(byKey.VICTORY_MENU_RES);
  let any = false;
  $$(".preset").forEach(b => {
    const p = PRESETS.find(x => x.key === b.dataset.key);
    const usable = p.dlss === "off" || !!state.enabled.dlss;
    const sized = !info.runnerOutput || (current(byKey.VICTORY_OUTPUT) === p.output && current(byKey.VICTORY_RENDER_SCALE) === p.scale);
    const on = usable && sized && p.console === c && p.dlss === d && (p.console === "series-s" || !p.res || p.res === r);
    any ||= on;
    b.classList.toggle("active", on);
    b.classList.toggle("dim", !usable);
  });
  $("#presetNote").textContent = !state.enabled.dlss
    ? (state.enabled.usingNvidia ? "Original graphics is on: DLSS presets apply once it is off" : "Presets use DLSS: turn on the NVIDIA runner for the full set")
    : any ? "Pick an output and how it is upscaled" : "Custom picture: your own mix of console, picture and DLSS";
}

// ---- Settings ----
function buildSettings() {
  const sections = $("#sections"), chips = $("#sectionChips");
  for (const s of SECTIONS) {
    const card = el("div", "card section");
    card.id = "section-" + s.id;
    const head = el("div", "card-head");
    const h = el("h3");
    h.innerHTML = ICON[s.icon] || "";
    h.append(s.title);
    head.append(h);
    const body = el("div", "section-body");
    s.items.forEach(item => body.append(row(item, false)));
    card.append(head, body);
    sections.append(card);
    const chip = el("button", null, s.title);
    chip.onclick = () => card.scrollIntoView({ behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth", block: "start" });
    chips.append(chip);
  }
  $("#search").oninput = filter;
  const tools = $(".settings-tools"), scroller = $("#page-settings");
  scroller.addEventListener("scroll", () => tools.classList.toggle("stuck", scroller.scrollTop > 70), { passive: true });
  $("#recommend").onclick = () => run("recommend");
  $("#shaders").onclick = () => run("shaders");
  document.addEventListener("keydown", e => {
    if (e.ctrlKey && e.key.toLowerCase() === "f" && page === "settings") { e.preventDefault(); $("#search").focus(); }
  });
}
function filter() {
  const q = $("#search").value.trim().toLowerCase();
  let shown = 0;
  $$(".section").forEach(card => {
    let n = 0;
    $$(".setting", card).forEach(r => {
      r.filtered = q && !r.search.includes(q);
      const item = byKey[r.dataset.key];
      r.hidden = r.filtered || !!(item.when && !info[item.when]);
      const label = $(".label", r);
      label.textContent = item.label;
      if (q && !r.filtered) {
        const i = item.label.toLowerCase().indexOf(q);
        if (i >= 0) {
          const m = el("mark", null, item.label.substr(i, q.length));
          label.textContent = item.label.slice(0, i);
          label.append(m, item.label.slice(i + q.length));
        }
      }
      if (!r.hidden) n++;
    });
    card.hidden = n === 0;
    shown += n;
  });
  $("#noResults").hidden = shown > 0;
  $(".shader-card").hidden = !!q && !state.shaders.running;
}

// ---- Mods ----
function buildMods() {
  const trainer = { key: "Trainer", label: "Enable the trainer", type: "toggle", needs: "trainer", help: "F4 in offline story mode." };
  byKey.Trainer = trainer;
  LAUNCHER_DEFAULTS.Trainer = false;
  const r = row(trainer, true);
  r.classList.add("inline");
  $("#trainerToggle").replaceWith(r);
  $("#trainerInstall").onclick = () => run("trainer");
}

// ---- System ----
let lastChecks = "";
function buildSystem() {
  $("#checkAgain").onclick = () => run("checks");
  $("#copyReport").onclick = () => run("report");
  $("#checkUpdates").onclick = () => run("checkUpdates");
  $("#verify").onclick = () => run("verify");
  $("#updateNow").onclick = () => run("update");
  $("#classic").onclick = () => run("classic");
}
function renderChecks() {
  const c = state.checks;
  const key = JSON.stringify([c.list, c.fixing]);
  if (key === lastChecks) return;
  lastChecks = key;
  const list = $("#checkList");
  list.replaceChildren();
  c.list.forEach((check, i) => {
    const r = el("div", "check " + check.level);
    r.style.animationDelay = Math.min(i * 28, 400) + "ms";
    const dot = el("span", "dot " + check.level);
    const text = el("div", "text");
    text.append(el("strong", null, check.name), el("span", null, check.detail));
    r.append(dot, text);
    if (check.fix) {
      const b = el("button", "btn" + (c.fixing === check.fix ? " busy" : ""), c.fixing === check.fix ? "Working" : check.fixLabel || "Fix");
      b.disabled = !!c.fixing;
      b.onclick = () => run("fix", { fix: check.fix });
      r.append(b);
    }
    list.append(r);
  });
  list.hidden = !c.list.length;
}

// ---- State from the window ----
function worst(c) { return !c.list.length ? "pending" : c.required ? "required" : c.warnings ? "warning" : "ok"; }
function renderState() {
  const s = state;
  $("#status").textContent = s.status || "";
  const launch = $("#launch");
  launch.disabled = !s.canLaunch;
  launch.classList.toggle("ready", !!s.canLaunch);
  launch.classList.toggle("running", !!s.launching);
  $(".label", launch).textContent = s.launching ? "Running" : "Launch";
  if (s.launching) launch.disabled = true;
  const pulse = $("#launchPulse");
  pulse.className = "pulse" + (s.running ? " busy" : s.canLaunch ? " ready" : "");

  const folderValue = raw("Folder") || "";
  $("#gamePath").show(folderValue);
  const chip = $("#gameChip");
  chip.textContent = s.gameValid ? "Found" : folderValue ? "Game not found" : "Not set";
  chip.className = "chip " + (s.gameValid ? "good" : "bad");

  const c = s.checks, w = worst(c);
  for (const id of ["#homeDot", "#sysDot"]) $(id).className = "dot " + w;
  $("#homeSummary").textContent = c.summary;
  $("#homeDetail").textContent = c.detail;
  $("#checkSummary").textContent = c.checking ? "Checking this PC…" : c.summary;
  $("#checkAgain").disabled = c.checking || !!c.fixing;
  $("#checkAgain").classList.toggle("busy", !!c.checking);
  const prog = $("#checkProgress");
  prog.textContent = c.progress || "";
  prog.hidden = !c.progress;
  const badge = $(".badge");
  badge.hidden = !c.required;
  badge.textContent = c.required || "";
  renderChecks();

  const sh = s.shaders;
  const btn = $("#shaders");
  btn.textContent = sh.running ? "Cancel" : "Prepare shaders";
  btn.disabled = !sh.canStart;
  btn.classList.toggle("busy", !!sh.running);
  $("#shaderText").textContent = sh.text || "Translates and warms every shader for the current settings, so the first run does not stutter.";
  $("#shaderCounts").textContent = sh.counts || "";
  $("#shaderBar").hidden = !sh.bar;
  $("#shaderBar i").style.transform = `scaleX(${sh.fraction || 0})`;

  const t = s.trainer;
  $("#trainerText").textContent = t.text || "";
  $("#trainerChip").textContent = t.installed ? "Installed" : "Not installed";
  $("#trainerChip").className = "chip " + (t.installed ? "good" : "");
  const ti = $("#trainerInstall");
  ti.disabled = !t.canInstall;
  ti.classList.toggle("busy", !!t.pending);

  const u = s.update;
  $("#updateText").textContent = u.text || (u.hasRepo ? "" : "Not inside an Omega VI checkout: updates are off.");
  $("#checkUpdates").disabled = !u.hasRepo || u.busy;
  $("#checkUpdates").classList.toggle("busy", !!u.busy && !u.verifying);
  $("#verify").disabled = !u.hasRepo || u.busy;
  $("#verify").classList.toggle("busy", !!u.verifying);
  const now = $("#updateNow");
  now.hidden = !(u.waiting > 0 || u.upToDate);
  now.textContent = u.waiting > 0 ? "Update now" : "Rebuild";
  now.disabled = !u.hasRepo || u.busy;
  const pill = $("#updatePill");
  pill.hidden = !(u.waiting > 0);
  pill.textContent = `Update available · ${u.waiting} new commit${u.waiting === 1 ? "" : "s"}`;
  pill.disabled = u.busy;
  refreshAll();
}

const events = {
  values(v) {
    const before = values;
    values = v;
    refreshAll();
    const now = Date.now();
    for (const key of Object.keys(v)) {
      if (String(before[key]) === String(v[key]) || now - (recent.get(key) || 0) < 1500) continue;
      (rows.get(key) || []).forEach(x => { x.row.classList.remove("flash"); void x.row.offsetWidth; x.row.classList.add("flash"); });
    }
    renderState();
  },
  state(s) { state = s; renderState(); },
  caps(c) { Object.assign(info, c); refreshAll(); filter(); },
  toast(t) { toast(t); },
  confirm(c) { confirmBox(c); },
};

// ---- Toasts and the dialog ----
function toast(text) {
  const t = el("div", "toast", text);
  $("#toasts").append(t);
  setTimeout(() => { t.classList.add("out"); setTimeout(() => t.remove(), 300); }, 3800);
}
// One modal <dialog>: the page behind it takes no focus or keys while it is open.
let modalAction = null, modalReturn = null;
function confirmBox(c) {
  const m = $("#modal");
  $("#modalTitle").textContent = c.title || "";
  $("#modalText").textContent = c.text || "";
  const list = $("#modalList");
  list.replaceChildren(...(c.list || []).map(x => el("li", /^\s/.test(x) ? "sub" : null, x.trim())));
  const yes = $("#modalYes"), no = $("#modalNo");
  yes.textContent = c.yes || "OK";
  yes.className = "btn " + (c.danger ? "danger" : "primary");
  no.textContent = c.no || "Cancel";
  modalAction = c.cmd ? () => run(c.cmd, c.args || {}) : null;
  if (!m.open) { modalReturn = document.activeElement; m.showModal(); }
  no.focus();
}
function closeModal(confirmed) {
  const m = $("#modal"), action = modalAction;
  modalAction = null;
  if (m.open) m.close();
  if (modalReturn && document.contains(modalReturn)) modalReturn.focus();
  modalReturn = null;
  if (confirmed && action) action();
}
$("#modalYes").onclick = () => closeModal(true);
$("#modalNo").onclick = () => closeModal(false);
$("#modal").addEventListener("cancel", e => { e.preventDefault(); closeModal(false); });
$("#modal").addEventListener("click", e => { if (e.target === $("#modal")) closeModal(false); });

// ---- Start ----
buildHome();
buildSettings();
buildMods();
buildSystem();
show("home");
call("ready").then(r => {
  info = r;
  values = r.values;
  state = r.state;
  const version = r.version ? `Version ${r.version}` + (r.commit ? ` · ${r.commit}` : "") : "Version unknown";
  $("#heroVersion").textContent = version;
  $("#railVersion").textContent = r.version ? "v" + r.version : "";
  $("#aboutVersion").textContent = r.versionText;
  $("#versionText").textContent = r.versionText;
  refreshAll();
  filter();
  renderState();
  requestAnimationFrame(moveIndicator);
}, e => toast(e.message));
window.addEventListener("resize", moveIndicator);

// ---- Outside the launcher (a browser, for working on the look): sample data ----
function mock(id, cmd, args) {
  const reply = result => setTimeout(() => receive({ id, ok: true, result }), 30);
  if (cmd === "ready") return reply({ version: "173", commit: "abc1234", versionText: "v173 · abc1234 · 02 Dec 2026 22:10", runnerOutput: false,
    values: { Folder: "E:\\Games\\Dump", Nvidia: true, UnifiedTuning: true, WarmupRestart: true, VICTORY_MENU_CONSOLE: "series-x", VICTORY_MENU_DLSS: "quality", VICTORY_MENU_RES: "1440", VICTORY_MENU_FRAMEGEN: "2", VICTORY_MENU_FPS: "30", VICTORY_PANEL: "0" },
    state: { status: "NVIDIA runner ready. Press F1 in game.", canLaunch: true, gameValid: true, enabled: { usingNvidia: true, dlss: true, frameGeneration: true, unifiedTuning: true, nvidia: true, warmupRestart: true, trainer: true },
      checks: { list: [{ name: "Windows 10 2004 or newer, 64-bit", level: "ok", detail: "Windows 11 25H2 (build 26300)" }, { name: "Graphics driver", level: "warning", detail: "NVIDIA 560.94 · over eight months old", fix: "driver", fixLabel: "Get driver" }],
        required: 0, warnings: 1, summary: "Ready, with 1 thing worth a look", detail: "Graphics driver" },
      shaders: { canStart: true }, trainer: { installed: true, canInstall: true, text: "Press F4 in offline story mode." }, update: { text: "Up to date", hasRepo: true, waiting: 0 } } });
  if (cmd === "set") values[args.key] = args.value;
  reply(null);
}
