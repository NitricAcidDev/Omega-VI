//! The sun's shadows in rooms, for every pixel.
//!
//! The title works out the sun's shadows over the picture for every pixel in the streets, and in
//! rooms for one pixel in two, a checkerboard, giving each to the pixel beside it too. Their soft
//! edges are a few samples a pixel, turned by a noise. In pairs they come through the upscaler as a
//! weave and a grain. Here the program for the streets is bound where the title binds the other:
//! both go over the same lists of tiles, and what the first reads the title sets for the second.
//!
//! That this runs well, and why: Kosko4578 (yotikz, commit 35cd6010), by way of Suspect Native 3.2.0,
//! which compared what the two read (GPL-3.0-or-later). Written anew here. Off by itself until the
//! two have been compared in the game: `OMEGA_SUN_ROOMS`, live switch `sun_rooms_whole`.

use std::sync::atomic::{AtomicUsize, Ordering::{Acquire, Relaxed, Release}};

use crate::object::This;

const BY_HALVES: &str = "be6ce5d849d51127";
const WHOLE: &str = "191ecaed66eea3b1";

static SWITCH: crate::playtest::Trial = crate::playtest::Trial::by_hand("sun_rooms_whole", "OMEGA_SUN_ROOMS", false);

struct Places {
    by_halves: AtomicUsize,
    whole: AtomicUsize,
}

static PLACES: Places = Places { by_halves: AtomicUsize::new(0), whole: AtomicUsize::new(0) };

impl Places {
    /// Whether the title pipeline `this` of the one compute program `hash` was taken: it must then
    /// never be destroyed.
    fn take(&self, hash: &str, this: usize) -> bool {
        let place = match hash {
            BY_HALVES => &self.by_halves,
            WHOLE => &self.whole,
            _ => return false,
        };
        place.compare_exchange(0, this, Release, Relaxed).is_ok()
    }

    #[inline(always)]
    fn is_by_halves(&self, this: usize) -> bool {
        this != 0 && self.by_halves.load(Relaxed) == this
    }

    fn whole(&self) -> Option<usize> {
        Some(self.whole.load(Acquire)).filter(|&this| this != 0)
    }
}

/// A title pipeline was made of `shaders`.
pub(super) fn made(this: This, shaders: &[std::sync::Arc<super::Shader>]) {
    if let [shader] = shaders
        && shader.stage == "compute"
        && PLACES.take(&shader.hash, this as usize)
    {
        // Bound from here on whatever the title does with it: kept for good.
        crate::object::add_ref(this);
    }
}

/// The pipeline to bind where the title binds `this`.
#[inline(always)]
pub(crate) fn bound(this: This) -> This {
    if PLACES.is_by_halves(this as usize) { instead(this) } else { this }
}

#[cold]
#[inline(never)]
fn instead(this: This) -> This {
    if !SWITCH.on() {
        return this;
    }
    match PLACES.whole().map(|whole| whole as This) {
        Some(whole) if super::host_pipeline(whole).is_some() => {
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| tracing::info!("the sun's shadows in rooms are for every pixel"));
            whole
        }
        _ => this,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_program_for_rooms_gives_way_and_the_first_objects_stay() {
        let places = Places { by_halves: AtomicUsize::new(0), whole: AtomicUsize::new(0) };
        assert!(!places.is_by_halves(0) && places.whole().is_none());
        assert!(!places.take("34fb51b8a0312e82", 0x10));
        assert!(places.take(BY_HALVES, 0x20) && places.take(WHOLE, 0x30));
        assert!(!places.take(BY_HALVES, 0x40) && !places.take(WHOLE, 0x50), "kept once");
        assert!(places.is_by_halves(0x20) && !places.is_by_halves(0x30) && !places.is_by_halves(0x40));
        assert_eq!(places.whole(), Some(0x30));
    }
}
