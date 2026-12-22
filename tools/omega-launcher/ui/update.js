// The update window (UpdateWindow.cs). The host sends {event: "state", data}
// with where the update is, and {event: "log", data: [lines]} as the script
// prints; "\f" in the lines starts the log again (a retry). The page sends
// {cmd} back: ready, retry, open, openLog, cancel.
"use strict";
const host = window.chrome && window.chrome.webview;
const $ = id => document.getElementById(id);
const send = cmd => host && host.postMessage({ cmd });
const CHECK = '<path d="m5 12.5 4.5 4.5L19 7.5"/>';
const CROSS = '<path d="M7 7l10 10M17 7 7 17"/>';
const MAX_LINES = 4000;

let state = null;
let clockBase = 0, clockAt = 0, stepBase = 0, running = true;
let countdown = null;
let logOpen = false, logOpenedByFailure = false;
// How long the detail line has said the same thing: one big crate compiles for minutes.
let detailText = "", detailSince = 0;

function fmt(ms) {
  const s = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(s / 3600), m = Math.floor(s / 60) % 60, r = s % 60;
  return (h ? h + ":" + String(m).padStart(2, "0") : m) + ":" + String(r).padStart(2, "0");
}

function overall(s) {
  if (s.status === "ok") return 1;
  let f = 0;
  s.steps.forEach((step, i) => {
    if (i < s.step - 1) f += step.weight;
    else if (i === s.step - 1) f += step.weight * s.part;
  });
  return Math.min(1, f);
}

function renderSteps(s) {
  const list = $("steps");
  if (list.children.length !== s.steps.length) {
    list.innerHTML = "";
    for (const step of s.steps) {
      const li = document.createElement("li");
      li.className = "u-step";
      li.innerHTML = '<span class="dot"><svg viewBox="0 0 24 24"></svg></span><span class="name"></span><span class="meta"></span>';
      li.querySelector(".name").textContent = step.name;
      list.appendChild(li);
    }
  }
  s.steps.forEach((step, i) => {
    const li = list.children[i];
    const n = i + 1;
    let cls = "pending", meta = "";
    if (s.status === "ok" || n < s.step || (n === s.step && step.ms > 0 && s.status !== "failed")) {
      cls = "done";
      meta = [(step.note || "").replace(" -> ", " → "), step.ms ? fmt(step.ms) : ""].filter(Boolean).join(" · ");
    } else if (n === s.step) {
      cls = s.status === "failed" ? "failed" : "active";
      meta = s.status === "failed" ? "Stopped" : Math.round(s.part * 100) + "%";
    }
    if (li.dataset.state !== cls) {
      li.className = "u-step " + cls;
      li.dataset.state = cls;
      li.querySelector("svg").innerHTML = cls === "failed" ? CROSS : CHECK;
    }
    li.querySelector(".meta").textContent = meta;
  });
}

function render(s) {
  const was = state && state.status;
  state = s;
  document.body.dataset.status = s.status;
  running = s.status === "running";
  clockBase = s.elapsedMs; stepBase = s.stepElapsedMs; clockAt = performance.now();
  const f = overall(s);
  $("bar").firstElementChild.style.transform = `scaleX(${f})`;
  $("pct").textContent = Math.floor(f * 100) + "%";
  const n = Math.max(1, Math.min(s.steps.length, s.step || 1));
  const current = s.steps[n - 1];
  $("kicker").textContent = s.status === "ok" ? "Done" : `Step ${n} of ${s.steps.length}`;
  $("stepName").textContent = s.status === "ok" ? "Everything is up to date" : current.name;
  const detail = s.status === "ok" ? "The runner and the launcher were rebuilt and installed."
    : s.status === "failed" ? "Stopped at this step." : s.detail || "";
  if (detail !== detailText) { detailText = detail; detailSince = performance.now(); }
  renderSteps(s);

  const banner = $("banner");
  if (s.status === "ok") {
    $("title").textContent = "Omega VI is up to date";
    $("subtitle").textContent = s.version ? [s.versionLabel || `v${s.version}`, s.commit].filter(Boolean).join(" · ") + (s.from && s.from !== s.commit ? `, updated from ${s.from}` : ", rebuilt") : "Rebuilt and installed.";
    banner.hidden = false;
    banner.querySelector("svg").innerHTML = CHECK;
    $("bannerTitle").textContent = "Update complete";
    $("bannerText").textContent = "If the shaders changed, the first start prepares them again.";
  } else if (s.status === "failed") {
    $("title").textContent = "The update did not finish";
    $("subtitle").textContent = "Nothing was lost: the launcher still opens as it was.";
    banner.hidden = false;
    banner.querySelector("svg").innerHTML = '<circle cx="12" cy="12" r="9"/><path d="M12 7.5v5.5M12 16.5v.5"/>';
    $("bannerTitle").textContent = s.message || "The update failed.";
    $("bannerText").textContent = "Retry runs the update again from the start. The full log is in " + s.log;
  } else {
    $("title").textContent = "Updating Omega VI";
    $("subtitle").textContent = "Downloading and rebuilding the runner and the launcher.";
    banner.hidden = true;
  }

  $("cancel").hidden = !running;
  $("retry").hidden = $("openOld").hidden = s.status !== "failed";
  $("openNew").hidden = s.status !== "ok";
  $("openLog").hidden = running;
  if (running) $("footNote").textContent = "The launcher reopens when the update is done. You can keep using the PC meanwhile.";
  else if (s.status === "failed") $("footNote").textContent = "";

  if (s.status === "failed" && was !== "failed" && !logOpen) { setLog(true); logOpenedByFailure = true; }
  if (s.status === "running" && was && was !== "running" && logOpenedByFailure) { setLog(false); logOpenedByFailure = false; }
  if (s.status === "ok" && was !== "ok") startCountdown();
  if (s.status !== "ok") stopCountdown();
  tick();
}

function startCountdown() {
  let left = 5;
  const show = () => { $("openNew").textContent = `Open the launcher (${left})`; $("footNote").textContent = "Opening the launcher by itself in a moment."; };
  show();
  countdown = setInterval(() => {
    left--;
    if (left <= 0) { stopCountdown(); send("open"); return; }
    show();
  }, 1000);
}
function stopCountdown() {
  if (countdown) { clearInterval(countdown); countdown = null; }
  $("openNew").textContent = "Open the launcher";
}

function tick() {
  if (!state) return;
  const now = running ? performance.now() - clockAt : 0;
  $("elapsed").textContent = fmt(clockBase + now);
  const still = running ? performance.now() - detailSince : 0;
  $("detail").textContent = detailText + (still >= 20000 ? " · " + fmt(still) : "");
}
setInterval(tick, 500);

// ---- Log ----
function lineClass(t) {
  if (/^\s*(error|FAILED|fatal)\b|^error\[|exception/i.test(t)) return "err";
  if (/^\s*warning\b/i.test(t)) return "warn";
  if (/^---- /.test(t)) return "head";
  return "";
}

function addLog(lines) {
  const box = $("log");
  const atEnd = box.scrollHeight - box.scrollTop - box.clientHeight < 24;
  const frag = document.createDocumentFragment();
  let last = null;
  for (const raw of lines) {
    if (raw === "\f") { box.textContent = ""; frag.textContent = ""; $("logLast").textContent = ""; continue; }
    const t = raw.replace(/\x1b\[[0-9;]*m/g, "");
    const cls = lineClass(t);
    const node = cls ? Object.assign(document.createElement("span"), { className: cls, textContent: t + "\n" }) : document.createTextNode(t + "\n");
    frag.appendChild(node);
    if (t.trim()) last = t.trim();
  }
  box.appendChild(frag);
  while (box.childNodes.length > MAX_LINES) box.removeChild(box.firstChild);
  if (last) $("logLast").textContent = last;
  if (atEnd || !logOpen) box.scrollTop = box.scrollHeight;
}

function setLog(open) {
  logOpen = open;
  $("logCard").classList.toggle("open", open);
  document.body.classList.toggle("log-open", open);
  $("log").hidden = !open;
  $("logToggle").setAttribute("aria-expanded", String(open));
  if (open) $("log").scrollTop = $("log").scrollHeight;
}

$("logToggle").addEventListener("click", () => { setLog(!logOpen); logOpenedByFailure = false; });
$("retry").addEventListener("click", () => send("retry"));
$("openOld").addEventListener("click", () => send("open"));
$("openNew").addEventListener("click", () => { stopCountdown(); send("open"); });
$("openLog").addEventListener("click", () => send("openLog"));
$("cancel").addEventListener("click", () => send("cancel"));

if (host) {
  host.addEventListener("message", e => {
    const m = e.data;
    if (!m || !m.event) return;
    if (m.event === "state") render(m.data);
    else if (m.event === "log") addLog(m.data);
  });
}
send("ready");
