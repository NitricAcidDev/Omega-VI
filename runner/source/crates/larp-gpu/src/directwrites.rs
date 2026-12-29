//! What the title's processor side makes for each frame, written straight into the card's memory.
//!
//! On the console both sides share one memory. Here the bytes the title writes for a frame (the
//! constants, instances and records of its graphics heap, and the buffer objects it closes) went
//! over in two steps: the processor put them into upload memory, and the card copied them from
//! there into its own. On native NVIDIA the copy queue and the graphics queue are one hardware
//! queue, so the card draws nothing during its part. In a session of 29 December that was 55 to 70 MB
//! a frame, and the card stood 3.6 to 4.2 ms a frame behind it: about 17 GB a second, what the bus
//! carries.
//!
//! Where the processor can write the card's memory (a large BAR), the bytes go there directly,
//! while the card works on the frame before. When that is safe is decided as before by
//! `crate::heapfeed` (`LARP_HEAP_DIRECT`) and `crate::shadow` (`LARP_OBJECT_DIRECT`); a write that
//! is not safe yet takes the copy. Where one of the two is set, it decides for its part.
//!
//! `OMEGA_DIRECT_WRITES=0` goes back to copies alone. The switch `direct_writes`
//! ([`crate::playtest`]) measures the difference in play: off, every write takes the copy again,
//! into the same memory.

use crate::playtest::Trial;

static NOW: Trial = Trial::live("direct_writes", "OMEGA_DIRECT_WRITES", true);

/// Whether the buffers are made in memory the processor maps, where nothing else says so: on the
/// hosts whose copies hold up the graphics queue. Tests ask for it by the variables above.
pub(crate) fn wanted() -> bool {
    !cfg!(test) && !crate::vendor::policy().copy_queue_parallel && crate::enabled_by_default("OMEGA_DIRECT_WRITES")
}

/// Whether a write may go straight to the card at this moment.
#[inline(always)]
pub(crate) fn now() -> bool {
    NOW.on()
}

#[cfg(all(test, windows, target_arch = "x86_64"))]
mod timing;
