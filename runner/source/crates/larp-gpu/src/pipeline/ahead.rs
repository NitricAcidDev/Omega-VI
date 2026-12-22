//! Omega: host pipelines that shader preparation makes ahead of the game.
//!
//! Preparation (`larp prepare-shaders`) translated every shader and checked
//! each with a stand-in partner. None of those is a pipeline the game asks
//! for, so its first launch still compiled every one of its own. Two groups
//! can be made for real, and their blobs kept as the game keeps them
//! (`super::blobs`):
//!
//! - Every compute pipeline: its description is its shader alone. They are
//!   the slowest to compile, and the title waits for all of them.
//! - The graphics pipelines the start waits for (`super::make::needed_of`),
//!   once a run has written down the title's creations (`super::created`).
//!   An update that changes translations is then compiled here, not at the
//!   next launch. Before the first run nothing says how the title describes
//!   them, and that run makes them itself.
//!
//! The warm manifest (`super::manifest`) is left alone: the game's launch
//! checks its settings and fills it. `OMEGA_PREPARE_PIPELINES=0` goes back to
//! the checks alone.

use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use super::host::{GraphicsState, HostPipeline};
use super::{Shader, blobs, created, make};

/// How long the last blobs get to reach the disk.
const WRITING: Duration = Duration::from_secs(120);

fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let off = std::env::var("OMEGA_PREPARE_PIPELINES")
            .is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false"));
        !off && !crate::shader_cache::offline_warp() && blobs::dir().is_some()
    })
}

/// Makes the title's pipeline of the compute shader in `container` and keeps
/// its blob. `None` if that is switched off.
pub fn prepare_compute(container: &[u8]) -> Option<bool> {
    if !enabled() {
        return None;
    }
    blobs::waits_for_room();
    let shader = super::shader("compute", container);
    let shaders = [shader];
    if super::skipped_shader(&shaders).is_some() {
        return None;
    }
    Some(HostPipeline::new(&shaders, None, false).is_some())
}

/// What [`prepare_known`] did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Prepared {
    /// Pipelines and quad mask variants the start would wait for.
    pub total: usize,
    pub made: usize,
    pub on_disk: usize,
    pub failed: usize,
    /// Blobs that did not reach the disk in time.
    pub unwritten: u64,
}

struct Job {
    shaders: Vec<Arc<Shader>>,
    graphics: Arc<GraphicsState>,
    quad: bool,
}

// SAFETY: as `make::Pending`: the state is only read after it was built.
unsafe impl Send for Job {}
// SAFETY: as above.
unsafe impl Sync for Job {}

fn jobs() -> Vec<Job> {
    let (drawn, quads) = (created::drawn(), created::quads());
    let wanted: Vec<_> = created::list()
        .into_iter()
        .filter(|record| !record.computes())
        .filter_map(|record| match make::needed_of(&record.key(), &drawn, &quads) {
            (false, _) => None,
            (true, quad) => Some((record, quad)),
        })
        .collect();
    let mut containers = {
        let hashes: HashSet<&str> =
            wanted.iter().flat_map(|(record, _)| record.shaders.iter().map(|(_, hash)| hash.as_str())).collect();
        created::selected_containers(&hashes)
    };
    let mut jobs = Vec::with_capacity(wanted.len());
    for (record, quad) in wanted {
        let shaders: Option<Vec<_>> = record
            .shaders
            .iter()
            .map(|(stage, hash)| containers.get_mut(hash).map(|stored| stored.resolve(stage)))
            .collect();
        let (Some(shaders), Some(graphics)) = (shaders, record.graphics()) else { continue };
        if super::skipped_shader(&shaders).is_some() || shaders.iter().any(|s| make::left_out_on_amd(&s.hash)) {
            continue;
        }
        if quad {
            jobs.push(Job { shaders: shaders.clone(), graphics: graphics.clone(), quad });
        }
        jobs.push(Job { shaders, graphics, quad: false });
    }
    jobs
}

/// Makes the graphics pipelines the start waits for, on up to `threads`
/// threads, and returns once their blobs are written. `None` if that is
/// switched off or no run has written down the title's creations yet.
/// `report` gets how many of them are done.
pub fn prepare_known(threads: usize, report: impl Fn(usize, usize) + Sync) -> Option<Prepared> {
    if !enabled() {
        return None;
    }
    let jobs = jobs();
    if jobs.is_empty() {
        // The compute ones may still be on their way to the disk.
        blobs::flush(WRITING);
        return None;
    }
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Prepared { total: jobs.len(), ..Prepared::default() });
    report(0, jobs.len());
    std::thread::scope(|scope| {
        for worker in 0..threads.clamp(1, jobs.len()) {
            let (jobs, next, done, report) = (&jobs, &next, &done, &report);
            let work = move || {
                blobs::waits_for_room();
                loop {
                    // The game's workers hold back when memory runs low; the
                    // first one always goes on.
                    while worker >= super::compile_budget(threads).0.max(1) {
                        if next.load(Ordering::Relaxed) >= jobs.len() {
                            return;
                        }
                        std::thread::sleep(Duration::from_millis(250));
                    }
                    let Some(job) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) else { return };
                    let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        blobs::unless_on_disk(true, || {
                            HostPipeline::new(&job.shaders, Some(&job.graphics), job.quad).is_some()
                        })
                    }));
                    // Leave nothing of an interrupted one to the next.
                    if made.is_err() {
                        let _ = blobs::unless_on_disk(false, || ());
                    }
                    let mut so_far = done.lock().unwrap_or_else(|e| e.into_inner());
                    match made {
                        Ok((_, true)) => so_far.on_disk += 1,
                        Ok((true, _)) => so_far.made += 1,
                        Ok((false, _)) | Err(_) => so_far.failed += 1,
                    }
                    let count = so_far.on_disk + so_far.made + so_far.failed;
                    // Under the lock, so that the count never goes back.
                    if count.is_multiple_of(32) || count == so_far.total {
                        report(count, so_far.total);
                    }
                }
            };
            if let Err(error) = super::worker_builder().name(format!("larp-prepare-{worker}")).spawn_scoped(scope, work) {
                tracing::warn!(%error, worker, "pipelines ahead: a worker did not start");
            }
        }
    });
    let mut prepared = done.into_inner().unwrap_or_else(|e| e.into_inner());
    prepared.unwritten = blobs::flush(WRITING);
    Some(prepared)
}
