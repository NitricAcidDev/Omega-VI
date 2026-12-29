// Read a single play session. No third-party packages or access to settings.
const fs = require("node:fs");
const readline = require("node:readline");

function distribution(values) {
  if (!values.length) return null;
  const v = values.slice().sort((a, b) => a - b);
  const q = n => v[Math.floor((v.length - 1) * n)];
  return { n: v.length, p10: q(.1), median: q(.5), p90: q(.9), max: v.at(-1) };
}

async function measure(lines, start = "", end = "") {
  const play = [], light = [], hitches = [], waits = [], cards = [], memory = [];
  const slow = [], workers = new Map(), zones = new Map();
  const raw = { engaged: 0, fallback: 0, mended: 0, mismatch: 0, lastRefusalCounter: 0 };
  let matchedBytes = 0, first, last, workerConfig, unknown = 0;
  const fields = line => Object.fromEntries(
    Array.from(line.matchAll(/\b(\w+)=(-?\d+(?:\.\d+)?)(?=\s|$)/g), m => [m[1], Number(m[2])]));
  const add = (map, key, value) => map.set(key, (map.get(key) || 0) + value);
  for await (const line of lines) {
    const time = line.split(" ", 1)[0];
    if (!/^\d{4}-\d\d-\d\dT/.test(time)) continue;
    if ((start && time < start) || (end && time >= end)) continue;
    first ??= time;
    last = time;
    if (line.includes("LARP_RR_RAW_STAMP_VERDICT")) {
      if (line.includes("matched=false")) raw.mismatch++;
      else if (line.includes("raw=true")) { raw.engaged++; matchedBytes += Buffer.byteLength(line); }
      else raw.fallback++;
    } else if (line.includes("LARP_RR_RAW_SUMMARY")) {
      const f = line.match(/raw=(\d+) fallback=(\d+) mended=(\d+)/).slice(1).map(Number);
      raw.engaged += f[0]; raw.fallback += f[1]; raw.mended += f[2];
    } else if (line.includes("LARP_RR_RAW_REFUSED")) {
      raw.lastRefusalCounter = fields(line).n;
    } else if (line.includes("draws/frame; dropped per frame")) {
      const m = line.match(/([\d.]+) fps, ([\d.]+) ms\/frame \(([\d.]+) ms preparing: copies ([\d.]+) ms ([\d.]+) MB; .*?; ([\d.]+) ms copying back ([\d.]+) MB\), (\d+) draws\/frame; dropped per frame: ([\d.]+) without a host pipeline \((\d+) being made\), ([\d.]+) indirect/);
      if (!m) { unknown++; continue; }
      const [fps, ms, prep, copyMs, copyMB, backMs, backMB, draws, drops, backlog, indirect] = m.slice(1).map(Number);
      (draws >= 2000 ? play : light).push({fps, ms, prep, copyMs, copyMB, backMs, backMB, draws, drops, backlog, indirect});
    } else if (line.includes("hitch: frame interval")) {
      const h = fields(line);
      if (h.draws >= 2000) {
        hitches.push(h);
        const contenders = Object.entries(h).filter(([k]) => k.endsWith("_ms") && k !== "dt_ms");
        if (contenders.sort((a,b) => b[1]-a[1])[0]?.[0] === "thin_wait_ms") waits.push(h);
      }
    } else if (line.includes("card memory summary")) {
      memory.push({...fields(line), streamed: Number(line.match(/\bStreamed (\d+)/)?.[1])});
    } else if (line.includes("deferred lists: list calls")) {
      workerConfig = line.slice(line.indexOf("threads="));
    } else if (line.includes("deferred lists: last recording during submission")) {
      const row = fields(line);
      const chunks = line.match(/\btimeline=([0-9,;-]+)/)?.[1].split(";") || [];
      const active = new Map();
      for (const chunk of chunks) {
        const [offset, duration, , , tid, worker] = chunk.split(",").map(Number);
        const us = Math.max(0, duration + Math.min(offset, 0)) / 1000;
        if (us > 0) {
          const key = (worker ? "worker " : "inline ") + tid;
          add(active, key, us);
          add(workers, key, us);
        }
      }
      slow.push({time, slot: row.slot, translationUs: row.translate_overlap_us,
        queueUs: row.queue_overlap_us, unknownUs: row.unknown_us, droppedChunks: row.overflow_chunks,
        threadsUs: Object.fromEntries(active)});
    } else if (line.includes("the card's time by what ran (LARP_CARD_TIMES)")) {
      const m = line.match(/graphics queue ([\d.]+) ms.*compute queue ([\d.]+) ms.*?, ([\d.]+) marks not taken/);
      if (!m) { unknown++; continue; }
      cards.push({graphics: +m[1], compute: +m[2], missed: +m[3]});
      const rows = line.split("the longest stretch in ms): ")[1]?.split("; the draws of")[0] || "";
      for (const zone of rows.split("; ")) {
        const z = zone.match(/^(.+) ([\d.]+) \([\d.]+, [\d.]+\)$/);
        if (!z) continue;
        if (!zones.has(z[1])) zones.set(z[1], []);
        zones.get(z[1]).push(+z[2]);
      }
    }
  }
  const stats = (arr, names) => Object.fromEntries(names.map(k =>
    [k, distribution(arr.map(r => r[k]).filter(Number.isFinite))]));
  const minutes = play.length * 5 / 60;
  return {first, last, unparsedSummaries: unknown,
    gameplayProxy: stats(play, ["fps","ms","draws","prep","copyMs","copyMB","backMs","backMB","drops","backlog","indirect"]),
    windowsAt40: play.filter(w => w.fps >= 40).length,
    lowDrawIncludingMenus: stats(light, ["fps","ms"]),
    gameplayHitches: stats(hitches, ["dt_ms","thin_wait_ms","residency_ms","gpu_wait_ms","pso_wait_ms"]),
    approxHitchesPerMinute: minutes ? +(hitches.length/minutes).toFixed(2) : null,
    thinLargestComponent: waits.length, raw, matchedBytes,
    memory: stats(memory, ["card_mb","ram_mb","streamed","rt_slabs","rt_transient","compact_unread"]),
    budgetSamples: memory.reduce((n,r) => n + r.budget_samples, 0),
    minHeadroomMiB: memory.length ? Math.min(...memory.map(r => r.min_headroom_mb)) : null,
    workerConfig, slowRecordings: slow.length, translationUsByThread: Object.fromEntries(workers),
    longestTranslations: slow.sort((a,b) => b.translationUs-a.translationUs).slice(0,10),
    cardMs: stats(cards, ["graphics","compute","missed"]),
    reportedZonesMs: Object.fromEntries([...zones].map(([k,v]) => [k,distribution(v)]))};
}

module.exports = {measure};
if (require.main === module) {
  const [, , path, start, end] = process.argv;
  if (!path) throw Error("Usage: node scripts/Measure-PlayLog.js FILE [startUTC endUTC]");
  const input = fs.createReadStream(path, {encoding:"utf8"});
  measure(readline.createInterface({input, crlfDelay: Infinity}), start, end)
    .then(report => console.log(JSON.stringify(report, null, 2)))
    .catch(error => { console.error(error.message); process.exitCode = 1; });
}
