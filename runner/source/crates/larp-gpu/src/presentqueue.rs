//! A host queue of its own for the presents while Streamline has the swap chain.
//!
//! DLSS frame generation holds up the queue the swap chain was made on until its work for a
//! present has run (`DLSSGQueueParallelismMode::eBlockPresentingClientQueue`, the only mode on
//! D3D12). With the title's graphics queue there, the card began the title's next frame only
//! behind the generated ones: about 3 ms of each frame at 1920x1080 and 4x. On a queue that only
//! presents, the title's lists go on meanwhile.
//!
//! What the order on one queue gave for nothing is said here instead:
//! - a present waits on the card for the list that filled its back buffer
//!   ([`PresentQueue::filled`]);
//! - a list that fills a back buffer waits for the present that last showed it
//!   ([`PresentQueue::fill`]);
//! - what Streamline reads for a present (depth, motion vectors, the picture without the
//!   interface) is kept, and not written, until the queue is past that present ([`hold`],
//!   [`passed`]). It is tagged as valid until the present, so Streamline makes no copies of it on
//!   the title's queue;
//! - a resize waits until the queue has run dry ([`PresentQueue::settle`]).
//!
//! `OMEGA_PRESENT_QUEUE=0` makes the swap chain on the graphics queue, as before. The switch
//! `present_queue` (`OMEGA_PRESENT_OVERLAP`) only decides whether the graphics queue goes on: off,
//! it waits behind each present, which is what one queue did.

use std::any::Any;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use windows::Win32::Graphics::Direct3D12::{
    D3D12_COMMAND_LIST_TYPE_DIRECT, D3D12_COMMAND_QUEUE_DESC, D3D12_FENCE_FLAG_NONE, ID3D12CommandQueue, ID3D12Device, ID3D12Fence,
};

use crate::playtest::Trial;

static OVERLAP: Trial = Trial::live("present_queue", "OMEGA_PRESENT_OVERLAP", false);

#[cfg(test)]
thread_local! {
    static OVERLAP_FOR_TEST: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

fn overlaps() -> bool {
    #[cfg(test)]
    if let Some(on) = OVERLAP_FOR_TEST.with(std::cell::Cell::get) {
        return on;
    }
    OVERLAP.on()
}

/// The most buffers a swap chain of ours has.
const BUFFERS: usize = 8;

pub(crate) struct PresentQueue {
    queue: ID3D12CommandQueue,
    /// Signalled on the graphics queue behind the list that filled a back buffer.
    filled: ID3D12Fence,
    /// Signalled on this queue behind each present, so behind what Streamline did for it.
    shown: ID3D12Fence,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    fills: u64,
    presents: u64,
    /// The present that last showed each back buffer.
    last: [u64; BUFFERS],
    held: Vec<(u64, Box<dyn Any + Send>)>,
}

impl State {
    /// Takes the next present, of back buffer `index`: its number.
    fn present(&mut self, index: usize) -> u64 {
        self.presents += 1;
        if let Some(last) = self.last.get_mut(index) {
            *last = self.presents;
        }
        self.presents
    }

    /// Lets go of what no present behind `done` reads.
    fn let_go(&mut self, done: u64) -> Vec<Box<dyn Any + Send>> {
        let mut free = Vec::new();
        let mut at = 0;
        while at < self.held.len() {
            if self.held[at].0 <= done { free.push(self.held.swap_remove(at).1) } else { at += 1 }
        }
        free
    }
}

static MADE: OnceLock<Arc<PresentQueue>> = OnceLock::new();

/// The queue the swap chain is made on, if this run has one of its own.
pub(crate) fn get() -> Option<&'static Arc<PresentQueue>> {
    MADE.get()
}

/// Makes it for a swap chain that will be Streamline's. `None`: the graphics queue presents.
pub(crate) fn make(device: &ID3D12Device) -> Option<&'static Arc<PresentQueue>> {
    if let Some(made) = MADE.get() {
        return Some(made);
    }
    // Submissions put off onto another thread would reach the graphics queue behind the signal.
    if !crate::enabled_by_default("OMEGA_PRESENT_QUEUE") || crate::submitahead::on() {
        return None;
    }
    // SAFETY: plain object creation on the live device.
    let made = unsafe {
        (|| -> windows::core::Result<PresentQueue> {
            let queue = device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
                ..Default::default()
            })?;
            Ok(PresentQueue {
                queue,
                filled: device.CreateFence(0, D3D12_FENCE_FLAG_NONE)?,
                shown: device.CreateFence(0, D3D12_FENCE_FLAG_NONE)?,
                state: Mutex::default(),
            })
        })()
    };
    match made {
        Ok(made) => {
            tracing::info!(overlap = OVERLAP.on(), "presents: on a queue of their own (OMEGA_PRESENT_QUEUE=0 turns this off)");
            Some(MADE.get_or_init(|| Arc::new(made)))
        }
        Err(error) => {
            tracing::warn!(%error, "presents: no queue of their own, the graphics queue presents");
            None
        }
    }
}

/// The number the next present will have ([`passed`]).
pub(crate) fn next() -> Option<u64> {
    MADE.get().map(|made| made.state().presents + 1)
}

/// Whether the card is past present `number`, so that what was read for it may be written.
pub(crate) fn passed(number: u64) -> bool {
    MADE.get().is_none_or(|made| made.done() >= number)
}

/// The newest present sent, and the fence that says when the card is past it.
pub(crate) fn newest() -> Option<(&'static ID3D12Fence, u64)> {
    let made = MADE.get()?;
    let number = made.state().presents;
    Some((&made.shown, number))
}

/// Keeps `thing` until the card is past the next present.
pub(crate) fn hold(thing: Box<dyn Any + Send>) {
    if let Some(made) = MADE.get() {
        let mut state = made.state();
        let number = state.presents + 1;
        state.held.push((number, thing));
    }
}

impl PresentQueue {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn done(&self) -> u64 {
        // SAFETY: a live fence.
        unsafe { self.shown.GetCompletedValue() }
    }

    pub(crate) fn queue(&self) -> &ID3D12CommandQueue {
        &self.queue
    }

    /// Before a list that fills back buffer `index` goes to `graphics`.
    pub(crate) fn fill(&self, graphics: &ID3D12CommandQueue, index: u32) -> windows::core::Result<()> {
        let last = self.state().last.get(index as usize).copied().unwrap_or_default();
        if last > self.done() {
            // SAFETY: a value this queue's own signal, sent already, reaches.
            unsafe { graphics.Wait(&self.shown, last)? };
        }
        Ok(())
    }

    /// Behind that list, ahead of the present.
    pub(crate) fn filled(&self, graphics: &ID3D12CommandQueue) -> windows::core::Result<()> {
        let number = {
            let mut state = self.state();
            state.fills += 1;
            state.fills
        };
        // SAFETY: live queues of one device; the signal is sent before the wait for it.
        unsafe {
            graphics.Signal(&self.filled, number)?;
            self.queue.Wait(&self.filled, number)
        }
    }

    /// Behind the present of back buffer `index`.
    pub(crate) fn presented(&self, graphics: &ID3D12CommandQueue, index: u32) -> windows::core::Result<()> {
        let done = self.done();
        let (number, free) = {
            let mut state = self.state();
            (state.present(index as usize), state.let_go(done))
        };
        drop(free);
        // SAFETY: as above.
        unsafe {
            self.queue.Signal(&self.shown, number)?;
            // A warp's field is one texture, written again for each frame.
            if !overlaps() || crate::framewarp::active() {
                graphics.Wait(&self.shown, number)?;
            }
        }
        if let Some(host) = crate::host::host() {
            host.card_presents(&self.shown, number);
        }
        Ok(())
    }

    /// Waits until every present sent has run and lets go of what was held for them.
    pub(crate) fn settle(&self) {
        let number = self.state().presents;
        let began = std::time::Instant::now();
        while self.done() < number {
            if began.elapsed() > std::time::Duration::from_secs(2) {
                tracing::warn!(number, done = self.done(), "presents: their queue did not run dry in 2 s");
                return;
            }
            std::thread::sleep(std::time::Duration::from_micros(200));
        }
        let free = self.state().let_go(number);
        drop(free);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_buffer_waits_for_the_present_that_showed_it_last() {
        let mut state = State::default();
        assert_eq!([0, 1, 2, 0].map(|index| state.present(index)), [1, 2, 3, 4]);
        assert_eq!(&state.last[..3], &[4, 2, 3]);
        assert_eq!(state.present(BUFFERS + 1), 5, "a buffer it does not know is only counted");
    }

    #[test]
    fn inputs_are_kept_until_their_present_is_past() {
        let mut state = State::default();
        let things: Vec<Arc<()>> = (0..3).map(|_| Arc::new(())).collect();
        for (at, thing) in things.iter().enumerate() {
            state.held.push((at as u64 + 1, Box::new(thing.clone())));
        }
        drop(state.let_go(2));
        assert_eq!(things.iter().map(Arc::strong_count).collect::<Vec<_>>(), [1, 1, 2]);
    }

    /// Two queues of the real card: a list on the graphics queue goes on while the presents' queue
    /// is held up, the back buffer it shows is not filled again before it is through, and a
    /// settle sees the end.
    #[test]
    fn the_graphics_queue_goes_on_while_the_presents_are_held_up() {
        let host = crate::host::host().unwrap();
        let device = &host.device;
        // SAFETY: plain objects on the test's device.
        unsafe {
            let made = PresentQueue {
                queue: device
                    .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })
                    .unwrap(),
                filled: device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap(),
                shown: device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap(),
                state: Mutex::default(),
            };
            let graphics: ID3D12CommandQueue = device
                .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })
                .unwrap();
            let gate: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
            let seen: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
            let reaches = |fence: &ID3D12Fence, value: u64| {
                let began = std::time::Instant::now();
                while fence.GetCompletedValue() < value && began.elapsed().as_millis() < 500 {
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                fence.GetCompletedValue() >= value
            };
            OVERLAP_FOR_TEST.with(|overlap| overlap.set(Some(true)));
            made.fill(&graphics, 0).unwrap();
            made.filled(&graphics).unwrap();
            // Stands for what Streamline does at the present.
            made.queue.Wait(&gate, 1).unwrap();
            made.presented(&graphics, 0).unwrap();
            graphics.Signal(&seen, 1).unwrap();
            assert!(reaches(&seen, 1), "the next frame's first lists run");
            made.fill(&graphics, 1).unwrap();
            graphics.Signal(&seen, 2).unwrap();
            assert!(reaches(&seen, 2), "so does what fills another buffer");
            made.fill(&graphics, 0).unwrap();
            graphics.Signal(&seen, 3).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(30));
            assert_eq!(seen.GetCompletedValue(), 2, "the buffer on its way to the screen is not written");
            gate.Signal(1).unwrap();
            assert!(reaches(&seen, 3));
            made.settle();
            assert_eq!(made.done(), 1);
            OVERLAP_FOR_TEST.with(|overlap| overlap.set(None));
        }
    }
}
