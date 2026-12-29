//! How far spilt liquids on the ground stay visible.
//!
//! Petrol poured on the ground is a trail: a chain of points, drawn as a ribbon onto what is under
//! it. The game hides each point by its distance from the camera, from 48 m on and wholly at 60 m
//! (a table by kind of trail; the console has the same numbers, and the picture's size is not in
//! them). A trail with no visible point left is deleted, so one that was walked away from does not
//! come back. The puddles it starts with are decals, with the same 60 m in another table.
//!
//! Here the distance of liquids is longer, [`METRES`]. Other trails (tyres, scrapes, dragged feet)
//! and other decals keep theirs. The game's own pools, and its deleting of the oldest trails when
//! they are four fifths full, are left alone. Fire goes by the points, not by what is seen.
//!
//! The game writes a record for every ribbon it draws into a buffer for [`RING`] of them without
//! looking at its end. Trails seen from farther away are more ribbons, so near the end the game's
//! own distance is put back ([`far`]). `OMEGA_LONG_FUEL_TRAILS=0` leaves everything as it was; a
//! number from 60 to 400 is the distance in metres.

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use super::WATCHDOG_BUILD as BUILD;

/// Where a trail is about a pixel wide in a picture of 720 lines.
const METRES: f32 = 200.0;
/// The game's own distance for liquids, in both tables.
const SHIPPED: f32 = 60.0;

/// The kinds of trail, 32 bytes each: kind, scale, lift, scale, 50 m, hide at, remove at, surfaces.
/// The first is liquids.
const TRAIL_KIND: usize = 0x06b1_7b50;
const HIDE_AT: usize = 0x14;
/// A liquid's row up to the distance, with it.
const TRAIL_ROW: [u8; 24] = [
    0, 0, 0, 0, 0x9a, 0x99, 0x99, 0x3e, 0xa6, 0x9b, 0x44, 0x3d, 0x9a, 0x99, 0x99, 0x3e, 0, 0, 0x48,
    0x42, 0, 0, 0x70, 0x42,
];
/// The kinds of decal, 32 bytes each: scale, lift, scale, 50 m, hide at, remove at. 14 and 15 are
/// puddles of a liquid.
const DECAL_KINDS: usize = 0x0652_0350;
const PUDDLES: [usize; 2] = [14, 15];
const DECAL_HIDE_AT: usize = 0x10;
/// The 50 m, the distance and the 1000 m of a puddle's row.
const DECAL_ROW: [u8; 12] = [0, 0, 0x48, 0x42, 0, 0, 0x70, 0x42, 0, 0, 0x7a, 0x44];

/// Makes the frame's list of trail points and ribbons: no arguments, no result.
const PREPARE: usize = 0x0338_d020;
const PREPARE_ENTRY: [u8; 12] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53,
];

/// Ribbons drawn by the last frame.
const DRAWN: usize = 0x0983_3c0c;
/// Trails: count, then their pointers.
const TRAILS: usize = 0x0980_fab4;
const TRAIL_LIST: usize = 0x0980_fab8;
/// Free places of three pools: points, pieces on a moving thing, and pieces on their way.
const FREE_POINTS: usize = 0x0983_3b84;
const FREE_PIECES: usize = 0x0983_3ba4;
const FREE_JOBS: usize = 0x0983_3b34;
/// Decals in the world, and their vertices.
const DECALS: usize = 0x0a22_6be4;
const VERTICES: usize = 0x0a21_b794;

const RING: u32 = 1024;
const MOST_TRAILS: u32 = 1024;
const MOST_POINTS: u32 = 8192;
const MOST_DECALS: u32 = 2500;
const MOST_VERTICES: u32 = 716_800;

/// Fields of a trail and of its points.
const TRAIL_LIQUID: usize = 0x70;
const TRAIL_KIND_AT: usize = 0x68;
const FIRST_POINT: usize = 0x2a8;
const NEXT_POINT: usize = 0x10;
const POINT_POSITION: usize = 0x70;
const POINT_ALPHA: usize = 0x8f;

const LOOK_EVERY: Duration = Duration::from_secs(2);
const SAY_EVERY: Duration = Duration::from_secs(30);

struct Place {
    base: usize,
    metres: f32,
}

static PLACE: OnceLock<Place> = OnceLock::new();
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static SEEN: Mutex<Option<Window>> = Mutex::new(None);

/// The switch: none for off, else the distance.
fn metres(value: Option<&str>) -> Option<f32> {
    match value.map(str::trim) {
        Some("0" | "off" | "false" | "no") => None,
        Some(v) => Some(
            v.parse::<f32>()
                .ok()
                .filter(|m| (SHIPPED..=400.0).contains(m))
                .unwrap_or(METRES),
        ),
        None => Some(METRES),
    }
}

/// Whether the longer distance holds, after a frame that drew `drawn` ribbons: not from three
/// quarters of the ring on, and again from half of it down. At most 64 pieces come in a frame.
fn far(was: bool, drawn: u32) -> bool {
    if was {
        drawn < RING / 4 * 3
    } else {
        drawn < RING / 2
    }
}

/// Whether `used` of `most` is where the game deletes the oldest (it does so above four fifths,
/// before this looks, so a full pool is seen just below).
fn recycles(used: u32, most: u32) -> bool {
    u64::from(used) * 100 >= u64::from(most) * 79
}

/// What was seen since the last line.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Tally {
    frames: u32,
    /// Most at once.
    trails: u32,
    points: u32,
    drawn: u32,
    decals: u32,
    vertices: u32,
    /// Frames at the point where the oldest are deleted.
    trails_recycled: u32,
    decals_recycled: u32,
    /// Frames with a pool empty: something new was not made.
    dropped: u32,
    /// Frames with the game's own distance because the ring was filling up.
    short: u32,
    /// Most liquid points at once: seen beyond the game's distance, and hidden beyond ours.
    kept: u32,
    hidden: u32,
    farthest: f32,
    liquid: u32,
}

impl Tally {
    fn pools(&mut self, trails: u32, free: [u32; 3], drawn: u32, decals: u32, vertices: u32) {
        let points = MOST_POINTS.saturating_sub(free[0]);
        self.frames += 1;
        self.trails = self.trails.max(trails);
        self.points = self.points.max(points);
        self.drawn = self.drawn.max(drawn);
        self.decals = self.decals.max(decals);
        self.vertices = self.vertices.max(vertices);
        self.trails_recycled +=
            u32::from(recycles(trails, MOST_TRAILS) || recycles(points, MOST_POINTS));
        self.decals_recycled +=
            u32::from(recycles(decals, MOST_DECALS) || recycles(vertices, MOST_VERTICES));
        self.dropped +=
            u32::from(free.contains(&0) || trails >= MOST_TRAILS || decals >= MOST_DECALS);
    }

    fn worth_saying(&self) -> bool {
        self.kept
            + self.hidden
            + self.trails_recycled
            + self.decals_recycled
            + self.dropped
            + self.short
            > 0
    }
}

struct Window {
    since: Instant,
    looked: Instant,
    far: bool,
    tally: Tally,
}

/// One look at the liquid points.
#[derive(Default)]
struct Look {
    kept: u32,
    hidden: u32,
    farthest: f32,
    liquid: u32,
}

impl Look {
    fn point(&mut self, distance: f32, alpha: u8, metres: f32, liquid: u32) {
        if distance >= metres {
            self.hidden += 1;
        } else if distance >= SHIPPED && alpha != 0 {
            self.kept += 1;
            if distance > self.farthest {
                (self.farthest, self.liquid) = (distance, liquid);
            }
        }
    }
}

/// Goes through the trails as the game's own function is about to.
///
/// # Safety
/// `base` is the known title's image; called where the title itself reads the lists.
unsafe fn look(base: usize, eye: [f32; 3], metres: f32) -> Look {
    let mut seen = Look::default();
    let mut left = MOST_POINTS;
    // SAFETY: by contract; the pointers are the title's own live ones, the walk is bounded.
    unsafe {
        let count = ((base + TRAILS) as *const u32)
            .read_volatile()
            .min(MOST_TRAILS) as usize;
        for i in 0..count {
            let trail = ((base + TRAIL_LIST + 8 * i) as *const usize).read_volatile();
            if trail == 0 || ((trail + TRAIL_KIND_AT) as *const usize).read() != base + TRAIL_KIND {
                continue;
            }
            let liquid = ((trail + TRAIL_LIQUID) as *const u32).read();
            let mut point = ((trail + FIRST_POINT) as *const usize).read();
            while point != 0 && left > 0 {
                let at = ((point + POINT_POSITION) as *const [f32; 3]).read();
                let distance = at
                    .iter()
                    .zip(eye)
                    .map(|(a, b)| (a - b) * (a - b))
                    .sum::<f32>()
                    .sqrt();
                seen.point(
                    distance,
                    ((point + POINT_ALPHA) as *const u8).read(),
                    metres,
                    liquid,
                );
                point = ((point + NEXT_POINT) as *const usize).read();
                left -= 1;
            }
        }
    }
    seen
}

fn frame(p: &Place) {
    // SAFETY: the exact build's mapped, aligned globals.
    let word = |at: usize| unsafe { ((p.base + at) as *const u32).read_volatile() };
    let now = Instant::now();
    let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    let w = seen.get_or_insert_with(|| Window {
        since: now,
        looked: now,
        far: true,
        tally: Tally::default(),
    });
    let drawn = word(DRAWN);
    let is = far(w.far, drawn);
    if is != w.far {
        tracing::info!(
            drawn,
            far = is,
            "fuel trails: the game's buffer of ribbons decides the distance"
        );
    }
    w.far = is;
    let metres = if is { p.metres } else { SHIPPED };
    // SAFETY: a float of the title's writable data, read by the function called next on this thread.
    unsafe { &*((p.base + TRAIL_KIND + HIDE_AT) as *const AtomicU32) }
        .store(metres.to_bits(), Ordering::Relaxed);
    let free = [word(FREE_POINTS), word(FREE_PIECES), word(FREE_JOBS)];
    w.tally
        .pools(word(TRAILS), free, drawn, word(DECALS), word(VERTICES));
    w.tally.short += u32::from(!is);
    if now - w.looked >= LOOK_EVERY {
        w.looked = now;
        if let Some(camera) = super::camera() {
            let [x, y, z, ..] = camera.matrix[3];
            // SAFETY: the known title, in the call that reads these lists.
            let l = unsafe { look(p.base, [x, y, z], metres) };
            let t = &mut w.tally;
            t.kept = t.kept.max(l.kept);
            t.hidden = t.hidden.max(l.hidden);
            if l.farthest > t.farthest {
                (t.farthest, t.liquid) = (l.farthest, l.liquid);
            }
        }
    }
    if now - w.since < SAY_EVERY {
        return;
    }
    let t = std::mem::take(&mut w.tally);
    w.since = now;
    drop(seen);
    if t.worth_saying() {
        tracing::info!(
            frames = t.frames,
            kept_beyond_60m = t.kept,
            hidden = t.hidden,
            farthest_m = t.farthest.round(),
            liquid = format_args!("{:#010x}", t.liquid),
            trails = t.trails,
            points = t.points,
            ribbons = t.drawn,
            decals = t.decals,
            vertices = t.vertices,
            trails_recycled = t.trails_recycled,
            decals_recycled = t.decals_recycled,
            dropped = t.dropped,
            short = t.short,
            "fuel trails"
        );
    }
}

extern "system" fn prepare() {
    if let Some(p) = PLACE.get() {
        frame(p);
    }
    // SAFETY: set by the detour before any title code runs: the function as it was.
    let original: extern "system" fn() =
        unsafe { std::mem::transmute(ORIGINAL.load(Ordering::Acquire)) };
    original();
}

/// The bytes of a puddle's row with `metres` for the distance.
fn puddle_row(metres: f32) -> [u8; 12] {
    let mut row = DECAL_ROW;
    row[4..8].copy_from_slice(&metres.to_le_bytes());
    row
}

/// Lengthens the distance of liquids in the image at `base`, if it is the build we know. Call
/// before the title runs.
pub(super) fn install(hash: &str, base: usize) {
    let Some(metres) = metres(std::env::var("OMEGA_LONG_FUEL_TRAILS").ok().as_deref()) else {
        tracing::info!("fuel trails: off, the game hides them at 60 m");
        return;
    };
    if hash != BUILD {
        tracing::warn!("fuel trails: not known for this build");
        return;
    }
    // SAFETY: this exact image, by its hash; none of its threads runs yet.
    if unsafe { ((base + TRAIL_KIND) as *const [u8; 24]).read() } != TRAIL_ROW {
        tracing::warn!("fuel trails: unrecognized table, left as it is");
        return;
    }
    let _ = PLACE.set(Place { base, metres });
    // SAFETY: as above; the entry is compared, holds whole instructions and nothing RIP-relative,
    // and the hook has the function's signature.
    if let Err(e) = unsafe {
        larp_loader::detour(
            base + PREPARE,
            &PREPARE_ENTRY,
            &[],
            prepare as *const () as usize,
            &ORIGINAL,
        )
    } {
        tracing::warn!("fuel trails: unchanged: {e}");
        return;
    }
    let row = puddle_row(metres);
    for kind in PUDDLES {
        let at = base + DECAL_KINDS + kind * 32 + DECAL_HIDE_AT - 4;
        // SAFETY: a row of the title's constant table, compared before it is written.
        if let Err(e) = unsafe { larp_loader::patch(at, &DECAL_ROW, &row) } {
            tracing::warn!(kind, "fuel trails: puddles keep the game's distance: {e}");
        }
    }
    tracing::info!(metres, "fuel trails: installed");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_distance_of_a_row_changes() {
        let row = puddle_row(200.0);
        let floats = |b: &[u8]| {
            b.chunks(4)
                .map(|f| f32::from_le_bytes(f.try_into().unwrap()))
                .collect::<Vec<_>>()
        };
        assert_eq!(floats(&DECAL_ROW), [50.0, SHIPPED, 1000.0]);
        assert_eq!(floats(&row), [50.0, 200.0, 1000.0]);
        assert_eq!(puddle_row(SHIPPED), DECAL_ROW);
        assert_eq!(floats(&TRAIL_ROW[HIDE_AT..HIDE_AT + 4]), [SHIPPED]);
        assert_eq!(TRAIL_ROW[0], 0, "liquids are the first kind");
        // The two rows patched, and nothing beside them.
        assert_eq!(
            PUDDLES.map(|k| DECAL_KINDS + k * 32 + DECAL_HIDE_AT),
            [0x0652_0520, 0x0652_0540]
        );
    }

    #[test]
    fn the_switch() {
        assert_eq!(metres(None), Some(METRES));
        assert_eq!(metres(Some("0")), None);
        assert_eq!(metres(Some(" off ")), None);
        assert_eq!(metres(Some("1")), Some(METRES));
        assert_eq!(metres(Some("120")), Some(120.0));
        assert_eq!(metres(Some("5000")), Some(METRES));
        assert_eq!(metres(Some("NaN")), Some(METRES));
    }

    #[test]
    fn the_ribbon_buffer_cannot_fill_up_from_the_distance() {
        assert!(far(true, 0) && far(true, 767));
        assert!(!far(true, 768));
        assert!(!far(false, 600), "not back and forth");
        assert!(far(false, 511));
    }

    #[test]
    fn a_line_only_when_there_is_something_to_say() {
        let mut t = Tally::default();
        t.pools(3, [8000, 2048, 64], 3, 900, 100_000);
        assert_eq!((t.points, t.worth_saying()), (192, false));
        t.pools(3, [8000, 2048, 64], 3, 2000, 100_000);
        assert_eq!((t.decals_recycled, t.trails_recycled, t.dropped), (1, 0, 0));
        t.pools(819, [8000, 2048, 0], 3, 900, 100_000);
        assert_eq!((t.trails_recycled, t.dropped, t.frames), (1, 1, 3));
        assert!(t.worth_saying());
    }

    #[test]
    fn points_are_counted_by_distance() {
        let mut l = Look::default();
        for (distance, alpha) in [
            (10.0, 255),
            (59.0, 255),
            (100.0, 0),
            (100.0, 9),
            (150.0, 255),
            (250.0, 0),
        ] {
            l.point(distance, alpha, 200.0, 7);
        }
        assert_eq!((l.kept, l.hidden, l.farthest, l.liquid), (2, 1, 150.0, 7));
    }
}
