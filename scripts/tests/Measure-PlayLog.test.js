const assert = require("node:assert/strict");
const { measure } = require("../Measure-PlayLog.js");

(async () => {
  const summary = draws => "30.0 fps, 33.3 ms/frame (4.0 ms preparing: copies 1.0 ms 2.0 MB; 0.0 ms on the GPU; 0.1 ms copying back 0.2 MB), " +
    draws + " draws/frame; dropped per frame: 1 without a host pipeline (2 being made), 3 indirect executions";
  const log = [
    summary(1), summary(2000),
    "hitch: frame interval exceeded threshold dt_ms=72 draws=2500 thin_wait_ms=31 gpu_wait_ms=4",
    "deferred lists: last recording during submission (start_ns,duration_ns,calls,close,tid,worker,whole_chunk_cycles) slot=7 translate_overlap_us=3 queue_overlap_us=9 timeline=-3000,1000,1,0,42,1,-;-1000,3000,1,0,23,1,7;2000,1000,1,1,2,0,-",
    "the card's time by what ran (LARP_CARD_TIMES), per frame over 60 frames: graphics queue 3.00 ms in 2 kinds, compute queue 1.00 ms in 1 kinds, 0.0 marks not taken (list full); the heaviest as ms a frame (stretches a frame, the longest stretch in ms): between lists: a submission not yet sent 0.300 (1.0, 0.400); layer: RR guide conversion 0.200 (1.0, 0.250); the draws of all pipelines",
    "LARP_RR_RAW_STAMP_VERDICT matched=true raw=false",
    "LARP_RR_RAW_STAMP_VERDICT matched=false raw=false",
    "LARP_RR_RAW_SUMMARY raw=900 fallback=3 mended=2 untraced=0 why=\"no copy: 3\"",
  ].map((l,i) => "2026-12-27T00:00:0"+i+".000000Z  INFO test: "+l);
  const r = await measure(log);
  assert.equal(r.gameplayProxy.fps.n, 1);
  assert.equal(r.gameplayProxy.backlog.max, 2);
  assert.equal(r.lowDrawIncludingMenus.fps.n, 1);
  assert.equal(r.thinLargestComponent, 1);
  assert.deepEqual(r.translationUsByThread, {"worker 23": 2, "inline 2": 1});
  assert.equal(r.longestTranslations[0].slot, 7);
  assert.equal(r.cardMs.graphics.median, 3);
  assert.equal(r.reportedZonesMs["between lists: a submission not yet sent"].median, .3);
  assert.equal(r.reportedZonesMs["layer: RR guide conversion"].median, .2);
  assert.equal(r.raw.fallback, 4);
  assert.equal(r.raw.mended, 2);
  assert.equal(r.raw.mismatch, 1);
  assert.equal((await measure(log, "2026-12-27T00:00:01", "2026-12-27T00:00:02")).lowDrawIncludingMenus.fps, null);
  console.log("Play log parser checks passed");
})();
