// The launcher's page. It keeps no settings of its own: it shows what the
// window (Web/Backend.cs) sends and sends changes back. Messages:
//   page -> window  {id, cmd, args}       window -> page  {id, ok, result|error}
//   window -> page  {event, data}         events: values, state, toast, confirm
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
  if (r.qualityPresetsChanged) refreshQualityPresets().catch(error => toast(error.message));
  if (r.spotsChanged) { refreshBenchSpots(); refreshBenchScenes(); }
  if (r.then) run(r.then);
  return r;
}

// ---- State ----
let info = { showSpecialEdition: true, showBonusPack: true }, values = {}, state = { enabled: {}, checks: { list: [] }, shaders: {}, trainer: {}, update: {} };
const rows = new Map();          // key -> [refresh functions]
const recent = new Map();        // keys this page set in the last second (no flash for those)
const allItems = SECTIONS.flatMap(s => s.items).filter(i => i.type !== "heading");
const byKey = Object.fromEntries(allItems.map(i => [i.key, i]));

function raw(key) { return values[key]; }
function runnerSetting(key) { return key.startsWith("OMEGA_") || key.startsWith("DARNER_"); }
function current(item) {
  if (item.get) return item.get();
  const v = raw(item.key);
  if (runnerSetting(item.key)) return v == null ? item.def ?? "" : v === "" && item.unsetAs ? item.unsetAs : String(v);
  return v ?? LAUNCHER_DEFAULTS[item.key] ?? "";
}
function isDefault(item) {
  if (item.local) return current(item) === item.def;
  if (item.virtual) return true;
  if (runnerSetting(item.key)) return raw(item.key) == null || current(item) === String(item.def ?? "");
  return (raw(item.key) ?? LAUNCHER_DEFAULTS[item.key]) === LAUNCHER_DEFAULTS[item.key] || ((item.type === "folder" || item.type === "storage") && !raw(item.key));
}
function enabled(item) {
  if (item.local) return !item.disabled && (!item.enabled || item.enabled());
  if (PREVIEW_RESTART_SETTINGS.has(item.key) && state.running) return false;
  return !item.needs || !!state.enabled[item.needs];
}
// Several runner settings in one write (Backend.SetMany).
function setMany(changes) {
  for (const [k, v] of Object.entries(changes)) { recent.set(k, Date.now()); values[k] = v; }
  refreshAll();
  return run("setMany", { values: changes });
}
function set(key, value) {
  recent.set(key, Date.now());
  values[key] = value;
  refreshAll();
  return run("set", { key, value }).then(result => {
    if (key.startsWith("OMEGA_ENV_")) updateQualityPickers();
    return result;
  });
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
  stats: '<svg viewBox="0 0 24 24"><path d="M4 20V10M10 20V4M16 20v-7M22 20H2"/></svg>',
  effects: '<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/><path d="M12 3v6M20 8l-5 3M19 17l-5-3M12 21v-6M4 16l5-3M5 7l5 3"/></svg>',
  folder: '<svg viewBox="0 0 24 24"><path d="M3 6a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>',
};

function toggle(item, onChange) {
  const b = el("button", "switch control");
  b.setAttribute("role", "switch");
  b.setAttribute("aria-label", item.label);
  const launcher = !item.local && !runnerSetting(item.key);
  const [off, on] = item.choices || ON;
  b.onclick = () => {
    const checked = b.getAttribute("aria-checked") === "true";
    onChange(launcher ? !checked : (checked ? off : on));
  };
  b.refresh = () => {
    const v = current(item) || (item.local ? item.defaultValue : "");
    b.setAttribute("aria-checked", String(launcher ? !!v : v !== off));
  };
  return b;
}

function rangeSetting(item, onChange) {
  const wrap = el("div", "range-setting control");
  const input = el("input");
  input.type = "range";
  input.min = "0";
  input.max = String(item.choices.length);
  input.step = "1";
  input.setAttribute("aria-label", item.label);
  const value = el("span", "range-value");
  const choices = [["", item.emptyLabel], ...item.choices];
  const show = () => {
    value.textContent = choices[Number(input.value)][1];
    input.setAttribute("aria-valuetext", value.textContent);
  };
  input.oninput = show;
  input.onchange = () => { if (enabled(item)) onChange(choices[Number(input.value)][0]); };
  wrap.refresh = () => {
    input.value = String(Math.max(0, choices.findIndex(([key]) => key === current(item))));
    show();
  };
  wrap.append(input, value);
  return wrap;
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
  // A runner row lists its unset value (with the label the closed box shows) and a value F1 or a
  // hand edit left that is not a choice, so either can be seen and picked back.
  const listed = () => {
    let list = item.choices;
    if (item.virtual) return list;
    if ((item.def ?? "") === "" && !list.some(c => c[0] === "")) list = [["", item.emptyLabel || "Not set"], ...list];
    const v = current(item);
    if (!list.some(c => c[0] === v)) list = [...list, [v, v === "" ? item.emptyLabel || "Not set" : `Custom (${v})`]];
    return list;
  };
  const label = v => (listed().find(c => c[0] === v) || [v, v === "" ? item.emptyLabel || "Default" : `Custom (${v})`])[1];
  b.onclick = () => {
    if (openMenu && openMenu.wrap === wrap) return closeMenu();
    closeMenu();
    const menu = el("div", "menu");
    menu.setAttribute("role", "listbox");
    const v = current(item);
    const choices = listed();
    let hot = Math.max(0, choices.findIndex(c => c[0] === v));
    choices.forEach(([value, text, tip], i) => {
      const o = el("button", value === v ? "on" : "", text);
      if (tip) o.dataset.tip = tip;
      o.setAttribute("role", "option");
      o.setAttribute("aria-selected", String(value === v));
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
      if (e.key === "ArrowDown") mark(Math.min(choices.length - 1, hot + 1));
      else if (e.key === "ArrowUp") mark(Math.max(0, hot - 1));
      else if (e.key === "Enter" || e.key === " ") menu.children[hot].click();
      else if (e.key === "Home") mark(0);
      else if (e.key === "End") mark(choices.length - 1);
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
    const choices = listed();
    const at = choices.findIndex(c => c[0] === current(item));
    let to = null;
    if ((e.altKey && e.key === "ArrowDown") || e.key === "F4") { e.preventDefault(); b.click(); return; }
    if (e.key === "ArrowDown") to = Math.min(choices.length - 1, at + 1);
    else if (e.key === "ArrowUp") to = Math.max(0, at < 0 ? 0 : at - 1);
    else if (e.key === "Home") to = 0;
    else if (e.key === "End") to = choices.length - 1;
    else return;
    e.preventDefault();
    if (to !== at && choices[to]) onChange(choices[to][0]);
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

// The game's launch arguments: one row each, added and removed one at a time.
function argumentList(item, onChange) {
  const wrap = el("div", "args control");
  const rows = el("div", "args");
  const form = el("div", "args-row");
  const input = el("input");
  input.type = "text";
  input.placeholder = "Type an argument, such as -example";
  input.maxLength = 500;
  input.spellcheck = false;
  input.setAttribute("aria-label", "New launch argument");
  const add = el("button", "btn", "Add");
  add.type = "button";
  form.append(input, add);
  wrap.append(rows, form);
  rows.style.display = "contents";
  const list = () => current(item) || [];
  const commit = () => {
    const value = input.value.trim();
    if (!value) return;
    input.value = "";
    onChange([...list(), value]);
  };
  add.onclick = commit;
  input.onkeydown = e => { if (e.key === "Enter") { e.preventDefault(); commit(); } };
  let shown = "";
  wrap.refresh = () => {
    const next = JSON.stringify(list());
    if (next === shown) return;
    shown = next;
    rows.replaceChildren(...list().map((value, at) => {
      const line = el("div", "args-row");
      const text = el("input");
      text.type = "text";
      text.readOnly = true;
      text.value = value;
      text.setAttribute("aria-label", "Launch argument " + (at + 1));
      const remove = el("button", "btn ghost", "Remove");
      remove.type = "button";
      remove.setAttribute("aria-label", "Remove " + value);
      remove.onclick = () => onChange(list().filter((_, i) => i !== at));
      line.append(text, remove);
      return line;
    }));
  };
  return wrap;
}

// Storage location: the folder control, but its buttons move all of Omega's files (Backend.AskStorage).
function storage(item, onChange) {
  const wrap = folder(item, onChange);
  const [path, browse] = wrap.children;
  path.readOnly = true;
  browse.textContent = "Move…";
  browse.onclick = () => run("storage", { pick: true });
  return wrap;
}

// Advanced page: where a switch stands. "proven" is only for a switch measured better than run noise.
const STATUS_TEXT = { "default-on": "ON BY DEFAULT", "default-off": "OFF BY DEFAULT", experimental: "EXPERIMENTAL", proven: "PROVEN" };

function row(item, compact) {
  const r = el("div", "setting");
  r.dataset.key = item.key;
  const text = el("div", "text");
  const name = el("span", "name");
  name.append(el("span", "label", item.label));
  const live = item.live ? el("span", "chip live", "LIVE") : null;
  if (live) name.append(live);
  if (item.test) name.append(el("span", "chip test", "TEST"));
  if (item.status) name.append(el("span", "chip status " + item.status, STATUS_TEXT[item.status] || item.status));
  text.append(name);
  const helpEl = item.help && !compact ? el("small", "help", item.help) : null;
  if (helpEl) text.append(helpEl);
  text.dataset.tip = "";
  text.tip = () => settingTip(item);
  const change = item.onChange || (v => set(item.key, v));
  const control = item.type === "toggle" ? toggle(item, change)
    : item.type === "range" ? rangeSetting(item, change)
    : item.type === "folder" ? folder(item, change)
    : item.type === "storage" ? storage(item, change)
    : item.type === "args" ? argumentList(item, change)
    : select(item, change);
  const reset = el("button", "reset");
  reset.innerHTML = ICON.reset;
  reset.title = "Back to the default";
  reset.onclick = () => change(item.local ? item.def : runnerSetting(item.key) ? item.def ?? "" : LAUNCHER_DEFAULTS[item.key]);
  r.append(text, reset, control);
  r.search = (item.label + " " + (item.help || "") + " " + item.key).toLowerCase();
  const refresh = () => {
    control.refresh();
    if (live) live.hidden = PREVIEW_RESTART_SETTINGS.has(item.key);
    if (helpEl && helpEl.textContent !== item.help) helpEl.textContent = item.help;
    const off = !enabled(item);
    r.classList.toggle("off", off);
    $$("button, input", r).forEach(x => { x.disabled = off; });
    if (off && openMenu && r.contains(openMenu.wrap)) closeMenu();
    // A mod's Load switch is the user's choice, not a setting with a default to go back to.
    const changed = !item.noDefault && !isDefault(item);
    r.classList.toggle("changed", changed);
    reset.hidden = !changed;
    r.hidden = hiddenItem(item) || r.filtered;
  };
  r.refresh = refresh;
  if (!item.local) {
    if (!rows.has(item.key)) rows.set(item.key, []);
    rows.get(item.key).push({ refresh, row: r });
  }
  refresh();
  return r;
}

// Shown only when `when` names a flag of info that is true.
function hiddenItem(item) {
  return !!(item.when && !info[item.when]);
}

function applyDlcLabels(s) {
  const labels = {
    OMEGA_OWN_ULTIMATE_EDITION: (s && s.specialEditionLabel) || "DLC 1",
    OMEGA_OWN_VICE_CITY_PACK: (s && s.bonusPackLabel) || "DLC 2",
  };
  for (const [key, label] of Object.entries(labels)) {
    const item = byKey[key];
    if (!item || !label) continue;
    item.label = label;
    (rows.get(key) || []).forEach(({ row }) => {
      const name = row.querySelector(".label");
      if (name) name.textContent = label;
      row.search = (label + " " + (item.help || "") + " " + item.key).toLowerCase();
      row.querySelectorAll("[aria-label]").forEach(node => node.setAttribute("aria-label", label));
    });
  }
}

function refreshAll() {
  rows.forEach(list => list.forEach(x => x.refresh()));
  refreshGame();
}

// ---- Theme: the launcher's own colours, remembered on this PC. ----
const THEMES = ["omega", "classic", "sunset", "ocean", "black"];
const THEME_PROPS = ["--bg", "--bg2", "--bar", "--panel", "--panel-solid", "--panel-hover", "--input",
  "--accent-rgb", "--violet-rgb", "--line-rgb", "--accent-soft", "--accent-ink", "--glow1", "--glow2", "--glow3"];
const HEX = /^#[0-9a-f]{6}$/i;
const channels = hex => [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16));
const mix = (a, b, t) => a.map((v, i) => Math.round(v + (b[i] - v) * t));
const rgb = (c, alpha) => `rgb(${c.join(" ")}${alpha == null ? "" : " / " + alpha})`;
const light = c => (c[0] * 299 + c[1] * 587 + c[2] * 114) / 255000;
function themeColours({ bg, accent, accent2 }) {
  let base = channels(bg);
  if (light(base) > .16) base = mix([0, 0, 0], base, .16 / light(base));
  const a = channels(accent), b = channels(accent2), white = [255, 255, 255];
  const panel = mix(base, white, .08);
  return {
    "--bg": rgb(base), "--bg2": rgb(mix(base, a, .08)), "--bar": rgb(mix(base, [0, 0, 0], .25)),
    "--panel": rgb(panel, .82), "--panel-solid": rgb(panel), "--panel-hover": rgb(mix(base, white, .14), .9),
    "--input": rgb(mix(base, white, .03)), "--accent-rgb": a.join(" "), "--violet-rgb": b.join(" "),
    "--line-rgb": mix(a, [150, 150, 150], .6).join(" "), "--accent-soft": rgb(mix(a, white, .45)),
    "--accent-ink": light(a) > .5 ? "#14101c" : "#ffffff",
    "--glow1": rgb(mix(base, a, .5)), "--glow2": rgb(mix(base, b, .4)), "--glow3": rgb(mix(base, a, .35)),
  };
}
function customThemes() {
  try {
    const list = JSON.parse(localStorage.getItem("customThemes") || "[]");
    return list.filter(t => t && typeof t.id === "string" && [t.bg, t.accent, t.accent2].every(c => HEX.test(c)));
  } catch { return []; }
}
function paintTheme(custom, name) {
  const root = document.documentElement;
  for (const prop of THEME_PROPS) root.style.removeProperty(prop);
  root.dataset.theme = custom ? "custom" : name;
  if (custom) for (const [prop, value] of Object.entries(themeColours(custom))) root.style.setProperty(prop, value);
}
let theme = THEMES[0];
let themePicks = 0;
function applyTheme(name, save = true) {
  const custom = customThemes().find(t => t.id === name);
  theme = custom || THEMES.includes(name) ? name : THEMES[0];
  paintTheme(custom, theme);
  localStorage.setItem("theme", theme);
  themePicks++;
  // theme.txt is shared with the game's F1 menu (see syncTheme).
  if (host && save) call("theme", { current: theme, custom: customThemes() }).catch(() => {});
  for (const b of $$("#themeSwatches button")) b.setAttribute("aria-checked", String(b.dataset.themeId === theme));
  $("#themeEdit").hidden = $("#themeRemove").hidden = !custom;
}
function buildThemes() {
  const swatches = $("#themeSwatches"), editor = $("#themeEditor");
  const fields = ["#themeBg", "#themeAccent", "#themeSecond"].map(id => $(id));
  let editing = null;
  const draft = () => ({ bg: fields[0].value, accent: fields[1].value, accent2: fields[2].value });
  function list() {
    $$("[data-custom]", swatches).forEach(b => b.remove());
    for (const t of customThemes()) {
      const b = el("button", "swatch");
      b.type = "button";
      b.dataset.themeId = t.id;
      b.dataset.custom = "";
      b.setAttribute("role", "radio");
      b.setAttribute("aria-label", t.name);
      b.title = t.name;
      b.style.backgroundImage = `linear-gradient(135deg, ${t.accent} 50%, ${t.bg} 50%)`;
      swatches.append(b);
    }
  }
  function close(apply) {
    editor.hidden = true;
    applyTheme(apply);
  }
  function open(t) {
    editing = t?.id || null;
    $("#themeName").value = t?.name || "My theme";
    [t?.bg || "#101018", t?.accent || "#4cc9f0", t?.accent2 || "#7b61ff"].forEach((v, i) => { fields[i].value = v; });
    editor.hidden = false;
    paintTheme(draft());
  }
  swatches.onclick = e => {
    const b = e.target.closest("button");
    if (b) close(b.dataset.themeId);
  };
  $("#themeNew").onclick = () => open();
  $("#themeEdit").onclick = () => open(customThemes().find(t => t.id === theme));
  $("#themeRemove").onclick = () => {
    localStorage.setItem("customThemes", JSON.stringify(customThemes().filter(t => t.id !== theme)));
    list();
    close(THEMES[0]);
  };
  $("#themeCancel").onclick = () => close(theme);
  fields.forEach(f => { f.oninput = () => paintTheme(draft()); });
  editor.onsubmit = e => {
    e.preventDefault();
    const all = customThemes();
    const saved = { id: editing || "custom-" + Date.now(), name: $("#themeName").value.trim() || "My theme", ...draft() };
    const at = all.findIndex(t => t.id === saved.id);
    if (at < 0) all.push(saved); else all[at] = saved;
    localStorage.setItem("customThemes", JSON.stringify(all));
    list();
    close(saved.id);
  };
  list();
  applyTheme(localStorage.getItem("theme"), false);
  if (!host) return;
  // A theme picked in the game's F1 menu shows here too: on start, on
  // coming back to the window, and while both are open.
  async function syncTheme(first) {
    if (!editor.hidden) return;
    const picks = themePicks;
    const shared = await call("themeCurrent").catch(() => "");
    // "" is a file that could not be read; a pick made here meanwhile wins.
    if (picks !== themePicks || shared === "") return;
    const known = shared != null && (THEMES.includes(shared) || customThemes().some(t => t.id === shared));
    if (first) applyTheme(known ? shared : theme);
    else if (known && shared !== theme) applyTheme(shared);
  }
  syncTheme(true);
  addEventListener("focus", () => syncTheme());
  setInterval(syncTheme, 1500);
}
buildThemes();

// ---- Pages ----
let page = "home";
function show(name) {
  if (!$("#page-" + name)) return;
  closeMenu();
  page = name;
  if (name === "settings" || name === "home") {
    window.refreshPreviewGraphics?.();
    updateQualityPickers();
  }
  $$(".page").forEach(p => p.classList.toggle("shown", p.id === "page-" + name));
  $$(".tab").forEach(t => t.classList.toggle("active", t.dataset.page === name));
  moveIndicator();
  if (name === "photos") refreshPhotos();
  if (name === "benchmark") { refreshBenchSpots(); refreshBenchScenes(); }
  if (name === "mods") refreshModState();
  if (name === "system" && !state.checks.list.length && !state.checks.checking) run("checks");
}
function moveIndicator() {
  const t = $(".tab.active"), i = $(".indicator");
  if (!t) return;
  i.style.width = t.offsetWidth + "px";
  i.style.transform = `translate(${t.offsetLeft}px, ${t.offsetTop + t.offsetHeight - 3}px)`;
}
function refreshModState() {
  call("state").then(events.state, () => {});
}
function updateBackgroundMotion() {
  document.documentElement.classList.toggle("background-window", document.hidden || !document.hasFocus());
}
window.addEventListener("focus", () => {
  updateBackgroundMotion();
  if (page === "mods") refreshModState();
  if (page === "benchmark") refreshBenchSpots();
});
window.addEventListener("blur", updateBackgroundMotion);
document.addEventListener("visibilitychange", updateBackgroundMotion);
updateBackgroundMotion();
window.omega = { show };
$$("[data-page]").forEach(b => b.onclick = () => show(b.dataset.page));
document.addEventListener("click", e => {
  const go = e.target.closest("[data-go]");
  if (go) show(go.dataset.go);
  const open = e.target.closest("[data-open]");
  if (open) run("open", { what: open.dataset.open });
});

// ---- Photos ----
let gallery = [];
let shownPhotos = 0;
let galleryRequest = 0;

const photoViewer = $("#photoViewer");
const photoViewport = $("#photoViewport");
const photoImage = $("#photoViewerImage");
let photoIndex = -1;
let photoScale = null; // null follows the viewport's fit scale
let photoDrag = null;
let photoMenu = null;

function closePhotoMenu(restoreFocus = false) {
  if (!photoMenu) return;
  const { button, trigger } = photoMenu;
  photoMenu = null;
  button.remove();
  if (restoreFocus && trigger.isConnected) trigger.focus({ preventScroll: true });
}

function showPhotoMenu(event, id) {
  event.preventDefault();
  closePhotoMenu();
  const trigger = photoViewer.open ? photoViewport : event.currentTarget;
  const button = el("button", "btn photo-context", "Open externally");
  button.type = "button";
  (photoViewer.open ? photoViewer : document.body).append(button);
  const anchor = trigger.getBoundingClientRect();
  const x = event.clientX || anchor.left;
  const y = event.clientY || anchor.bottom;
  button.style.left = Math.max(4, Math.min(x, window.innerWidth - button.offsetWidth - 4)) + "px";
  button.style.top = Math.max(4, Math.min(y, window.innerHeight - button.offsetHeight - 4)) + "px";
  button.onclick = () => { closePhotoMenu(true); run("openPhoto", { id }); };
  photoMenu = { button, trigger };
  button.focus({ preventScroll: true });
}

document.addEventListener("pointerdown", event => {
  if (photoMenu && event.target !== photoMenu.button) closePhotoMenu();
});
document.addEventListener("keydown", event => {
  if (event.key === "Escape" && photoMenu) {
    event.preventDefault();
    event.stopPropagation();
    closePhotoMenu(true);
  }
}, true);

function currentPhotoScale() {
  return photoScale ?? Math.min(
    1, photoViewport.clientWidth / photoImage.naturalWidth, photoViewport.clientHeight / photoImage.naturalHeight
  );
}

function sizePhoto(anchor = null) {
  if (!photoViewer.open || !photoImage.naturalWidth) return;
  const scale = currentPhotoScale();
  photoImage.style.width = photoImage.naturalWidth * scale + "px";
  photoImage.style.height = photoImage.naturalHeight * scale + "px";
  $("#photoZoomLevel").textContent = Math.round(scale * 100) + "%";
  if (anchor) {
    const rect = photoImage.getBoundingClientRect();
    photoViewport.scrollLeft += rect.left + rect.width * anchor.u - anchor.x;
    photoViewport.scrollTop += rect.top + rect.height * anchor.v - anchor.y;
  }
}

function zoomPhoto(multiplier, event) {
  if (!photoImage.naturalWidth) return;
  const old = photoImage.getBoundingClientRect();
  const view = photoViewport.getBoundingClientRect();
  const x = event?.clientX ?? view.left + view.width / 2;
  const y = event?.clientY ?? view.top + view.height / 2;
  const u = Math.min(1, Math.max(0, (x - old.left) / old.width));
  const v = Math.min(1, Math.max(0, (y - old.top) / old.height));
  photoScale = Math.max(Math.min(currentPhotoScale(), 0.1), Math.min(8, currentPhotoScale() * multiplier));
  sizePhoto({ u, v, x, y });
}

function fitPhoto() {
  photoScale = null;
  sizePhoto();
  photoViewport.scrollTo(0, 0);
}

function viewPhoto(id) {
  const index = gallery.findIndex(photo => photo.id === id);
  if (index < 0) return;
  closePhotoMenu();
  photoIndex = index;
  const photo = gallery[index];
  $("#photoViewerTitle").textContent = photo.name;
  $("#photoViewerInfo").textContent = photo.album;
  $("#photoViewerError").hidden = true;
  $("#photoZoomLevel").textContent = "";
  $("#photoPrevious").disabled = index === 0;
  $("#photoNext").disabled = index === gallery.length - 1;
  photoScale = null;
  photoImage.hidden = true;
  photoImage.alt = photo.name;
  if (!photoViewer.open) photoViewer.showModal();
  photoImage.src = "photo-preview/" + encodeURIComponent(id);
}

function stepPhoto(offset) {
  const photo = gallery[photoIndex + offset];
  if (photo) viewPhoto(photo.id);
}

photoImage.onload = () => { photoImage.hidden = false; fitPhoto(); };
photoImage.onerror = () => { photoImage.hidden = true; $("#photoViewerError").hidden = false; };
photoViewer.onclose = () => {
  closePhotoMenu();
  photoIndex = -1;
  photoDrag = null;
  photoImage.hidden = true;
  photoImage.removeAttribute("src");
};
photoViewer.onkeydown = event => {
  if (photoMenu || event.altKey || event.ctrlKey || event.metaKey) return;
  const actions = {
    ArrowLeft: () => stepPhoto(-1), ArrowRight: () => stepPhoto(1),
    "+": () => zoomPhoto(1.25), "=": () => zoomPhoto(1.25),
    "-": () => zoomPhoto(0.8), "0": fitPhoto,
  };
  if (actions[event.key]) {
    event.preventDefault();
    actions[event.key]();
  }
};
photoViewport.oncontextmenu = event => {
  const photo = gallery[photoIndex];
  if (photo) showPhotoMenu(event, photo.id);
};
photoViewport.addEventListener("wheel", event => {
  if (event.deltaY === 0 || !photoImage.naturalWidth) return;
  event.preventDefault();
  zoomPhoto(event.deltaY < 0 ? 1.25 : 0.8, event);
}, { passive: false });
photoViewport.onpointerdown = event => {
  if (event.button !== 0 || (!photoViewport.scrollLeft && !photoViewport.scrollTop
    && photoViewport.scrollWidth <= photoViewport.clientWidth && photoViewport.scrollHeight <= photoViewport.clientHeight)) return;
  photoDrag = { id: event.pointerId, x: event.clientX, y: event.clientY, left: photoViewport.scrollLeft, top: photoViewport.scrollTop };
  photoViewport.setPointerCapture(event.pointerId);
  photoViewport.classList.add("dragging");
};
photoViewport.onpointermove = event => {
  if (event.pointerId !== photoDrag?.id) return;
  photoViewport.scrollTo(photoDrag.left + photoDrag.x - event.clientX, photoDrag.top + photoDrag.y - event.clientY);
};
photoViewport.onlostpointercapture = () => { photoDrag = null; photoViewport.classList.remove("dragging"); };
new ResizeObserver(() => { if (photoScale === null) sizePhoto(); }).observe(photoViewport);
$("#photoViewerClose").onclick = () => photoViewer.close();
$("#photoPrevious").onclick = () => stepPhoto(-1);
$("#photoNext").onclick = () => stepPhoto(1);
$("#photoZoomIn").onclick = () => zoomPhoto(1.25);
$("#photoZoomOut").onclick = () => zoomPhoto(0.8);
$("#photoFit").onclick = fitPhoto;
$("#photoExternal").onclick = () => {
  const photo = gallery[photoIndex];
  if (photo) run("openPhoto", { id: photo.id });
};

function appendPhotos() {
  const grid = $("#photosGrid");
  for (const photo of gallery.slice(shownPhotos, shownPhotos + 24)) {
    const tile = el("button", "photo-tile");
    tile.type = "button";
    tile.title = photo.name;
    tile.setAttribute("aria-label", "View " + photo.name);
    tile.onclick = () => viewPhoto(photo.id);
    tile.oncontextmenu = event => showPhotoMenu(event, photo.id);
    const img = el("img");
    img.loading = "lazy";
    img.decoding = "async";
    img.alt = "";
    img.src = "photo-preview/" + encodeURIComponent(photo.id);
    const caption = el("span", "photo-caption", photo.name);
    const date = new Date(photo.taken).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
    const detail = el("span", "photo-detail muted small", [photo.album, date].filter(Boolean).join(" · "));
    tile.append(img, caption, detail);
    grid.append(tile);
    shownPhotos++;
  }
  $("#photosMore").hidden = shownPhotos >= gallery.length;
}

async function refreshPhotos() {
  const request = ++galleryRequest;
  const status = $("#photosStatus");
  gallery = [];
  shownPhotos = 0;
  $("#photosMore").hidden = true;
  $("#photosGrid").replaceChildren();
  status.textContent = "Loading photos…";
  try {
    const result = await call("listPhotos");
    if (request !== galleryRequest || !result) return;
    gallery = result.photos;
    $("#photosPath").textContent = result.root;
    status.textContent = gallery.length ? `${gallery.length} ${gallery.length === 1 ? "photo" : "photos"}` : "No photos in this folder yet.";
    appendPhotos();
  } catch (error) {
    if (request === galleryRequest) status.textContent = "Could not load photos. " + error.message;
  }
}

$("#photosRefresh").onclick = refreshPhotos;
$("#photosFolder").onclick = () => run("openPhotosFolder");
$("#photosMore").onclick = appendPhotos;

// ---- Home ----
function buildHome() {
  buildGame();
  for (const key of ["OMEGA_FPS_LINE", "OMEGA_PANEL", "OMEGA_MOUSE_KEYBOARD", "OMEGA_DLSS_PRESET"])
    $("#previewQuickOmega").append(row(byKey[key], true));
  const game = pathInput("Xbox game folder", "Choose your own Xbox game folder with game_scarlett_master.exe", v => { if (v !== (raw("Folder") || "")) set("Folder", v); });
  game.id = "gamePath";
  $("#gamePath").replaceWith(game);
  $("#browseGame").onclick = () => run("browseGame");
  $("#saveBackupsOn").onchange = e => set("SaveBackupsOn", e.target.checked);
  $("#keepAutosavesOn").onchange = e => set("KeepAutosavesOn", e.target.checked);
  $("#saveBackupNow").onclick = () => run("saveBackupNow");
  $("#openLogs").onclick = () => run("open", { what: "logs" });
  $("#launch").onclick = () => run("launch");
  const renameProfile = () => run("renamePlayerProfile", { name: $("#playerProfileName").value });
  $("#renamePlayerProfile").onclick = renameProfile;
  $("#playerProfileName").onkeydown = event => { if (event.key === "Enter") renameProfile(); };
  $("#setupBrowseGame").onclick = () => run("browseGame");
  $("#installBundledRunner").onclick = () => run("setupRunner");
  $("#buildRunnerFromSource").onclick = () => run("setupRunner", { source: true });
  $("#chooseRunnerPackage").onclick = () => run("installRunnerPackage");
  $("#repairRunnerPackage").onclick = () => run("repairRunnerPackage");
  $("#openRunnerSetupLog").onclick = () => run("openRunnerSetupLog");
  $("#changeRunnerFolder").onclick = () => run("runnerFolder", { pick: true });
  $("#defaultRunnerFolder").onclick = () => run("runnerFolder");
  $("#openRunnerFolder").onclick = () => run("open", { what: "runner" });
}
// ---- Game settings card: console ----
const gameRefresh = [];
// F1's precompile workers: Auto, then 1 to the PC's thread count (menu.rs preload_workers).
Object.defineProperty(byKey.OMEGA_PRELOAD_JOBS, "choices", { get: () => [["0", "Auto"], ...Array.from({ length: navigator.hardwareConcurrency || 4 }, (_, i) => [String(i + 1), String(i + 1)])] });
function buildGame() {
  const seg = $("#consoleSeg");
  seg.querySelectorAll("button").forEach(b => b.onclick = () => chooseConsole(b.dataset.v));
  gameRefresh.push(() => {
    const pro = !!state.proMode;
    seg.querySelector('[data-v="ps5-pro"]').hidden = !state.previewAvailable;
    $("#proNote").hidden = !state.previewAvailable;
    const c = pro ? "ps5-pro" : current(byKey.OMEGA_MENU_CONSOLE);
    seg.querySelectorAll("button").forEach(b => { const on = b.dataset.v === c; b.classList.toggle("on", on); b.setAttribute("aria-checked", String(on)); });
  });

}
// PS5 Pro is Series X plus settings (Backend.ProMode.cs), so leaving it puts them back first.
function chooseConsole(choice) {
  if (choice === "ps5-pro") {
    if (state.proMode) return;
    const gb = state.videoMemoryGb;
    confirmBox({ title: "Use PS5 Pro settings?", yes: "Use PS5 Pro", cmd: "proMode", args: { on: true },
      text: "Series X with higher graphics settings. NVIDIA cards also get Ray Reconstruction and Reflex Boost, and RTX cards Raw reflections. They are Omega's choice, not values read from a PS5 Pro. Expect lower FPS. It uses about 1.1 GB more video memory and is not recommended below 12 GB."
        + (gb > 0 && gb < 11.5 ? `\n\nThis graphics card has ${gb} GB, so it may stutter or crash.` : "")
        + "\n\nYour current settings are kept and come back when you choose Series X or Series S." });
  } else if (state.proMode) {
    run("proMode", { on: false, console: choice });
  } else if (current(byKey.OMEGA_MENU_CONSOLE) !== choice) {
    set("OMEGA_MENU_CONSOLE", choice);
  }
}
function refreshGame() {
  gameRefresh.forEach(f => f());
}

// ---- Tooltips ----
function tipNodes(text, when, need, key) {
  const box = document.createDocumentFragment();
  box.append(el("span", null, text));
  if (need) box.append(el("span", "need", need));
  if (when) box.append(el("span", "when", when));
  if (key) box.append(el("span", "k", key));
  return box;
}
function settingTip(item) {
  const runnerRow = runnerSetting(item.key) || !!item.virtual;
  const text = item.key === "OMEGA_DLSS_PRESET"
    ? "Default uses Omega’s K model. Auto chooses the model from the upscaler mode at launch."
    : TIPS[item.key] || item.detail || item.help || `${item.label}.`;
  const when = !runnerRow ? "Used when you press Launch."
    : PREVIEW_RESTART_SETTINGS.has(item.key) ? "Applies the next time the game starts."
    : item.live ? "Live: changes at once, also while the game runs."
    : "Applies the next time the game starts. F1 in game changes it too.";
  let need = null;
  if (!enabled(item)) need = NEEDS_TEXT[item.needs] || null;
  const def = runnerRow && !item.virtual ? (item.choices && item.type !== "toggle" ? (item.choices.find(c => c[0] === (item.def ?? "")) || [, item.def || "default"])[1] : (item.def ?? "") === (item.choices || ON)[0] ? "Off" : "On") : null;
  return tipNodes(text, when + (def ? ` Default: ${def}.` : ""), need, runnerSetting(item.key) ? item.key : null);
}
const tip = el("div", "tip");
tip.setAttribute("role", "tooltip");
document.body.append(tip);
let tipFor = null, tipTimer = 0;
function hideTip() { clearTimeout(tipTimer); tip.classList.remove("shown"); tipFor = null; }
document.addEventListener("pointerover", e => {
  const t = e.target.closest("[data-tip]");
  if (t === tipFor) return;
  hideTip();
  if (!t || (openMenu && !openMenu.menu.contains(t))) return;
  tipFor = t;
  tipTimer = setTimeout(() => {
    tip.replaceChildren(t.tip ? t.tip() : t.dataset.tip);
    const r = t.getBoundingClientRect();
    tip.style.left = "0px"; tip.style.top = "0px";
    tip.classList.add("measure");
    const w = tip.offsetWidth, h = tip.offsetHeight;
    tip.classList.remove("measure");
    const inMenu = openMenu && openMenu.menu.contains(t);
    let x = inMenu ? r.right + 10 : r.left, y = inMenu ? r.top : r.bottom + 8;
    if (inMenu && x + w > innerWidth - 8) x = r.left - w - 10;
    if (!inMenu && y + h > innerHeight - 8) y = r.top - h - 8;
    tip.style.left = Math.max(8, Math.min(x, innerWidth - w - 8)) + "px";
    tip.style.top = Math.max(8, Math.min(y, innerHeight - h - 8)) + "px";
    tip.classList.add("shown");
  }, 380);
});
document.addEventListener("pointerdown", hideTip);
document.addEventListener("scroll", hideTip, true);
document.addEventListener("keydown", hideTip);

// Frame rate to sharpness (Web/PicturePresets.cs).
const PICTURE_PRESETS = [
  ["max-fps", "Max FPS", "Highest FPS for 8 GB cards, softer picture. DLSS or FSR Performance, textures 1 level down, 50% draw distance, 40% crowds and traffic, 2x frame generation. On RTX cards it turns Raw reflections and Ray Reconstruction off."],
  ["performance", "Performance", "Smooth FPS with a clean picture. DLSS or FSR Balanced, 70% draw distance, 50% crowds and traffic, 2x frame generation. On RTX cards also Raw reflections, Ray Reconstruction and Omega's tuning."],
  ["balanced", "Balanced", "Sharpness and FPS. DLSS or FSR Quality, 80% draw distance, 75% crowds and traffic, 2x frame generation. On RTX cards also Raw reflections, Ray Reconstruction and Omega's tuning."],
  ["high-quality", "Quality", "Full draw distance, crowds and traffic with DLSS or FSR Quality, 2x frame generation and sharper moving reflections. On RTX cards also Ray Reconstruction, Raw reflections and Omega's tuning."],
];
let activeQualityPreset = "current";
let qualityPresetBusy = false;
let qualityPresetRequest = 0;
const qualityPresetItem = { label: "Quality preset", local: true, virtual: true,
  get: () => activeQualityPreset, choices: [["current", "Current settings"], ...PICTURE_PRESETS] };
// The last entry of the list: opens the form that saves the current settings as a preset.
const ADD_QUALITY_PRESET = ["add", "Add preset…", "Save the current graphics settings as your own preset."];
const qualityPresetPickers = [];

function buildQualityPresets() {
  const openPresets = field => {
    show("settings");
    window.selectSettingsPage("picture");
    $(field)?.focus();
  };
  for (const host of [$("#homeQualityPicker"), $("#settingsQualityPicker")]) {
    const picker = select(qualityPresetItem, id => {
      // Later than the menu, which hands the focus back to its button.
      if (id === "add") setTimeout(() => openPresets("#qualityPresetName"));
      else if (id !== "current") changeQualityPreset("qualityPresetApply", { id });
    });
    host.append(picker);
    qualityPresetPickers.push(picker);
  }
  $("#manageQualityPresets").onclick = () => openPresets("#settingsQualityPicker button");
  $("#saveQualityPreset").onsubmit = event => {
    event.preventDefault();
    const name = $("#qualityPresetName");
    changeQualityPreset("qualityPresetSave", { name: name.value }, () => { name.value = ""; });
  };
  $("#exportQualityPreset").onclick = () => changeQualityPreset("qualityPresetExport", { id: "", name: $("#qualityPresetName").value });
  $("#importQualityPreset").onclick = () => changeQualityPreset("qualityPresetImport", {});
}

function renderQualityPresets() {
  const enabled = !!state.previewAvailable;
  $("#homeQualityPresets").hidden = !enabled;
  const disabled = !enabled || state.running || qualityPresetBusy;
  for (const picker of qualityPresetPickers) {
    picker.refresh();
    picker.querySelector("button").disabled = disabled;
  }
  for (const button of $("#saveQualityPreset").elements) button.disabled = disabled;
  $("#exportQualityPreset").disabled = disabled;
  $("#importQualityPreset").disabled = disabled;
}

async function refreshQualityPresets() {
  const request = ++qualityPresetRequest;
  const { active, presets, canRestore } = await call("qualityPresets");
  if (request !== qualityPresetRequest) return;
  activeQualityPreset = active;
  qualityPresetItem.choices = [
    ...(active === "current" ? [["current", "Current settings"]] : []),
    ...PICTURE_PRESETS,
    ...(canRestore ? [["restore-custom", "Restore custom settings", "Restore the settings you had before choosing a built-in preset. Later manual edits are kept."]] : []),
    ...presets.map(({ id, name }) => [id, name]),
    ADD_QUALITY_PRESET,
  ];

  $("#savedQualityPresets").hidden = presets.length === 0;
  const rows = $("#savedQualityPresetRows");
  rows.replaceChildren(...presets.map(preset => {
    const entry = el("li");
    const share = el("button", "btn ghost", "Export…");
    share.setAttribute("aria-label", "Export " + preset.name);
    share.onclick = () => changeQualityPreset("qualityPresetExport", { id: preset.id });
    const remove = el("button", "btn ghost", "Remove");
    remove.setAttribute("aria-label", "Remove " + preset.name);
    remove.onclick = () => confirmBox({ title: "Remove quality preset?", text: preset.name,
      yes: "Remove", danger: true, cmd: "qualityPresetRemove", args: { id: preset.id } });
    entry.append(el("span", null, preset.name), share, remove);
    return entry;
  }));
  renderQualityPresets();
}

function updateQualityPickers() {
  if (!qualityPresetBusy) refreshQualityPresets().catch(error => toast(error.message));
}

async function changeQualityPreset(command, args, done) {
  if (qualityPresetBusy) return;
  qualityPresetBusy = true;
  renderQualityPresets();
  try {
    const result = handle(await call(command, args));
    done?.(result);
    await refreshQualityPresets();
    if (command === "qualityPresetApply") await window.refreshPreviewGraphics();
  } catch (error) {
    toast(error.message);
  } finally {
    qualityPresetBusy = false;
    renderQualityPresets();
  }
}

const QUALITY_PAGES = ["picture", "neural", "lighting", "reflections", "effects", "framegen", "game-quality"];
const SETTINGS_GROUPS = [
  ["Quality", QUALITY_PAGES],
  ["Game", ["game"]],
  ["Controls & HUD", ["controls", "display", "stats"]],
  ["System", ["memory", "runner", "folders"]],
  ["Advanced", ["advanced-ng", "advanced", "tools"]],
];

// ---- Preview graphics ----
function buildPreviewGraphics() {
  const panel = $("#previewGraphics");
  const quality = $("#previewQuality");
  const qualityLabels = { low: "Low", medium: "Medium", high: "High", ultra: "Ultra", max: "Max" };
  const choiceLabel = value => {
    const technical = { dlss: "DLSS", fsr: "FSR", xess: "XeSS", taa: "TAA", rcas: "RCAS", cas: "CAS" };
    return technical[value] || qualityLabels[value] ||
      value.replace(/^(\d+)x(\d+)$/, "$1 × $2").replace(/^\d+x$/, count => count.replace("x", "×"))
        .replace(/^[a-z]/, letter => letter.toUpperCase());
  };
  const list = $("#previewSettings");
  const search = $("#search");
  const tabs = $$("#settingsTabs button");
  const omega = $("#omegaSettings");
  const presets = $("#qualityPresets");
  const available = new Set();
  const groups = SETTINGS_GROUPS.map(([label, pages]) => {
    const button = el("button", null, label);
    $("#settingsGroups").append(button);
    button.onclick = () => selectPage(pages.find(page => available.has(page)), true);
    return { button, pages };
  });

  function updateNavigation() {
    available.clear();
    for (const tab of tabs) {
      const page = tab.dataset.settingsPane;
      const offered = page === "game-quality" ? !!state.previewAvailable : !!$("#section-" + page + " .setting");
      if (offered) available.add(page);
    }
    if (!available.has(settingsCategory) && available.size) {
      selectPage(available.has("picture") ? "picture" : [...available][0]);
      return;
    }
    const group = groups.find(group => group.pages.includes(settingsCategory));
    presets.hidden = !state.previewAvailable || !QUALITY_PAGES.includes(settingsCategory);
    for (const entry of groups) {
      entry.button.hidden = !entry.pages.some(page => available.has(page));
      entry.button.setAttribute("aria-pressed", String(entry === group));
      entry.button.classList.toggle("on", entry === group);
    }
    for (const tab of tabs) {
      const page = tab.dataset.settingsPane;
      const selected = page === settingsCategory;
      tab.hidden = !group?.pages.includes(page) || !available.has(page);
      tab.setAttribute("aria-selected", String(selected));
      tab.classList.toggle("on", selected);
      tab.tabIndex = selected ? 0 : -1;
    }
  }

  function selectPage(page, focus = false) {
    if (!available.has(page) && available.size) return;
    closeMenu();
    settingsCategory = page;
    const gameQuality = page === "game-quality";
    panel.hidden = !gameQuality;
    omega.hidden = gameQuality;
    updateNavigation();
    if (focus) tabs.find(tab => tab.dataset.settingsPane === settingsCategory)?.focus();
    $("#page-settings").scrollTop = 0;
    filter();
    if (gameQuality) {
      const heading = $("#previewHeading");
      heading.innerHTML = ICON.effects;
      heading.append("Game quality");
      quality.hidden = true;
      filterRows();
      loadPreviewGraphics();
    }
  }

  window.updateSettingsNavigation = updateNavigation;
  window.selectSettingsPage = selectPage;
  for (const tab of tabs) {
    tab.onclick = () => selectPage(tab.dataset.settingsPane);
    tab.onkeydown = event => {
      const available = tabs.filter(button => !button.hidden);
      const index = available.indexOf(tab);
      const next = { ArrowLeft: (index + available.length - 1) % available.length,
        ArrowRight: (index + 1) % available.length, Home: 0, End: available.length - 1 }[event.key];
      if (next === undefined) return;
      event.preventDefault();
      selectPage(available[next].dataset.settingsPane, true);
    };
  }
  const filterRows = () => {
    const query = search.value.trim().toLowerCase();
    for (const setting of list.querySelectorAll(".setting")) {
      setting.filtered = !setting.search.includes(query);
      setting.refresh();
    }
    tidyGroups();
    const shown = !!list.querySelector(".setting:not([hidden])");
    $("#previewNoResults").hidden = shown || !query;
  };
  search.addEventListener("input", filterRows);
  const homeKeys = { upscaler_mode: "#mainRenderBox", resolution: "#mainResBox" };
  const defaults = { display_mode: "Borderless", upscaler: "Auto", frame_generator: "Auto", reflex: "On",
    upscaler_sharpening: "0.2", upscaler_sharpener: "RCAS", frame_generation: "Off" };
  const quickKeys = ["upscaler_mode", "frame_generation", "frame_rate", "display_mode",
    "upscaler", "resolution"];
  const menuRows = new Map();
  // The runner rounds scaled targets to full 16-pixel tiles. Native DLAA keeps the output size.
  const modeScales = { native: 1, "ultra quality": 0.77, quality: 2 / 3,
    balanced: 0.58, performance: 0.5, "ultra performance": 1 / 3 };
  function modeLabel(mode, result) {
    const effective = key => {
      const row = result.rows.find(row => row.key === key);
      return row?.value || (key === "resolution" && result.autoOutput) || row?.defaultValue;
    };
    const size = /^(\d+)x(\d+)$/.exec(effective("resolution") || "");
    const backend = effective("upscaler");
    const dlss = backend === "dlss" || (backend?.startsWith("DLSS where") && state.enabled.dlss);
    const label = mode === "native" && dlss && state.nvidia ? "Native (DLAA)" : choiceLabel(mode);
    if (!size || backend === "off" || !backend || !Object.hasOwn(modeScales, mode)) return label;
    const unit = mode === "native" && dlss ? 1 : 16;
    const side = output => Math.min(Math.floor(output / unit), Math.round(output * Math.fround(modeScales[mode]) / unit)) * unit;
    if (mode === "native" && raw("OMEGA_MENU_CONSOLE") === "series-s" &&
        (!dlss || Number(size[1]) > 2560 || Number(size[2]) > 1440)) return label;
    return label + " · " + side(Number(size[1])) + " × " + side(Number(size[2]));
  }
  function graphicsRow(setting, result, compact) {
    const isRt = setting.key === "preview_rt";
    const labelText = PREVIEW_CONTROL_NAMES[setting.key] || setting.label;
    const timing = setting.when === "frame-reset" ? "Applies after a frame reset"
      : setting.when === "restart" ? "Applies at next launch" : "";
    const heavy = { "2x": "2× (heavy)", "3x": "3× (heaviest)" };
    const filtering = { none: "Off", game: "Game’s own" };
    const display = value => /_filtering$/.test(setting.key) && filtering[value] ? filtering[value]
      : setting.key === "upscaler_mode" ? modeLabel(value, result)
      : setting.key === "neural_rendering_passes" && heavy[value] ? heavy[value] : choiceLabel(value);
    const inherited = defaults[setting.key];
    const equivalentDefault = { display_mode: "borderless", reflex: "on", upscaler_sharpener: "rcas",
      frame_generation: "off", ray_reconstruction: "on" }[setting.key];
    const fixedDefault = equivalentDefault === setting.defaultValue && setting.choices.includes(equivalentDefault)
      ? equivalentDefault : "";
    const stockMode = setting.key === "upscaler_mode";
    const fov = setting.key === "first_person_fov";
    const rainOverride = setting.key === "rain_fix";
    const camera = fov ? result.rows.find(row => row.key === "first_person") : null;
    const wide = setting.key === "resolution" && result.wideAvailable;
    const label = wide && result.autoOutput ? "Auto (" + display(result.autoOutput) + ")" : inherited || (setting.defaultValue
      ? (stockMode || setting.page === "untested" ? "Title default" : "Default") + " (" + display(setting.defaultValue) + ")"
      : setting.page === "untested" || stockMode ? "Title default" : "Default");
    const detail = [setting.help, timing, setting.reason].filter(Boolean).join(" ");
    const help = SHORT_GRAPHICS_HELP[setting.key] ||
      (setting.help?.match(/^.{0,115}?(?:[.!?](?=\s|$)|$)/)?.[0] ?? "See details for how this setting applies.");
    const switchable = !rainOverride && setting.choices.length === 2 &&
      setting.choices.includes("off") && setting.choices.includes("on") &&
      ["off", "on"].includes(setting.defaultValue);
    // Keep all explicit sizes available, even the title's usual 16:9 default.
    const inheritedChoice = !wide && !isRt && !rainOverride && !fixedDefault && setting.choices.includes(setting.defaultValue)
      ? setting.defaultValue : null;
    const options = setting.choices.filter(value => value !== inheritedChoice);
    const item = {
      local: true, key: setting.key, label: labelText,
      get: () => isRt ? setting.value || "hardware" : setting.value === inheritedChoice ? "" : setting.value || fixedDefault,
      def: isRt ? "hardware" : fixedDefault, type: fov ? "range" : switchable ? "toggle" : "choice",
      disabled: result.playing && setting.key !== "discord_presence",
      enabled: camera ? () => (camera.value || camera.defaultValue) === "on" : null,
      defaultValue: setting.defaultValue,
      emptyLabel: fov ? "Default" : rainOverride ? "Follow launcher" : label,
      choices: switchable ? ["off", "on"] : options.map(value =>
        [value, fov ? (value === "default" || value === "game" ? "Default" : value + "°")
          : isRt ? (value === "hardware" ? "Hardware (RTX)" : "Off") : display(value)]),
      help, detail,
      test: setting.page === "untested",
      async onChange(value) {
        if (item.disabled) return;
        if (value === fixedDefault || value === inheritedChoice) value = "";
        const peers = menuRows.get(setting.key);
        for (const peer of peers) { peer.item.disabled = true; peer.control.refresh(); }
        try {
          await call("previewSet", { key: setting.key, value });
          setting.value = value;
          if (setting.key === "first_person")
            for (const peer of menuRows.get("first_person_fov") || []) peer.control.refresh();
          if (setting.key === "neural_rendering")
            for (const [key, others] of menuRows)
              if (key.startsWith("neural_rendering_")) for (const other of others) other.control.refresh();
          updateQualityPickers();
          if (setting.key.startsWith("neural_rendering_")) neuralReset(result);
          if (setting.key === "resolution" || setting.key === "upscaler" || rainOverride ||
              menuRows.get(setting.key) !== peers || (setting.page === "untested" && !quality.hidden))
            await loadPreviewGraphics();
        } catch (error) {
          toast(error.message);
        } finally {
          for (const peer of peers) { peer.item.disabled = !!state.running && setting.key !== "discord_presence"; peer.control.refresh(); }
        }
      },
    };
    if (setting.key.startsWith("neural_rendering_")) {
      // Greyed out while the switch above them is off.
      let busy = false;
      const model = result.rows.find(row => row.key === "neural_rendering");
      Object.defineProperty(item, "disabled", {
        get: () => busy || result.playing || (!!model && (model.value || model.defaultValue) !== "on"),
        set: value => { busy = value && !state.running; },
      });
    }
    const control = row(item, compact);
    control.previewGraphic = true;
    if (!menuRows.has(setting.key)) menuRows.set(setting.key, []);
    menuRows.get(setting.key).push({ item, control });
    return control;
  }
  // "Restore defaults" for the model's settings; the switch itself stays as it is.
  function neuralReset(result) {
    const head = $("#section-neural .card-head");
    head.querySelector(".neural-reset")?.remove();
    const changed = result.rows.filter(row => row.key.startsWith("neural_rendering_") && row.value);
    if (!result.rows.some(row => row.key === "neural_rendering_scale")) return;
    const button = el("button", "btn neural-reset", "Restore defaults");
    button.disabled = result.playing || !changed.length;
    button.onclick = async () => {
      button.disabled = true;
      try {
        for (const row of changed) await call("previewSet", { key: row.key, value: "" });
        updateQualityPickers();
      } catch (error) {
        toast(error.message);
      }
      await loadPreviewGraphics();
    };
    head.append(button);
  }
  let catalogRequest = 0;
  async function loadPreviewGraphics() {
    const request = ++catalogRequest;
    try {
      const result = await call("previewCatalog");
      if (request !== catalogRequest || !result) return;
      quality.hidden = settingsCategory !== "game-quality" || !result.qualityAvailable;
      if (!quality.hidden) {
        const item = {
          local: true, key: "preview_quality", label: "Advanced quality", type: "choice",
          def: "", emptyLabel: "Title default", get: () => result.quality ?? "mixed",
          disabled: result.playing,
          choices: Object.entries(qualityLabels),
          help: "Sets the graphics options that support all four quality levels.",
          async onChange(value) {
            if (item.disabled || value === "mixed") return;
            item.disabled = true;
            qualityRow.refresh();
            await run("previewQuality", { value });
            updateQualityPickers();
            await loadPreviewGraphics();
          },
        };
        if (result.quality == null) item.choices.unshift(["mixed", "Mixed"]);
        const qualityRow = row(item, false);
        quality.replaceChildren(qualityRow);
      }
      result.rows.unshift({ key: "preview_rt", page: "picture", label: "Ray tracing",
        help: "Hardware builds the scene for ray tracing. Off uses an empty scene for rays.",
        choices: ["hardware", "off"], value: result.rt, defaultValue: "hardware", when: "restart" });
      closeMenu();
      list.replaceChildren();
      menuRows.clear();
      for (const [key, host] of Object.entries(homeKeys)) {
        const setting = result.rows.find(row => row.key === key);
        $(host).replaceChildren();
        if (setting) {
          const control = graphicsRow(setting, result, true);
          control.classList.add("bare");
          $(host).append(control);
        }
      }
      const quickGraphics = $("#previewQuickGraphics");
      quickGraphics.replaceChildren();
      for (const key of quickKeys) {
        const setting = result.rows.find(setting => setting.key === key);
        if (setting) quickGraphics.append(graphicsRow(setting, result, true));
      }
      $$("#sections .setting").filter(row => row.previewGraphic).forEach(row => row.remove());
      info.gameRainFix = result.rows.some(setting => setting.key === "rain_fix");
      for (const setting of result.rows) {
        if (setting.key === "rain_fix" && (!setting.value || setting.value === "default")) continue;
        const category = PREVIEW_SECTIONS[setting.key] || (setting.page === "untested" ? "game-quality" : "picture");
        const host = category === "game-quality" ? list : $("#section-" + category + " .section-body");
        host.append(graphicsRow(setting, result, false));
      }
      for (const id of Object.keys(PREVIEW_GROUPS))
        groupPreviewRows(id, id === "game-quality" ? list : $("#section-" + id + " .section-body"));
      neuralReset(result);
      renderState();
      filter();
      filterRows();
    } catch (error) {
      toast(error.message);
    }
  }
  window.refreshPreviewGraphics = () => state.previewAvailable ? loadPreviewGraphics() : undefined;
  selectPage(SECTIONS[0].id);
}

// ---- Settings ----
const SHORT_GRAPHICS_HELP = {
  resolution: "Sets the output size. Applies on the next launch.",
  display_mode: "Switch between borderless and windowed. F11 also switches in game.",
  upscaler: "Choose DLSS, FSR, XeSS, or the game’s upscaler.",
  upscaler_mode: "Sets the internal render size.",
  auto_resolution: "Lowers the render size where the graphics card cannot hold the target, and raises it again where it can. Upscaler mode is the highest it uses. Changes only at camera cuts, maps, menus and loading screens. Off by default.",
  auto_resolution_target: "What Automatic resolution tries to hold. Raw FPS means rendered frames, without the ones frame generation adds.",
  auto_resolution_lowest: "The lowest upscaler mode it may go down to. Lower gives more FPS and a softer picture.",
  frame_generation: "Adds generated frames between rendered frames. With DLSS, more than 2x needs an RTX 50 series card, or an RTX 20, 30 or 40 with Multi frame generation switched on below. On AMD, FSR gives 2x; for more, the paid program Lossless Scaling can run over the game in borderless mode, with Omega's frame generation off.",
  frame_generator: "Chooses which technology generates frames. Auto picks a supported option.",
  frame_warp: "Uses Reflex 2 to reduce camera latency on supported hardware.",
  reflex: "Reduces input latency. Boost keeps the GPU clocks higher.",
  vsync: "Waits for the screen's refresh so the picture never tears. Can add lag. Off by default.",
  neural_rendering: "NVIDIA’s model on top of the upscaled picture. Costs FPS and video memory.",
  neural_rendering_scale: "The size the model works at. Lower is faster and loses fine detail.",
  neural_rendering_passes: "Each extra pass costs about one more model run and 0.4 GB of video memory at 1080p (0.9 GB at 4K). 8 GB cards stay at 1×.",
  neural_rendering_style: "Natural keeps the game’s exposure. The others add contrast and darker shadows. No FPS cost.",
  neural_rendering_strength: "Mixes the result with the game’s own picture. Does not save FPS.",
  neural_rendering_detail: "Fine surface detail the model adds. Short pause when changed.",
  neural_rendering_local_tone: "Local contrast the model applies.",
  neural_rendering_skin_detail: "Detail on skin only. Auto follows the model.",
  neural_rendering_auto_mask: "Lets the model pick out people and the foreground.",
  neural_rendering_preset: "A is the main model. B is lighter and faster.",
  anisotropic_filtering: "Keeps roads and walls sharp at a low angle. 16× is sharpest. Applies on the next launch, which prepares some shaders again.",
  texture_filtering: "High also sharpens surfaces the game filters more simply. New, may cost some FPS. Applies on the next launch.",
  full_reflections: "Traces reflections at full detail. Costs some FPS. Applies on the next launch.",
  raw_reflections: "Sharper, fuller reflections, mostly on water. Costs some FPS and video memory. Needs DLSS with Ray Reconstruction on, and keeps both on. Applies on the next launch.",
  ray_regeneration: "AMD FSR Ray Regeneration. Denoises ray-traced lighting on a Radeon RX 9000 card. Off leaves the game's own filter.",
  discord_presence: "Shows on Discord that you are playing with Omega VI: the mode (Story, Sandbox or the multiplayer mod) and, online, the server name and how many players are in. No names, addresses or paths. Works while playing.",
  preview_rt: "Enables hardware ray tracing. Applies on the next launch.",
  rain_fix: "An in-game override is active. Choose Follow launcher to use the switch above.",
};
const PREVIEW_SECTIONS = {
  draw_scale: "game-quality", crowd_density: "game-quality", traffic_density: "game-quality",
  taa: "game-quality", scaling_mode: "game-quality",
  resolution: "picture", frame_rate: "picture", display_mode: "display", hdr: "display", vsync: "display", discord_presence: "display", sync_interval: "display",
  stats_transparency: "stats", stats_in_bar: "stats",
  preview_rt: "lighting", gamma: "lighting",
  lighting_quality: "lighting", directional_shadow_quality: "lighting",
  local_shadow_quality: "lighting", volumetrics_quality: "lighting", volumetrics_lighting_quality: "lighting",
  water_lighting_quality: "lighting", bvh_quality: "lighting",
  ray_reconstruction: "picture", ray_regeneration: "picture", global_illumination_quality: "lighting",
  reflection_quality: "reflections", mirror_quality: "reflections", ssro_sample_count: "reflections",
  rt_directional_shadows: "lighting",
  water_reflection_res_x: "reflections", water_reflection_res_y: "reflections", water_reflection_ssr: "reflections",
  frame_generation: "framegen", frame_generator: "framegen", frame_warp: "framegen", reflex: "framegen",
  texture_detail: "picture", manual_mip_bias: "picture",
  texture_sharpness: "picture", anisotropic_filtering: "picture", texture_filtering: "picture", frame_pacing: "display",
  depth_of_field: "effects", vignette: "effects", aim_vignette: "effects", dark_edges: "effects",
  heat_haze: "effects", motion_blur: "effects", motion_blur_limit: "effects", motion_blur_scale: "effects",
  color_filter: "effects", full_reflections: "reflections", raw_reflections: "reflections", frame_warp_reach: "framegen",
  first_person: "game", first_person_fov: "game", rain_fix: "game",
  hdr_peak_brightness: "display", hdr_black_level: "display", hdr_brightness: "display", hdr_paper_white: "display",
  perf_alerts: "stats", panel_scale: "stats", left_stick_sensitivity: "controls", left_stick_curve: "controls",
  right_stick_sensitivity: "controls", right_stick_curve: "controls",
  controller_gyro_aiming: "controls", controller_gyro_sensitivity: "controls", controller_gyro_vertical: "controls",
  controller_gyro_axis: "controls", controller_gyro_invert: "controls", controller_gyro_pause: "controls",
  controller_gyro_steady: "controls",
  neural_rendering: "neural", neural_rendering_scale: "neural", neural_rendering_passes: "neural",
  neural_rendering_style: "neural", neural_rendering_strength: "neural", neural_rendering_detail: "neural",
  neural_rendering_local_tone: "neural", neural_rendering_skin_detail: "neural",
  neural_rendering_auto_mask: "neural", neural_rendering_preset: "neural",
};
// Headings inside a section, in the order shown. A row in no group stays above the first one.
const PREVIEW_GROUPS = {
  game: [
    ["General", ["OMEGA_ENV_LARP_GAME_LANGUAGE", "OMEGA_SKIP_BINK"]],
    ["Camera", ["first_person", "first_person_fov", "OMEGA_ENV_OMEGA_FIRST_PERSON_GAME_SWITCH"]],
    ["Fixes", ["OMEGA_STEADIER_SOUND", "OMEGA_ENV_LARP_WEATHER_FIX", "OMEGA_ENV_LARP_RAIN_FIX", "rain_fix"]],
    ["Owned content", ["OMEGA_OWN_ULTIMATE_EDITION", "OMEGA_OWN_VICE_CITY_PACK"]],
  ],
  picture: [["Output", ["resolution", "frame_rate", "frame_pacing"]],
    ["Upscaling", ["upscaler", "upscaler_mode", "auto_resolution", "auto_resolution_target", "auto_resolution_lowest",
      "upscaler_sharpening", "upscaler_sharpener", "ray_reconstruction", "ray_regeneration"]],
    ["Textures", ["texture_detail", "texture_sharpness", "anisotropic_filtering", "texture_filtering", "manual_mip_bias"]]],
  display: [["Window", ["display_mode", "vsync", "sync_interval", "discord_presence"]],
    ["HDR", ["hdr", "hdr_peak_brightness", "hdr_black_level", "hdr_brightness", "hdr_paper_white"]]],
  "game-quality": [["World and crowds", ["draw_scale", "crowd_density", "traffic_density", "damage_models_enabled"]],
    ["Picture", ["taa", "scaling_mode"]],
    ["Shadows", /shadow/], ["Water", /^water_/],
    ["Distance and detail", /lod|tex_|texture|grass|cull|decoration|imposter/],
    ["People and vehicles", /^(ped|vehicle|weapon|hair|fur)/]],
};
function groupPreviewRows(id, host) {
  for (const head of host.querySelectorAll(":scope > .preview-group")) head.remove();
  const placed = new Set();
  for (const [label, keys] of PREVIEW_GROUPS[id] || []) {
    const match = key => Array.isArray(keys) ? keys.includes(key) : keys.test(key);
    let members = [...host.querySelectorAll(":scope > .setting")].filter(r => !placed.has(r) && match(r.dataset.key));
    if (Array.isArray(keys)) members.sort((a, b) => keys.indexOf(a.dataset.key) - keys.indexOf(b.dataset.key));
    if (!members.length) continue;
    const head = el("div", "group-head preview-group");
    head.append(el("h4", null, label));
    host.append(head);
    for (const member of members) { host.append(member); placed.add(member); }
  }
}
// A heading with every row under it filtered out is hidden with them.
function tidyGroups() {
  for (const head of $$(".preview-group")) {
    let next = head.nextElementSibling, any = false;
    for (; next && !next.classList.contains("group-head"); next = next.nextElementSibling)
      if (!next.hidden) any = true;
    head.hidden = !any;
  }
}
const PREVIEW_CONTROL_NAMES = {
  first_person_fov: "First-person field of view", rain_fix: "Rain fix override",
  resolution: "Output resolution", upscaler_sharpening: "Sharpen amount",
  upscaler_sharpener: "Sharpener", frame_rate: "Frame rate cap", manual_mip_bias: "Texture LOD bias",
};
const PREVIEW_STATS_SETTINGS = [
  "OMEGA_HUD_SIDE", "OMEGA_PANEL_FPS", "OMEGA_PANEL_PICTURE", "OMEGA_PANEL_GPU",
  "OMEGA_PANEL_MEMORY", "OMEGA_PANEL_CPU",
];
const PREVIEW_RESTART_SETTINGS = new Set([...allItems.filter(i => i.env).map(i => i.key), ...PREVIEW_STATS_SETTINGS, "FillWideScreens", "OMEGA_SKIP_BINK", "OMEGA_MFG_UNLOCK", "OMEGA_STEADIER_SOUND", "OMEGA_GPU_CRASH_AUTO", "OMEGA_FG_FPS_CAP", "LaunchArgs", "OMEGA_PANEL", "OMEGA_FPS_LINE", "OMEGA_DLSS_PRESET", "OMEGA_MOUSE_KEYBOARD", "OMEGA_PHOTOS_DIR"]);
let settingsCategory = SECTIONS[0].id;
function buildSettings() {
  const sections = $("#sections"), tabs = $("#settingsTabs");
  for (const s of SECTIONS) {
    const card = el("div", "card section");
    card.id = "section-" + s.id;
    card.dataset.settingsCategory = s.id;
    card.setAttribute("role", "tabpanel");
    card.setAttribute("aria-labelledby", "settingsTab-" + s.id);
    const head = el("div", "card-head");
    const h = el("h3");
    h.innerHTML = ICON[s.icon] || "";
    h.append(s.title);
    head.append(h);
    const body = el("div", "section-body");
    s.items.forEach(item => {
      if (item.type !== "heading") return body.append(row(item, false));
      const group = el("div", "group-head");
      group.append(el("h4", null, item.label));
      if (item.help) group.append(el("small", "help", item.help));
      body.append(group);
    });
    if (s.id === "game") groupPreviewRows(s.id, body);
    card.append(head, body);
    sections.append(card);
    const tab = el("button", null, s.title);
    tab.id = "settingsTab-" + s.id;
    tab.dataset.settingsPane = s.id;
    tab.setAttribute("role", "tab");
    tab.setAttribute("aria-controls", card.id);
    tabs.insertBefore(tab, $("#settingsTabAdvanced"));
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
  $$("#sections .section").forEach(card => {
    let n = 0;
    $$(".setting", card).forEach(r => {
      if (r.previewGraphic) {
        r.filtered = q && !r.search.includes(q);
        r.refresh();
        if (!r.hidden) n++;
        return;
      }
      r.filtered = q && !r.search.includes(q);
      const item = byKey[r.dataset.key];
      r.hidden = r.filtered || hiddenItem(item);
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
    $$(".group-head", card).forEach(head => {
      let any = false;
      for (let n = head.nextElementSibling; n && !n.classList.contains("group-head"); n = n.nextElementSibling)
        if (n.classList.contains("setting") && !n.hidden) any = true;
      head.hidden = !any;
    });
    const active = card.dataset.settingsCategory === settingsCategory;
    card.hidden = !active || n === 0;
    if (active) shown += n;
  });
  tidyGroups();
  $("#noResults").hidden = shown > 0 || settingsCategory === "game-quality";
}

// ---- Warm-up ----
const gb = n => n >= 1073741824 ? (n / 1073741824).toFixed(1) + " GB" : Math.round(n / 1048576) + " MB";
const span = sec => sec == null ? "–" : sec < 60 ? Math.round(sec) + " s" : sec < 3600 ? `${Math.floor(sec / 60)} min ${Math.round(sec % 60)} s` : `${Math.floor(sec / 3600)} h ${Math.floor(sec / 60) % 60} min`;
function renderWarmup(w, sh) {
  const pct = w.total ? Math.floor(w.done * 100 / w.total) : (sh.fraction >= 1 ? 100 : 0);
  const scanning = w.running && sh.preview && !w.total;
  const latest = w.running ? null : w.runs?.[0];
  const complete = latest?.result === "Done";
  const skipped = complete && (latest.shadersFailed > 0 || (latest.preview && latest.total > latest.pipelines));
  $("#warmSpin").hidden = !w.running;
  $("#warmTitle").textContent = w.running ? `Pre-caching shaders with the ${w.runner.split(" · ")[0]}` : "Shader warm-up";
  const st = $("#warmState");
  st.textContent = w.running ? "Running" : complete ? (skipped ? "Complete with skips" : "Complete") : latest?.result || "Idle";
  st.classList.toggle("on", !!w.running);
  st.classList.toggle("good", complete && !skipped);
  $("#warmProgress").hidden = !w.running;
  $("#warmStats").hidden = !w.running;
  const result = $("#warmResult");
  result.hidden = !latest;
  const summary = [];
  if (latest) {
    if (latest.shadersCached != null) {
      const failed = latest.shadersFailed ?? 0;
      summary.push(`${latest.shadersCached.toLocaleString()} / ${(latest.preview ? latest.total : latest.shadersCached + failed).toLocaleString()} ${latest.preview ? "shaders prepared" : "shaders cached"}`);
      if (failed) summary.push(`${failed.toLocaleString()} ${latest.preview ? "skipped" : "could not translate"}`);
      const missing = latest.preview ? latest.total - latest.shadersCached - failed : 0;
      if (missing > 0) summary.push(`${missing.toLocaleString()} not processed`);
    }
    if (latest.total > 0 && latest.preview && latest.shadersCached != null) {
      summary.push(`${latest.pipelines.toLocaleString()} pipelines built`);
      const refused = latest.shadersCached - latest.pipelines;
      if (refused > 0) summary.push(`${refused.toLocaleString()} pipelines rejected`);
    }
    else if (latest.total > 0 && !latest.preview) summary.push(`${latest.pipelines.toLocaleString()} / ${latest.total.toLocaleString()} pipeline library entries ready`);
  }
  const resultText = latest ? [latest.runner, summary.join(" · ") || "See the warm-up log for details."].join(" · ") : "";
  if (result.textContent !== resultText) result.textContent = resultText;
  $("#warmGame").textContent = w.game || "Your game";
  $("#warmRunner").textContent = w.runner + (w.running ? " · " + ((sh.text || "").split(" · ")[0] || "Starting") : "");
  $("#warmPhase").textContent = scanning ? "Scanning files" : sh.preview ? "Preparing shaders" : (sh.text || "").includes("library") ? "Building pipeline library" : "Building pipelines";
  $("#warmCount").textContent = w.total ? `${w.done.toLocaleString()} / ${w.total.toLocaleString()}` : "";
  $("#warmPct").textContent = scanning ? "" : pct + "%";
  $("#warmBar").hidden = scanning;
  $("#warmBar i").style.width = pct + "%";
  $("#warmSpeed").textContent = w.running && w.speed ? `${w.speed}/s` : "–";
  $("#warmLeft").textContent = w.running ? span(w.left) : "–";
  $("#warmRam").textContent = w.freeRam ? gb(w.freeRam) : "–";
  const tabPct = $("#warmTabPct");
  const tabHeightChanged = !!tabPct.textContent !== !!w.running;
  tabPct.textContent = scanning ? "Scan" : w.running ? pct + "%" : "";
  $("#railWarm").hidden = !w.running;
  $("#railWarmPct").textContent = scanning ? "Scan" : pct + "%";
  $("#railWarm .seg-bar").hidden = scanning;
  $("#railWarm .seg-bar i").style.width = pct + "%";
  if (tabHeightChanged) moveIndicator();
  const rows = (w.runs || []).map(r => {
    const tr = el("tr");
    const res = el("td", "result " + (r.result === "Done" ? "good" : r.result === "Cancelled" ? "" : "bad"), r.result);
    tr.append(el("td", null, r.runner), el("td", "num", r.total ? `${r.pipelines.toLocaleString()} / ${r.total.toLocaleString()}` : "–"),
      el("td", "num", r.took), res, el("td", "num muted", r.when));
    return tr;
  });
  if (w.running) {
    const tr = el("tr", "live");
    tr.append(el("td", null, w.runner), el("td", "num", w.done.toLocaleString()), el("td", "num", span(w.elapsed)), el("td", "result run", "Running"), el("td", "num muted", "Now"));
    rows.unshift(tr);
  }
  $("#warmRuns").replaceChildren(...rows);
  $("#warmNoRuns").hidden = rows.length > 0;
  $("#warmRuns").closest("table").hidden = !rows.length;
}

// ---- Benchmark (Web/Backend.Benchmark.cs) ----
const BENCH_DEFAULTS = { preset: "current", length: "short", scene: "city", portScene: "portwatch", repeats: "3", warmUp: "1", uncapped: "1" };
const benchRows = [];
// "portwatch" was the Series X preset's name before there were two.
const benchValue = key => {
  const v = localStorage.getItem("bench." + key) || BENCH_DEFAULTS[key];
  return key === "preset" && v === "portwatch" ? "portwatch-x" : v;
};
// How long one run of a built-in route takes, without loading.
const BENCH_TIMES = { city: "1 minute", street: "1 minute", night: "1 minute", fast: "6 minutes", reference: "25 minutes" };
// The routes the backend lists: built in, the installed VIrage's others, then custom scenes.
let benchScenes = [["city", "City flight"]];
let benchScenesFor = null;
const onPortWatch = () => benchValue("preset") !== "current";
// Each kind of settings remembers its own scene, so choosing a preset still starts at PortWatch's run.
const sceneStore = () => onPortWatch() ? "portScene" : "scene";
const sceneChoices = () => benchScenes.filter(([id]) => onPortWatch() || id !== "portwatch");
const chosenScene = () => {
  const list = sceneChoices(), v = benchValue(sceneStore());
  return list.some(([id]) => id === v) ? v : BENCH_DEFAULTS[sceneStore()];
};
function showBenchRows() {
  const portWatchRun = onPortWatch() && chosenScene() === "portwatch";
  benchRows.forEach(r => {
    const key = r.dataset.key.slice("bench_".length);
    if (key === "length") r.hidden = !portWatchRun;
    if (key === "repeats" || key === "warmUp") r.hidden = portWatchRun;
    if (key === "uncapped") r.hidden = onPortWatch();
  });
}
const refreshBenchRows = () => { benchRows.forEach(r => r.refresh()); showBenchRows(); };
async function refreshBenchScenes() {
  try {
    const scenes = await call("benchmarkScenes");
    if (!scenes) return;
    benchScenes = scenes.map(({ id, name }) => [id, BENCH_TIMES[id] ? name + " (" + BENCH_TIMES[id] + ")" : name]);
    refreshBenchRows();
  } catch (error) { toast(error.message); }
}
function buildBenchmark() {
  const option = (key, label, type, choices, help) => {
    const item = { local: true, key: "bench_" + key, label, type, choices, help, def: BENCH_DEFAULTS[key], get: () => benchValue(key),
      onChange(v) { localStorage.setItem("bench." + key, v); refreshBenchRows(); } };
    const r = row(item, false);
    benchRows.push(r);
    return r;
  };
  const scene = { local: true, virtual: true, key: "bench_scene", label: "Scene", type: "choice", noDefault: true,
    get choices() { return sceneChoices(); },
    help: "Where the camera flies. With a PortWatch preset, only PortWatch run counts for PortWatch; other scenes use its graphics settings. (Custom) scenes are your saved spots and the ones shipped with Omega.",
    get: chosenScene,
    onChange(v) { localStorage.setItem("bench." + sceneStore(), v); refreshBenchRows(); } };
  const sceneRow = row(scene, false);
  benchRows.push(sceneRow);
  $("#benchOptions").replaceChildren(
    option("preset", "Settings", "choice", [["current", "Current settings"], ["portwatch-x", "PortWatch Series X (4K)"],
      ["portwatch-s", "PortWatch Series S (1080p)"]],
      "PortWatch: the console's own defaults, ray tracing on, upscaled on Quality (1440p to 4K, or 720p to 1080p), ray-traced shadows Low, and raw reflections on NVIDIA cards. Your own settings are not changed."),
    sceneRow,
    option("length", "Length", "choice", [["short", "Short (about 4 minutes)"], ["full", "Full (about 25 minutes)"]],
      "Short flies the downtown pass alone, which has its own boards on PortWatch. Full flies all seven passes."),
    option("repeats", "Measured runs", "choice", [["1", "1"], ["3", "3"], ["5", "5"]], "More runs give a steadier average."),
    option("warmUp", "Warm-up run first", "toggle", ["0", "1"], "Flies the route once without measuring, so shaders and the world are loaded. Adds one run."),
    option("uncapped", "Remove frame limits", "toggle", ["0", "1"], "Turns VSync, frame pacing and the frame-rate cap off for the benchmark only."));
  refreshBenchRows();
  $("#benchStart").onclick = () => run("benchmarkStart",
    { preset: benchValue("preset"), length: benchValue("length"), scene: chosenScene(), repeats: benchValue("repeats"), warmUp: benchValue("warmUp") === "1", uncapped: benchValue("uncapped") === "1" });
  $("#spotsRefresh").onclick = () => { refreshBenchSpots(); refreshBenchScenes(); };
  $("#benchSpotsOn").onchange = async e => {
    const control = e.target;
    control.disabled = true;
    await run("benchSpotsSet", { on: control.checked });
    renderSpotControls(state.benchmark || {});
  };
  $("#benchStop").onclick = () => run("benchmarkStop");
  $("#benchInstall").onclick = () => run("virageInstall");
  $("#sceneStart").onclick = () => run("testScene", { id: $("#sceneSelect").value });
  $("#sceneSelect").onchange = () => showSceneAbout();
  $("#benchRemove").onclick = () => run("virageRemove");
  $("#benchSource").onclick = () => run("url", { url: "https://github.com/VIrage-bench/VIrage" });
}
function renderSpotControls(b) {
  const control = $("#benchSpotsOn"), k = state.kerosene || {};
  control.checked = !!b.spotsOn;
  control.disabled = !b.canChange || (!k.installed && !b.spotsOn);
  $("#spotsHelp").textContent = !k.installed ? "Install Kerosene on the Mods page to save spots."
    : !k.on ? "Enable Kerosene in Story or Sandbox on the Mods page to save spots."
    : "Aim the camera in game and press Ctrl+Shift+B. Use Addons → Bench spots in Kerosene to name a spot or choose weather.";
  $("#spotsNote").textContent = !$("#spotsList").childElementCount ? "No spots saved yet."
    : "To run a spot, pick it under Scene above. The camera holds for 12 seconds and then slides right for 20 seconds.";
  $$("#spotsList .delete").forEach(button => { button.disabled = !b.canChange; });
}
async function refreshBenchSpots() {
  try {
    const spots = await call("benchSpotsList") || [];
    $("#spotsList").replaceChildren(...spots.map(({ name, camera, hour, weather, canAdd }) => {
      const spot = el("article"), actions = el("div", "row-actions");
      const action = (label, style, click) => {
        const button = el("button", style, label);
        button.setAttribute("aria-label", label + ", " + name);
        button.onclick = click;
        actions.append(button);
      };
      action("Copy coordinates", "link", () => run("benchSpotCopy", { name }));
      action("Open folder", "link", () => run("benchSpotFolder", { name }));
      action("Rename", "link", () => {
        const form = el("form", "row-actions"), input = el("input"), save = el("button", "btn", "Save name");
        const cancel = el("button", "link", "Cancel");
        input.value = name; input.maxLength = 48; input.setAttribute("aria-label", "New name for " + name);
        cancel.type = "button"; cancel.onclick = () => { form.replaceWith(actions); };
        form.onsubmit = e => { e.preventDefault(); run("benchSpotRename", { name, next: input.value }); };
        form.append(input, save, cancel);
        actions.replaceWith(form);
        input.select();
      });
      if (canAdd) action("Add to repo", "link", () => run("benchSpotRepo", { name, replace: false }));
      actions.append(el("span", "spacer"));
      action("Delete", "link delete", () => confirmBox({ title: "Delete spot “" + name + "”?",
        text: "This permanently deletes the track, A/B test and coordinates. Previous results are kept.",
        yes: "Delete spot", danger: true, cmd: "benchSpotDelete", args: { name } }));
      spot.append(el("strong", null, name), el("div", "muted small",
        camera + "  ·  " + String(hour).padStart(2, "0") + ":00  ·  " + weather), actions);
      return spot;
    }));
    renderSpotControls(state.benchmark || {});
  } catch (error) { toast(error.message); }
}
let testScenes = [], sceneKey = "";
function showSceneAbout() {
  const scene = testScenes.find(s => s.id === $("#sceneSelect").value);
  $("#sceneAbout").textContent = scene ? scene.about : "";
}
function renderTestScenes(t) {
  testScenes = t.scenes || [];
  $("#sceneCard").hidden = !testScenes.length;
  $("#sceneStart").disabled = !t.canStart || !t.viceHook;
  $("#sceneStart").title = t.viceHook ? "" : "Needs ViceHook, which comes with Kerosene on the Mods page. Kerosene can stay switched off.";
  const key = JSON.stringify(testScenes);
  if (key === sceneKey) return;
  sceneKey = key;
  const chosen = $("#sceneSelect").value;
  $("#sceneSelect").replaceChildren(...testScenes.map(s => new Option(s.name, s.id)));
  if (testScenes.some(s => s.id === chosen)) $("#sceneSelect").value = chosen;
  showSceneAbout();
}
const BENCH_STATUS = { complete: "Complete", disturbed: "Disturbed", stopped: "Stopped", failed: "Failed" };
let benchKey = "";
function renderBenchmark(b) {
  renderSpotControls(b);
  // A new install brings its own routes.
  const scenesFor = (b.installed ? b.version || "" : "none") + (b.pending ? " pending" : "");
  if (scenesFor !== benchScenesFor) { benchScenesFor = scenesFor; refreshBenchScenes(); }
  $("#benchChip").textContent = b.installed ? "VIrage " + (b.version || "installed") : "Not installed";
  $("#benchChip").classList.toggle("good", !!b.installed);
  $("#benchText").hidden = !b.text;
  $("#benchText").textContent = b.text || "";
  $("#benchStart").hidden = !b.installed || !!b.running;
  $("#benchStart").disabled = !b.canStart;
  $("#benchStop").hidden = !b.running;
  $("#benchStop").disabled = !!b.stopping;
  $("#benchInstall").hidden = !!b.running;
  $("#benchInstall").textContent = b.outdated ? "Update VIrage" : b.installed ? "Reinstall" : "Install VIrage";
  $("#benchInstall").classList.toggle("primary", !b.installed || !!b.outdated);
  $("#benchInstall").classList.toggle("busy", !!b.pending);
  $("#benchInstall").disabled = $("#benchRemove").disabled = !b.canChange;
  $("#benchRemove").hidden = !b.installed || !!b.running;
  const runs = b.runs || [];
  const key = JSON.stringify(runs);
  if (key === benchKey) return;
  benchKey = key;
  $("#benchTable").hidden = $("#benchNote").hidden = !runs.length;
  $("#benchNone").hidden = runs.length > 0;
  $("#benchRuns").replaceChildren(...runs.map(r => {
    const tr = el("tr");
    const measured = r.passes.length > 0;
    const route = el("td", null, r.portWatch && r.shortRun ? r.route + ", short" : r.route);
    // What the run itself recorded; a dash where it did not.
    route.append(el("div", "muted small", [r.preset || "–", r.resolution || "–", r.virage ? "VIrage " + r.virage : "–"].join(" · ")));
    route.title = [r.console, r.runner, r.virage ? "VIrage " + r.virage : "VIrage version unknown", r.repeats + (r.repeats === 1 ? " run" : " runs"), r.uncapped ? "no frame limits" : "with frame limits"].join(" · ");
    const fps = el("td", "num", measured ? r.fps.toFixed(1) : "–");
    if (r.passes.length > 1) fps.title = "Average of " + r.passes.length + " parts:\n" + r.passes.map(p => p.name + ": " + p.fps.toFixed(1)).join("\n");
    const result = el("td", null, BENCH_STATUS[r.status] || r.status);
    result.title = r.message;
    const links = el("td", "num");
    const link = (text, cmd) => {
      const a = el("button", "link", text);
      a.setAttribute("aria-label", text + ", " + r.route + ", " + r.when);
      a.onclick = () => run(cmd, { id: r.id });
      return a;
    };
    if (r.report) links.append(link("Report", "benchmarkReport"), " ");
    links.append(link("Folder", "benchmarkFolder"));
    if (r.zip) links.append(" ", link("Results ZIP", "benchmarkZip"), " ", link("Report page", "benchmarkPortWatch"));
    tr.append(el("td", null, r.when), route, fps, el("td", "num", measured ? r.low.toFixed(1) : "–"),
      el("td", "num", measured ? r.p99.toFixed(1) + " ms" : "–"), result, links);
    return tr;
  }));
}

// ---- Mods ----
function buildMods() {
  $("#trueKeysDemoLaunch").onclick = () => run("trueKeysDemoLaunch");
  $("#trueKeysDemoBindings").onclick = () => run("trueKeysDemoBindings");
  $("#trueKeysDemoSource").onclick = () => run("url", { url: "https://github.com/FiveNine/truekeys" });
  $("#customModsOpen").onclick = () => run("open", { what: "customMods" });
  $("#aboutFluxer").onclick = () => run("openFluxer");
  $("#aboutKofi").onclick = () => run("url", { url: "https://ko-fi.com/nitricacid17" });
  $("#aboutGitHub").onclick = () => run("url", { url: "https://github.com/NitricAcidDev/Omega-VI" });
  $("#aboutIssues").onclick = () => run("url", { url: "https://github.com/NitricAcidDev/Omega-VI/issues" });
  const updatesToggle = $("#modUpdatesToggle");
  const updatesContent = $("#modUpdatesContent");
  const setUpdatesExpanded = expanded => {
    updatesToggle.setAttribute("aria-expanded", String(expanded));
    updatesContent.hidden = !expanded;
  };
  updatesToggle.onclick = () => setUpdatesExpanded(updatesToggle.getAttribute("aria-expanded") !== "true");
  $("#checkModUpdates").onclick = () => {
    setUpdatesExpanded(true);
    run("checkModUpdates");
  };
  $("#updateAllMods").onclick = () => {
    setUpdatesExpanded(true);
    run("updateAllMods");
  };

  $("#openDevTools").onclick = () => run("devTools");

  // An on/off switch for each installed mod (Web/Backend.ModSwitches.cs): off, it stays installed
  // but loads nothing from the next start on.
  for (const [id, key, label, help, needs = id] of [
    ["kerosene", "KeroseneOn", "Load in Story", "Load Kerosene when starting Story."],
    ["keroseneSandbox", "KeroseneSandboxOn", "Load in Sandbox", "Load Kerosene in single-player Sandbox.", "kerosene"],
    ["viMp", "ViMpOn", "Load VI-MP", "Uses the VI-MP freeroam profile on the next launch."],
    ["revivedMp", "RevivedMpOn", "Load ReVIvedMP", "Off: ReVIvedMP stays installed, but Host or Join is disabled."],
    ["meritline", "MeritlineOn", "Load Meritline", "Off: Meritline stays installed but does not load."],
    ["vise", "ViseOn", "Load VISE", "Off: VISE stays installed but does not load. Single player only."],
    ["customMods", "CustomModsOn", "Load custom mods", "Load compatible mods from the custom folder.", null],
  ]) {
    const item = { key, label, type: "toggle", needs, help, noDefault: true };
    byKey[key] = item;
    LAUNCHER_DEFAULTS[key] = key === "KeroseneSandboxOn";
    const t = row(item, true);
    t.classList.add("inline");
    $("#" + id + "Toggle").replaceWith(t);
  }

  // Kerosene (someone else's mod menu): installed into the runner's mods folder, or removed so
  // nothing of it loads. scripts/Install-Kerosene.ps1 does both.
  $("#keroseneInstall").onclick = () => run("keroseneInstall");
  $("#keroseneRemove").onclick = () => run("keroseneRemove");
  $("#keroseneTrailerOn").onchange = e => run("keroseneTrailerSet", { enabled: e.target.checked });
  $("#viMpInstall").onclick = () => run("viMpInstall");
  $("#viMpRemove").onclick = () => run("viMpRemove");
  $("#viMpBrowse").onclick = () => run("viMpBrowse");
  localStorage.removeItem("viMpServer");
  $("#viMpSource").onclick = () => run("url", { url: "https://github.com/VI-MP/VI-MP" });
  $("#revivedMpOpen").onclick = () => run("revivedMpOpen");
  $("#revivedMpInstall").onclick = () => run("revivedMpInstall");
  $("#revivedMpRemove").onclick = () => run("revivedMpRemove");
  $("#revivedMpSource").onclick = () => run("url", { url: "https://github.com/ReVIvedMP/ReVIved-MP" });
  $("#keroseneSource").onclick = () => run("url", { url: "https://github.com/ACDevkit/Kerosene" });

  // Meritline (someone else's achievement overlay): built from pinned source into the runner's
  // mods folder, or removed. scripts/Install-Meritline.ps1 does both.
  $("#meritlineInstall").onclick = () => run("meritlineInstall");
  $("#meritlineRemove").onclick = () => run("meritlineRemove");
  $("#meritlineSource").onclick = () => run("url", { url: "https://github.com/iamdopamine/Meritline" });

  // VISE (someone else's script and plugin loader): scripts/Install-VISE.ps1 downloads or removes it.
  $("#viseInstall").onclick = () => run("viseInstall");
  $("#viseRemove").onclick = () => run("viseRemove");
  $("#viseOpen").onclick = () => run("open", { what: "vise" });
  $("#viseSource").onclick = () => run("url", { url: "https://github.com/letilav0/VISE" });

  // DLSS neural rendering: the model file (dropped or picked, checked by the window), an
  // on/off toggle (off by default) and the strength. Both rows are F1's NEURAL RENDERING row
  // (OMEGA_NEURAL: empty is off, else the strength); the strength chosen while off is kept
  // here and used when the toggle goes on.
  const neuralOn = () => { const v = raw("OMEGA_NEURAL"); return v != null && v !== "" && v !== "0"; };
  const keptStrength = () => localStorage.getItem("neuralStrength") || "1";
  const onRow = { key: "OMEGA_NEURAL_ON", label: "Neural rendering", type: "toggle", choices: ["", "1"], def: "", live: true, needs: "neural",
    help: "Off by default. Off loads nothing.",
    get: () => neuralOn() ? "1" : "",
    onChange: v => set("OMEGA_NEURAL", v ? keptStrength() : "") };
  const strength = { key: "OMEGA_NEURAL_STRENGTH", label: "Strength", type: "choice", def: "1", live: true, needs: "neural",
    choices: [["0.25", "25 %"], ["0.5", "50 %"], ["0.75", "75 %"], ["1", "100 %"]],
    get: () => neuralOn() ? String(raw("OMEGA_NEURAL")) : keptStrength(),
    onChange: v => { localStorage.setItem("neuralStrength", v); if (neuralOn()) set("OMEGA_NEURAL", v); else refreshAll(); } };
  [[onRow, "#neuralToggle"], [strength, "#neuralStrength"]].forEach(([item, at]) => {
    byKey[item.key] = item;
    const r = row(item, true);
    r.classList.add("inline");
    $(at).replaceWith(r);
  });
  // The model's colour, brightness limit and exposure (F1's NR rows, live).
  const tuning = $("#neuralTuning");
  [
    { key: "OMEGA_NEURAL_COLOUR", label: "Model colour", type: "choice", def: "", live: true, needs: "neural",
      choices: [["", "Keep DLSS colours"], ["0.25", "25 %"], ["0.5", "50 %"], ["0.75", "75 %"], ["1", "Model's colours"]],
      help: "How much of the model's own colour is taken. Keep DLSS colours: only its detail and light, so a red car stays red (the model repaints some materials much darker)." },
    { key: "OMEGA_NEURAL_LIMIT", label: "Brightness change", type: "choice", def: "", live: true, needs: "neural",
      choices: [["0", "None"], ["0.1", "Up to 10 %"], ["", "Up to 25 %"], ["0.5", "Up to 50 %"], ["4", "Any"]],
      help: "The most the model may brighten or darken a pixel. None keeps DLSS's brightness." },
    { key: "OMEGA_NEURAL_EXPOSURE", label: "Exposure shown to the model", type: "choice", def: "", live: true, needs: "neural",
      choices: [["0.5", "0.5×"], ["0.75", "0.75×"], ["", "1×"], ["1.5", "1.5×"], ["2", "2×"]],
      help: "Brightness of the picture the model sees. Raise it if dark scenes smear, lower it if bright areas lose detail." },
  ].forEach(item => { byKey[item.key] = item; tuning.append(row(item)); });
  const drop = $("#neuralDrop");
  $("#neuralPick").onclick = () => run("neuralPick");
  drop.onclick = () => run("neuralPick");
  drop.onkeydown = e => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); run("neuralPick"); } };
  $("#neuralClear").onclick = () => run("neuralClear");
  // The page itself never opens a dropped file.
  ["dragover", "drop"].forEach(t => window.addEventListener(t, e => e.preventDefault()));
  drop.addEventListener("dragenter", e => { e.preventDefault(); drop.classList.add("over"); });
  drop.addEventListener("dragover", e => { e.preventDefault(); e.dataTransfer.dropEffect = "copy"; drop.classList.add("over"); });
  drop.addEventListener("dragleave", () => drop.classList.remove("over"));
  drop.addEventListener("drop", e => {
    e.preventDefault();
    drop.classList.remove("over");
    const files = e.dataTransfer && e.dataTransfer.files;
    if (!files || !files.length) return;
    // The window reads the file's path from the WebView2 file object sent with the message.
    if (host && host.postMessageWithAdditionalObjects) {
      const id = ++seq;
      new Promise((resolve, reject) => {
        waiting.set(id, { resolve, reject });
        host.postMessageWithAdditionalObjects({ id, cmd: "neuralFile", args: {} }, [files[0]]);
      }).then(handle, err => toast(err.message));
    } else toast("Dropping files needs the launcher window: use Choose file.");
  });
}

// Mods with a Story and a Sandbox switch each (Web/Backend.CustomMods.cs). Drawn again only
// when something changed, and the switch in use keeps the keyboard focus.
const modLists = {};
function renderModList(at, status, mods, empty) {
  const items = mods?.items ?? [];
  const text = $(status);
  text.textContent = mods?.error || (items.length ? "" : empty);
  text.hidden = !text.textContent;
  const key = JSON.stringify(items);
  if (modLists[at] === key) return;
  modLists[at] = key;
  const list = $(at);
  const focused = list.contains(document.activeElement) ? document.activeElement.dataset.mod : null;
  list.hidden = !items.length;
  list.replaceChildren(...items.map(mod => {
    const line = el("div", "mod-mode-row" + (mod.loads ? "" : " off"));
    const name = el("div", "mod-mode-name");
    name.append(el("strong", "", mod.name));
    if (mod.note) name.append(el("div", "muted small", mod.note));
    line.append(name);
    for (const [mode, label] of [["story", "Story"], ["sandbox", "Sandbox"]]) {
      const box = el("label", "mod-mode", label);
      const input = el("input", "switch");
      input.type = "checkbox";
      input.setAttribute("role", "switch");
      input.setAttribute("aria-label", `Load ${mod.name} in ${label}`);
      input.dataset.mod = mode + " " + mod.id;
      input.checked = mod[mode];
      input.disabled = !mod.loads;
      input.onchange = () => {
        // The answer decides what is shown, also when nothing changed.
        delete modLists[at];
        run("modMode", { id: mod.id, sandbox: mode === "sandbox", on: input.checked });
      };
      box.append(input);
      line.append(box);
    }
    return line;
  }));
  if (focused) [...list.querySelectorAll("input")].find(input => input.dataset.mod === focused)?.focus();
}

// ---- System ----
let lastChecks = "";
function buildSystem() {
  $("#deferShaderCacheNotice").onclick = () => run("deferShaderCacheNotice");
  $("#checkAgain").onclick = () => run("checks");
  $("#copyReport").onclick = () => run("report");
  buildBugReport();
  $$(".u-check").forEach(b => b.onclick = () => {
    if (b.closest("#page-home")) $("#homeUpdateNote").hidden = false;
    run("checkUpdates");
  });
  $$("#updateChannel button").forEach(b => b.onclick = () => run("setUpdateChannel", { channel: b.dataset.channel }));
  $("#autoUpdates").onchange = e => run("setAutoUpdates", { enabled: e.target.checked });
  $$(".u-releases").forEach(b => b.onclick = () => run("openReleases"));
  $("#railFluxer").onclick = () => run("openFluxer");
  $("#railKofi").onclick = () => run("url", { url: "https://ko-fi.com/nitricacid17" });
  $("#railGitHub").onclick = () => run("url", { url: "https://github.com/NitricAcidDev/Omega-VI" });
  $("#railVersion").onclick = () => { show("setup"); run("checkUpdates"); };
  $$(".u-verify").forEach(b => b.onclick = () => run("verify"));
  $$(".u-force").forEach(b => b.onclick = () => run("forceUpdate"));
  $$(".u-now").forEach(b => b.onclick = () => run("update", { rebuild: b.dataset.rebuild === "true" }));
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
/// Play time on Home: the runner's count (runner-230) and each save slot of the game.
function renderPlaytime(p) {
  const saves = p.saves || [];
  $("#playtimeChip").textContent = p.counted ? p.total + " played" : "Not counted yet";
  $("#playtimeChip").className = "chip " + (p.counted ? "good" : "");
  const modes = $("#playtimeModes");
  modes.hidden = !p.counted;
  if (!modes.hidden) {
    const times = ["Story " + p.story, "Sandbox " + p.sandbox, "VI-MP " + p.viMp, "ReVIved " + p.revived];
    modes.textContent = times.join(" · ");
  }
  const body = $("#playtimeSaves");
  body.replaceChildren(...saves.map(sv => {
    const tr = document.createElement("tr");
    const played = sv.hours == null ? "Not counted yet" : (sv.whole ? "" : "at least ") + sv.hours;
    for (const [text, cls] of [[sv.label, ""], [sv.modeLabel || "", "mode mode-" + (sv.mode || "story")], [sv.savedAt || "", "muted"], [played, "num" + (sv.hours == null ? " muted" : "")]]) {
      const td = document.createElement("td");
      td.textContent = text;
      if (cls) td.className = cls;
      tr.append(td);
    }
    return tr;
  }));
  $("#playtimeTable").hidden = saves.length === 0;
  const counted = saves.filter(sv => sv.hours != null).length;
  $("#playtimeSummary").textContent = saves.length === 0 ? "Time per save: no saves yet"
    : "Time per save: " + saves.length + (saves.length === 1 ? " save" : " saves") + (counted ? ", " + counted + " counted" : "");
  $("#playtimeNote").textContent = (p.counted
    ? "Counted since " + p.since + ", only while you play: in the world, the game in front, not paused for more than two minutes and the F1 menu closed. "
    : "Omega counts play time from your next start, only while you play: in the world, the game in front, not paused for more than two minutes and the F1 menu closed. ")
    + "The game keeps its own time inside each save where Omega cannot read it, so a save made before the count shows its time after it is saved again. "
    + "\"At least\": a game loaded from a save made before the count."
    + (p.estimate ? " The total and your current save include about " + p.estimate + " estimated for play before the count began." : "");
}

/// Session FPS reports on Home (Backend.Sessions.cs). Base FPS: generated frames are not counted.
const P99_TIP = "99th percentile time between presents, typical: each five-second log report has its own, and this is the middle of them, weighted by frames. It is not one figure over every frame of the session.";
const sessionPicked = [];
let sessionKey = "";
function renderSessions(list) {
  const key = JSON.stringify(list.map(s => s.id));
  if (key === sessionKey) return;
  sessionKey = key;
  for (let i = sessionPicked.length - 1; i >= 0; i--) if (!list.some(s => s.id === sessionPicked[i])) sessionPicked.splice(i, 1);
  const last = list[0];
  $("#sessionChip").textContent = last ? last.when : "None recorded";
  $("#sessionEmpty").hidden = !!last;
  for (const id of ["#sessionStats", "#sessionNote", "#sessionDrop", "#sessionButtons"]) $(id).hidden = !last;
  $("#sessionP99Head").title = P99_TIP;
  if (last) {
    const stat = (value, label, tip) => {
      const box = el("div", "session-stat");
      box.append(el("strong", null, value), el("span", "muted small", label));
      if (tip) box.title = tip;
      return box;
    };
    $("#sessionStats").replaceChildren(
      stat(last.fps.toFixed(1), "Average base FPS", "Frames the game rendered, over the gameplay counted. Frame generation's added frames are not counted."),
      stat(last.p99.toFixed(1) + " ms", "99th percentile frame time (typical)", P99_TIP),
      stat(last.slowest.toFixed(1), "Slowest interval FPS", "The lowest average over one log report of about five seconds."),
      stat(last.gameplay.toFixed(1) + " min", "Gameplay counted", "Menus, loading and very light scenes are left out."));
    $("#sessionNote").textContent = "Base FPS, gameplay only. " + last.exit + "."
      + (last.partial ? " The log was incomplete: this covers only part of the session." : "");
  }
  const tests = (last && last.tests) || [];
  $("#sessionTests").hidden = !tests.length;
  $("#sessionTestRows").replaceChildren(...tests.map(t => {
    const tr = el("tr");
    const name = t.name.replaceAll("_", " ");
    tr.append(el("td", null, name.charAt(0).toUpperCase() + name.slice(1)),
      el("td", "num", (t.ms > 0 ? "+" : "") + t.ms.toFixed(2) + " ms"), el("td", "num", t.off.toFixed(1)), el("td", "num", t.on.toFixed(1)),
      el("td", null, t.verdict.charAt(0).toUpperCase() + t.verdict.slice(1)));
    tr.title = t.rounds + " rounds, give or take " + t.error.toFixed(2) + " ms";
    return tr;
  }));
  $("#sessionSummary").textContent = "History: " + list.length + (list.length === 1 ? " session" : " sessions");
  $("#sessionRows").replaceChildren(...list.map(s => {
    const tr = el("tr");
    const tick = el("input");
    tick.type = "checkbox";
    tick.checked = sessionPicked.includes(s.id);
    tick.setAttribute("aria-label", "Compare the session of " + s.when);
    tick.onchange = () => {
      const at = sessionPicked.indexOf(s.id);
      if (at >= 0) sessionPicked.splice(at, 1);
      if (tick.checked) sessionPicked.push(s.id);
      // Two at most: the oldest tick makes way.
      if (sessionPicked.length > 2) sessionPicked.shift();
      $$("#sessionRows input").forEach((box, i) => { box.checked = sessionPicked.includes(list[i].id); });
      renderSessionCompare(list);
    };
    const first = el("td");
    first.append(tick);
    tr.append(first, el("td", null, s.when + (s.partial ? " (part)" : "")), el("td", "num", s.gameplay.toFixed(1) + " min"),
      el("td", "num", s.fps.toFixed(1)), el("td", "num", s.p99.toFixed(1) + " ms"), el("td", "num", s.slowest.toFixed(1)));
    tr.title = s.settings.map(x => x.name + ": " + x.value).join("\n");
    return tr;
  }));
  renderSessionCompare(list);
}
function renderSessionCompare(list) {
  // The list is newest first: the earlier of the two goes on the left.
  const two = list.filter(s => sessionPicked.includes(s.id)).reverse();
  $("#sessionCompare").hidden = two.length !== 2;
  if (two.length !== 2) return;
  const [a, b] = two;
  $("#sessionA").textContent = a.when;
  $("#sessionB").textContent = b.when;
  const row = (name, left, right, diff, cls) => {
    const tr = el("tr", cls);
    tr.append(el("td", null, name), el("td", null, left), el("td", null, right), el("td", "num", diff));
    return tr;
  };
  const number = (name, key, unit) => {
    const change = a[key] ? 100 * (b[key] - a[key]) / a[key] : 0;
    return row(name, a[key].toFixed(1) + unit, b[key].toFixed(1) + unit,
      (change > 0 ? "+" : "") + change.toFixed(0) + " %" + (Math.abs(change) < 15 ? " (noise)" : ""));
  };
  const settings = a.settings.map((x, i) => {
    const other = (b.settings[i] || {}).value || "";
    return row(x.name, x.value, other, x.value === other ? "" : "Differs", x.value === other ? "" : "differs");
  });
  $("#sessionDiff").replaceChildren(
    number("Average base FPS", "fps", ""),
    number("99th percentile frame time (typical)", "p99", " ms"),
    number("Slowest interval FPS", "slowest", ""),
    row("Gameplay counted", a.gameplay.toFixed(1) + " min", b.gameplay.toFixed(1) + " min", ""),
    row("Runner", a.runner, b.runner, a.runner === b.runner ? "" : "Differs", a.runner === b.runner ? "" : "differs"),
    ...settings);
}
$("#sessionCopy").onclick = () => {
  const list = state.sessions || [];
  const ids = sessionPicked.length ? [...sessionPicked] : list.slice(0, 1).map(s => s.id);
  run("sessionsCopy", { ids });
};
$("#sessionClear").onclick = () => confirmBox({ title: "Clear session history?", text: "Removes every saved session report of this player profile.",
  yes: "Clear history", danger: true, cmd: "sessionsClear" });

/// Save backups on the Saves page (Backend.SaveBackups.cs). The rows are built again only when they change.
let saveBackupsKey = "";
function renderSaveBackups(b) {
  const list = b.entries || [];
  const autosaves = b.autosaves || [];
  $("#saveBackupsOn").checked = raw("SaveBackupsOn") !== false;
  $("#keepAutosavesOn").checked = raw("KeepAutosavesOn") !== false;
  // Five are kept per category, so the total is shown split by category.
  const perMode = new Map();
  for (const a of autosaves) perMode.set(a.modeLabel, (perMode.get(a.modeLabel) || 0) + 1);
  $("#autosavesTable").hidden = autosaves.length === 0;
  $("#autosavesSummary").textContent = autosaves.length === 0 ? "No autosaves kept yet."
    : "Kept now: " + [...perMode].map(([label, n]) => label + " " + n).join(", ") + ".";
  $("#saveBackupsChip").textContent = b.restoring ? "Restoring…" : b.busy ? "Backing up…" : list.length ? "Last " + list[0].date : "No backups yet";
  $("#saveBackupsChip").className = "chip " + (list.length ? "good" : "");
  $("#saveBackupNow").disabled = !!b.busy;
  $("#saveBackupNow").classList.toggle("busy", !!b.busy && !b.restoring);
  $("#saveBackupsTable").hidden = list.length === 0;
  $("#saveBackupsSummary").textContent = list.length === 0 ? "No backups yet." : list.length + (list.length === 1 ? " backup" : " backups");
  const key = JSON.stringify([list, autosaves, b.canRestore]);
  if (key === saveBackupsKey) return;
  saveBackupsKey = key;
  const fill = (body, rows, cmd, cells) => $(body).replaceChildren(...rows.map(e => {
    const tr = el("tr");
    tr.append(el("td", null, e.save || "Unknown"), el("td", "mode mode-" + e.mode, e.modeLabel), el("td", "muted", e.date), ...cells(e));
    const cell = el("td", "num"), button = el("button", "btn", "Restore");
    button.disabled = !b.canRestore;
    button.setAttribute("aria-label", `Restore ${e.modeLabel} saves from ${e.date}`);
    button.onclick = () => run(cmd, { id: e.id });
    cell.append(button);
    tr.append(cell);
    return tr;
  }));
  fill("#saveBackupsList", list, "saveBackupRestore", e => [el("td", "muted", e.reason), el("td", "num", e.size)]);
  fill("#autosavesList", autosaves, "autosaveRestore", () => []);
}

/// The Achievements page: Meritline's catalog and progress (Backend.Achievements.cs).
let achFilter = "all", achKey = "";
function renderAchievements(a) {
  const list = a.list || [];
  $("#achievementsTab").hidden = !a.available;
  if (!a.available) { if (page === "achievements") show("home"); return; }
  $("#achChip").textContent = a.unlocked + " / " + a.count + " \u00b7 " + a.score + " G";
  $("#achChip").className = "chip " + (a.unlocked ? "good" : "");
  $("#achSummary").textContent = a.unlocked === a.count ? "Every achievement unlocked."
    : a.unlocked + " of " + a.count + " unlocked, " + a.score + " of " + a.total + " Gamerscore.";
  $("#achBar").style.width = (a.count ? 100 * a.unlocked / a.count : 0) + "%";
  $$("#achFilter button").forEach(b => { b.classList.toggle("on", b.dataset.v === achFilter); b.setAttribute("aria-checked", String(b.dataset.v === achFilter)); });
  const key = achFilter + JSON.stringify(list.map(x => [x.pct, x.unix]));
  if (key === achKey) return;
  achKey = key;
  // Unlocked first, newest first; then the rest by progress, then the game's order.
  const shown = list.filter(x => achFilter === "all" || (achFilter === "unlocked") === x.unlocked)
    .sort((x, y) => (y.unlocked - x.unlocked) || (x.unlocked ? y.unix - x.unix : y.pct - x.pct) || x.id - y.id);
  $("#achGrid").replaceChildren(...shown.map(x => {
    const el = document.createElement("div");
    el.className = "ach" + (x.unlocked ? " done" : "");
    const icon = document.createElement(x.icon ? "img" : "span");
    icon.className = "ach-icon";
    if (x.icon) { icon.src = "meritline-icons/" + x.id + ".png"; icon.alt = ""; icon.loading = "lazy"; }
    const text = document.createElement("div");
    text.className = "ach-text";
    const head = document.createElement("div");
    head.className = "ach-head";
    const name = document.createElement("strong");
    name.textContent = x.name;
    const g = document.createElement("span");
    g.className = "ach-g";
    g.textContent = x.score + " G";
    head.append(name, g);
    const how = document.createElement("small");
    how.className = "muted";
    how.textContent = x.how;
    const foot = document.createElement("small");
    foot.className = "ach-foot";
    if (x.unlocked) foot.textContent = "Unlocked " + x.at;
    else if (x.pct > 0) {
      const bar = document.createElement("span");
      bar.className = "ach-prog";
      const fill = document.createElement("i");
      fill.style.width = x.pct + "%";
      bar.append(fill);
      foot.append(bar, document.createTextNode(x.pct + "%"));
    } else foot.textContent = "Locked";
    text.append(head, how, foot);
    el.append(icon, text);
    return el;
  }));
}
$$("#achFilter button").forEach(b => b.onclick = () => { achFilter = b.dataset.v; renderAchievements(state.achievements || {}); });

function renderState() {
  $("#photosTab").hidden = state.photosEnabled === false;
  const s = state;
  const showSpecial = s.showSpecialEdition !== false;
  const showBonus = s.showBonusPack !== false;
  const specialLabel = s.specialEditionLabel || "DLC 1";
  const bonusLabel = s.bonusPackLabel || "DLC 2";
  if (info.showSpecialEdition !== showSpecial || info.showBonusPack !== showBonus
      || info.specialEditionLabel !== specialLabel || info.bonusPackLabel !== bonusLabel) {
    info.showSpecialEdition = showSpecial;
    info.showBonusPack = showBonus;
    info.specialEditionLabel = specialLabel;
    info.bonusPackLabel = bonusLabel;
    applyDlcLabels(s);
    filter();
  }
  const gameCard = $(".game-card");
  window.updateSettingsNavigation?.();
  renderQualityPresets();
  $("#previewQuickUnavailable").hidden = !!s.previewAvailable;
  $("#previewQuickOmega").hidden = !s.previewAvailable;
  $("#previewQuickGraphics").hidden = !s.previewAvailable;
  const graphicsStatus = [!!s.running, !!s.previewAvailable, raw("OMEGA_MENU_CONSOLE") || "", !!s.proMode,
    raw("FillWideScreens"), raw("OMEGA_GAME_DISPLAY"), raw("OMEGA_ENV_LARP_WINDOW_MEMORY")].join("/");
  if (gameCard.dataset.graphicsStatus !== graphicsStatus) {
    gameCard.dataset.graphicsStatus = graphicsStatus;
    filter();
    window.refreshPreviewGraphics?.();
  }
  const profile = s.playerProfiles;
  const profileCard = $("#playerProfiles");
  profileCard.hidden = !profile;
  if (profile) {
    const picker = $("#playerProfile");
    const signature = JSON.stringify([profile.active, profile.entries]);
    if (picker.dataset.profiles !== signature) {
      picker.dataset.profiles = signature;
      const choice = select({ label: "Active profile", local: true, virtual: true,
        get: () => state.playerProfiles.active, choices: profile.entries.map(entry => [entry.id, entry.name]) },
        async id => {
          if (!state.playerProfiles.canSwitch) return;
          choice.querySelector("button").disabled = true;
          try { await run("switchPlayerProfile", { id }); }
          finally { choice.querySelector("button").disabled = !state.playerProfiles.canSwitch; }
        });
      picker.replaceChildren(choice);
      choice.refresh();
      $("#playerProfileName").value = profile.entries.find(entry => entry.id === profile.active)?.name ?? "";
    }
    picker.querySelector("button").disabled = !profile.canSwitch;
  }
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
  btn.textContent = sh.running ? "Cancel" : "Start warm-up";
  btn.disabled = !sh.canStart;
  btn.classList.toggle("busy", !!sh.running);
  $("#shaderText").textContent = sh.text || (!s.previewAvailable ? "Install the runner in Setup before warming up shaders."
    : !s.gameValid ? "Choose your game folder in Setup before warming up shaders."
    : "Translates and builds every shader for the current settings.");
  $("#shaderCounts").textContent = sh.counts || "";
  renderWarmup(s.warmup || {}, sh);
  $("#shaderCacheNotice").hidden = !s.shaderCacheNotice;

  const updates = s.modUpdates || {};
  const modRows = updates.entries || [];
  const available = modRows.filter(update => update.available);
  const checkingMods = updates.busy || updates.checking;
  $("#checkModUpdates").disabled = !updates.canCheck || checkingMods;
  $("#updateAllMods").disabled = !available.length || checkingMods;
  $("#modUpdateStatus").textContent = updates.busy ? "Installing mod updates…" :
    updates.checking ? "Checking upstream releases…" :
    updates.checkedVersions ? (available.length ? `${available.length} update${available.length === 1 ? "" : "s"} available.` :
      "No updates ready to install.") : "Installed mods update automatically while the game is closed.";
  const displayVersion = version => /^[a-f0-9]{40}$/i.test(version) ? version.slice(0, 12) : version;
  $("#modUpdateList").replaceChildren(...modRows.map(update => {
    const line = el("div", "row-actions mod-update-row");
    const detail = [update.installed ? `Installed ${update.installedVersion ? displayVersion(update.installedVersion) : "version unknown"}` : "Not installed"];
    if (!update.installed && update.target) detail.push(`Available ${displayVersion(update.target)}`);
    if (update.upstream && update.upstream !== update.target)
      detail.push(`Developer release ${displayVersion(update.upstream)}`);
    const description = el("div", "");
    description.append(el("strong", "", update.name), el("div", "muted small", detail.join(" · ")));
    line.append(description);
    if (update.available) {
      const button = el("button", "btn", `Update to ${displayVersion(update.target)}`);
      button.setAttribute("aria-label", `Update ${update.name} to ${displayVersion(update.target)}`);
      button.disabled = checkingMods;
      button.onclick = () => run("updateMod", { id: update.id });
      line.append(button);
    }
    return line;
  }));

  const trueKeys = s.trueKeysDemo;
  $("#trueKeysDemoCard").hidden = !trueKeys;
  $("#trueKeysDemoLaunch").textContent = trueKeys?.installed ? "Play TrueKeys demo" : "Install and play demo";
  $("#trueKeysDemoLaunch").disabled = !trueKeys?.canLaunch;
  $("#trueKeysDemoBindings").hidden = !trueKeys?.installed;

  const customMods = s.customMods;
  $("#customModsCard").hidden = !customMods;
  renderModList("#customModsList", "#customModsStatus", customMods, "No custom mods found.");
  const mp = s.viMp;
  $("#viMpControls").hidden = $("#viMpChip").hidden = $("#viMpText").hidden = !mp;
  if (mp) {
    $("#viMpChip").textContent = mp.installed ? ["Installed", mp.version].filter(Boolean).join(" ") + (mp.on ? "" : " · off") : "Not installed";
    $("#viMpChip").classList.toggle("good", !!mp.installed && !!mp.on);
    $("#viMpText").textContent = mp.text;
    $("#viMpInstall").textContent = mp.installed ? "Reinstall" : "Install VI-MP";
    $("#viMpInstall").disabled = $("#viMpRemove").disabled = !mp.canChange;
    $("#viMpRemove").hidden = !mp.installed;
    $("#viMpBrowse").hidden = !mp.installed;
    $("#viMpBrowse").disabled = !mp.canBrowse;
  }

  const revived = s.revivedMp || {};
  $("#revivedMpText").textContent = revived.text || "";
  $("#revivedMpChip").textContent = revived.installed ? [`Installed ${revived.version || ""}`.trim(), revived.on ? "" : "· off"].filter(Boolean).join(" ") : "Not installed";
  $("#revivedMpChip").className = "chip " + (revived.installed && revived.on ? "good" : "");
  $("#revivedMpInstall").textContent = revived.installed ? "Reinstall" : "Install ReVIvedMP";
  $("#revivedMpInstall").disabled = !revived.canChange || !!revived.pending;
  $("#revivedMpInstall").classList.toggle("busy", !!revived.pending && !revived.installed);
  $("#revivedMpRemove").hidden = !revived.installed;
  $("#revivedMpRemove").disabled = !revived.canChange || !!revived.pending;
  $("#revivedMpOpen").hidden = !revived.installed;
  $("#revivedMpOpen").disabled = !revived.canOpen;

  const k = s.kerosene || {};
  $("#keroseneText").textContent = k.text || "";
  $("#keroseneChip").textContent = k.installed ? "Installed" + (k.version ? " " + k.version : "") + (k.on === false ? " · off" : "") : "Not installed";
  $("#keroseneChip").className = "chip " + (k.installed && k.on !== false ? "good" : "");
  const ki = $("#keroseneInstall");
  ki.textContent = k.installed ? "Reinstall" : "Install Kerosene";
  ki.disabled = !k.canChange;
  ki.classList.toggle("busy", !!k.pending && !k.installed);
  $("#keroseneRemove").hidden = !k.installed;
  $("#keroseneRemove").disabled = !k.canChange;

  const kt = s.keroseneTrailer || {};
  $("#keroseneTrailerText").textContent = kt.text || "";
  $("#keroseneTrailerChip").textContent = kt.installed ? "Installed · experimental" : "Not installed";
  $("#keroseneTrailerChip").className = "chip " + (kt.installed ? "warn" : "");
  $("#keroseneTrailerOn").checked = !!kt.on;
  $("#keroseneTrailerOn").disabled = !kt.canChange;

  renderPlaytime(s.playtime || {});
  renderSessions(s.sessions || []);
  renderBenchmark(s.benchmark || {});
  renderTestScenes(s.testScenes || {});

  renderSaveBackups(s.saveBackups || {});
  renderAchievements(s.achievements || {});

  const vs = s.vise || {};
  $("#viseText").textContent = vs.text || "";
  $("#viseChip").textContent = vs.installed ? "Installed" + (vs.version ? " " + vs.version : "") + (vs.on === false ? " · off" : "") : "Not installed";
  $("#viseChip").className = "chip " + (vs.installed && vs.on !== false ? "good" : "");
  $("#viseInstall").textContent = vs.installed ? "Reinstall" : "Install VISE";
  $("#viseInstall").disabled = !vs.canChange;
  $("#viseRemove").hidden = !vs.installed;
  $("#viseRemove").disabled = !vs.canChange;
  $("#viseOpen").hidden = !vs.installed;
  renderModList("#viseModsList", "#viseModsError", vs.mods, "");

  const ml = s.meritline || {};
  $("#meritlineText").textContent = ml.text || "";
  $("#meritlineChip").textContent = ml.installed ? "Installed" + (ml.version ? " " + ml.version : "") + (ml.on === false ? " · off" : "") : "Not installed";
  $("#meritlineChip").className = "chip " + (ml.installed && ml.on !== false ? "good" : "");
  const mli = $("#meritlineInstall");
  mli.textContent = ml.installed ? "Reinstall" : "Install Meritline";
  mli.disabled = !ml.canChange;
  mli.classList.toggle("busy", !!ml.pending && !ml.installed);
  $("#meritlineRemove").hidden = !ml.installed;
  $("#meritlineRemove").disabled = !ml.canChange;

  const n = s.neural || {};
  $("#neuralChip").textContent = n.valid ? "Ready" : n.set ? "Invalid" : "No file";
  $("#neuralChip").className = "chip " + (n.valid ? "good" : n.set ? "bad" : "");
  $("#neuralPath").textContent = n.path || "or click to choose it";
  $("#neuralText").textContent = n.text || "";
  $("#neuralClear").hidden = !n.set;

  showVersions(s.build);
  const u = s.update || {};
  const setup = s.setup || { installed: s.previewAvailable, canInstall: true };
  const portable = !u.hasRepo;
  const off = !!u.busy || setup.busy;
  $("#homeSetup").hidden = setup.installed && s.gameValid;
  $("#setupRunnerChip").textContent = setup.busy ? "Setting up" : setup.installed ? "Installed" : "Not installed";
  $("#setupRunnerChip").classList.toggle("good", !!setup.installed && !setup.busy);
  $("#runnerSetupActions").hidden = !!setup.installed && !portable && !setup.hasLog;
  $("#installBundledRunner").hidden = !!setup.installed;
  $("#installBundledRunner").disabled = !setup.canInstall;
  $("#buildRunnerFromSource").hidden = !!setup.installed || !!u.nightly;
  $("#buildRunnerFromSource").disabled = !setup.canInstall;
  $("#runnerSetupDetail").textContent = setup.installed
    ? setup.version || "Version unavailable"
    : u.nightly
      ? "Install the latest Nightly build from GitHub. You can choose to build it locally if a download is unavailable."
      : "Install the published runner and its runtimes. Building from source also installs missing build tools.";
  $("#chooseRunnerPackage").hidden = !!setup.installed;
  $("#chooseRunnerPackage").disabled = !setup.canInstall;
  $("#repairRunnerPackage").hidden = !setup.installed || !portable;
  $("#repairRunnerPackage").disabled = !setup.canInstall;
  $("#openRunnerSetupLog").hidden = !setup.hasLog;
  $("#runnerInstallNote").hidden = !setup.text;
  $("#runnerInstallNote").textContent = setup.text || "";
  $("#runnerFolder").textContent = (setup.folderMissing ? "Folder not available: " : "Folder: ") + (setup.folder || "");
  $("#changeRunnerFolder").disabled = !setup.canInstall;
  $("#openRunnerFolder").hidden = !setup.installed;
  $("#defaultRunnerFolder").hidden = !setup.folderCustom;
  $("#defaultRunnerFolder").disabled = !setup.canInstall;
  $("#setupGameChip").textContent = s.gameValid ? "Found" : "Not set";
  $("#setupGameChip").classList.toggle("good", !!s.gameValid);
  $("#setupGameDetail").textContent = s.gameValid ? s.gameDirectory
    : "Select your own Xbox game folder containing game_scarlett_master.exe.";
  $("#setupContinue").hidden = !s.canLaunch;
  $$("#updateChannel button").forEach(b => {
    const active = b.dataset.channel === (u.nightly ? "nightly" : "stable");
    b.classList.toggle("on", active);
    b.setAttribute("aria-pressed", String(active));
    b.disabled = !!u.verifying || setup.busy;
  });
  $("#updateChannelHelp").textContent = u.switchPending
    ? `Stable is selected but not installed yet. ${u.rollBack ? "Roll back" : "Update"} to finish.`
    : !u.nightly ? "Published releases only."
    : "Downloads the GitHub build for the latest Main commit. Local builds are optional.";
  $("#autoUpdateRow").hidden = !!u.nightly;
  $("#autoUpdates").checked = !!u.automatic;
  $("#autoUpdates").disabled = setup.busy;
  $$(".u-text").forEach(e => e.textContent = u.text || "Omega checks when it opens and every five minutes.");
  $("#homeUpdateNote").textContent = u.text || "Checking for updates…";
  $$(".u-check").forEach(b => { b.disabled = off; b.classList.toggle("busy", !!u.busy && !u.verifying); });
  $$(".u-verify").forEach(b => { b.hidden = portable; b.disabled = off; b.classList.toggle("busy", !!u.verifying); });
  $$(".u-force").forEach(b => { b.hidden = portable || !u.nightly; b.disabled = off; });
  $$(".u-now").forEach(b => {
    const buildCurrent = !portable && !(u.waiting > 0) && (!setup.installed || (u.nightly && u.upToDate));
    b.hidden = !(u.waiting > 0 || buildCurrent);
    b.dataset.rebuild = String(buildCurrent);
    b.textContent = buildCurrent ? (setup.installed ? "Rebuild" : "Build runner")
      : u.nightly && !u.nightlyDownloadReady ? "Nightly options" : u.rollBack ? "Roll back" : "Update now";
    b.disabled = off;
  });
  const pill = $("#updatePill");
  pill.hidden = !(u.waiting > 0);
  pill.textContent = u.rollBack ? "Roll back" : "Update";
  pill.disabled = off;
  $("#railVersion").classList.toggle("has-update", u.waiting > 0);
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
  toast(t) { toast(t); },
  confirm(c) { confirmBox(c); },
};

// ---- Toasts and the dialog ----
function toast(text) {
  // A message with no words would show as an empty pill: note where it came from instead.
  if (!String(text ?? "").trim()) { host?.postMessage({ cmd: "blankToast", args: { from: new Error().stack } }); return; }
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

// System → Create bug report: shows what goes in, then the window asks for a folder.
function buildBugReport() {
  const dialog = $("#bugDialog"), save = $("#bugSave");
  $("#bugReport").onclick = () => call("bugReportFiles").then(r => {
    $("#bugFiles").replaceChildren(...r.files.map(name => el("li", null, name)));
    save.disabled = false;
    dialog.showModal();
    $("#bugDescription").focus();
  }, e => toast(e.message));
  $("#bugCancel").onclick = () => dialog.close();
  save.onclick = () => {
    save.disabled = true;
    call("bugReportSave", { description: $("#bugDescription").value }).then(r => {
      handle(r);
      save.disabled = false;
      if (r && r.saved) { $("#bugDescription").value = ""; dialog.close(); }
    }, e => { save.disabled = false; toast(e.message); });
  };
}

// The release number on Stable, the commit count and commit on Nightly.
function showVersions(build) {
  if (!build) return;
  $("#heroVersion").textContent = (build.label || "Version unknown") + (info?.developer ? " · Developer" : "");
  $("#railVersion").textContent = build.rail;
  $("#aboutVersion").textContent = build.text;
  $$(".u-version").forEach(e => e.textContent = build.text);
}

// ---- Start ----
// A mistake while building the page goes to the window as startupFailed too, with
// its reason (logged in web-startup.log), instead of a 30-second wait for the simple window.
Promise.resolve().then(() => {
  buildHome();
  buildSettings();
  buildPreviewGraphics();
  buildQualityPresets();
  buildMods();
  buildBenchmark();
  buildSystem();
  show("home");
  return call("ready");
}).then(r => {
  info = r;
  values = r.values;
  state = r.state;
  info.showSpecialEdition = state.showSpecialEdition !== false;
  info.showBonusPack = state.showBonusPack !== false;
  applyDlcLabels(state);
  showVersions(state.build);
  refreshQualityPresets().catch(error => toast(error.message));
  // The launcher inside a checkout is the developer launcher (DeveloperLauncher.cs).
  $("#developerTools").hidden = !r.developer;
  if (r.developer) {
    document.title = $("#aboutTitle").textContent = "Omega VI Developer Launcher";
    $("#developerSource").textContent = [r.developer.checkout, r.developer.source].filter(Boolean).join(" · ");
  }
  refreshAll();
  filter();
  renderState();
  if (state.setup && (!state.setup.installed || !state.gameValid)) show("setup");
  requestAnimationFrame(() => {
    moveIndicator();
    host?.postMessage({ cmd: "rendered" });
  });
}).catch(e => {
  if (host) host.postMessage({ cmd: "startupFailed", args: { error: String((e && e.stack) || e) } });
  else { console.error(e); toast(e.message); }
});
window.addEventListener("resize", moveIndicator);

// ---- Outside the launcher (a browser, for working on the look): sample data ----
function mock(id, cmd, args) {
  const reply = result => setTimeout(() => receive({ id, ok: true, result }), 30);
  if (cmd === "ready") return reply({
    values: { Folder: "E:\\Games\\Dump", OMEGA_MENU_CONSOLE: "series-x", OMEGA_PANEL: "0" },
    state: { status: "Ready. Press F1 in game for the runner's menu.", canLaunch: true, gameValid: true, enabled: { trainer: true },
      sessions: [
        { id: "b", when: "27 Dec 2026, 20:10", minutes: 52, gameplay: 41.3, fps: 36.8, p99: 44.1, slowest: 27.4, exit: "Closed normally", runner: "V1160+2695e13", partial: false,
          tests: [{ name: "skip_sky_rays", rounds: 34, ms: -1.21, error: 0.18, off: 31.0, on: 32.2, verdict: "faster on" }, { name: "fast_trace", rounds: 9, ms: 0.12, error: 0.4, off: 31.1, on: 31.0, verdict: "not clear yet" }],
          settings: [{ name: "Console profile", value: "Series X" }, { name: "Ray tracing", value: "Hardware" }, { name: "Frame generation", value: "4x" }] },
        { id: "a", when: "26 Dec 2026, 18:02", minutes: 24, gameplay: 18.6, fps: 31.2, p99: 52.6, slowest: 22.9, exit: "Closed normally", runner: "V1152+39c5acd", partial: true,
          settings: [{ name: "Console profile", value: "Series X" }, { name: "Ray tracing", value: "Off" }, { name: "Frame generation", value: "4x" }] },
      ],
      checks: { list: [{ name: "Windows 10 2004 or newer, 64-bit", level: "ok", detail: "Windows 11 25H2 (build 26300)" }, { name: "Graphics driver", level: "warning", detail: "NVIDIA 560.94 · over eight months old", fix: "driver", fixLabel: "Get driver" }],
        required: 0, warnings: 1, summary: "Ready, with 1 thing worth a look", detail: "Graphics driver" },
      build: { label: "v1.3.1", rail: "v1.3.1", text: "v1.3.1" }, shaders: { canStart: true },
      saveBackups: { canRestore: true, entries: [
        { id: "20261227-190312-000-story", mode: "story", modeLabel: "Story", date: "27 Dec 2026, 19:03", save: "(Autosave) Welcome to Vice City", reason: "Before playing", size: "4.6 MB" },
        { id: "20261226-201500-000-sandbox", mode: "sandbox", modeLabel: "Sandbox", date: "26 Dec 2026, 20:15", save: "Building a Life", reason: "Manual", size: "1.2 MB" },
        { id: "20261225-184210-000-story", mode: "story", modeLabel: "Story", date: "25 Dec 2026, 18:42", save: null, reason: "Before restore", size: "4.4 MB" }] },
      trainer: { installed: true, on: true, canChange: true, text: "Press F4 in offline story mode." }, update: { text: "Up to date", hasRepo: true, waiting: 0 } } });
  if (cmd === "set") values[args.key] = args.value;
  if (cmd === "bugReportFiles") return reply({ files: ["report.txt", "settings.txt", "warmup.txt", "game-stderr.log", "description.txt (only if you write something below)"] });
  if (cmd === "bugReportSave") return reply({ saved: true, toast: "Preview only: nothing was saved." });

  if (cmd === "saveBackupRestore") {
    const b = state.saveBackups.entries.find(e => e.id === args.id);
    return reply({ confirm: { title: `Restore ${b.modeLabel} saves?`, text: `This puts back the ${b.modeLabel} saves from ${b.date}.`, yes: "Restore" } });
  }
  reply(null);
}
