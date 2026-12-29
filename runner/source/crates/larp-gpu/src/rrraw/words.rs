//! Whose ray words a texture holds.
//!
//! The title traces opaque surfaces, water and glass one after the other, each with ray words of
//! its own, and one program (`CS_RayBudgeting_Cull_RayBinning`) culls all three. The opaque ones
//! are recorded by one of its render jobs, water's and glass's by a later one. The lists of the two
//! are translated side by side, so that program can come here for water or glass ahead of the
//! opaque cull, and the lists of two frames can overlap as well. Which one a dispatch is follows
//! from the texture it has bound, never from when it is translated: only the opaque prepass writes
//! the opaque words.
//!
//! What the energy pass reads is one texture of ours, copied behind the cull on the cull's own list.
//! The card runs prepass, cull and resolve of a view in the title's order whatever is translated
//! first, so at the resolve it holds the words of that resolve. If a copy fails, it still holds
//! those of the frame before, which the resolve then goes by: nothing is shown without its energy.
//! Until a cull was copied, and for a texture not known yet, the prepass is copied too.

use std::sync::{Arc, Weak};

use crate::resource::HostTexture;

/// A texture known by its host copy, which it does not keep.
pub(super) struct Id(Weak<HostTexture>);

impl Id {
    pub(super) fn of(texture: &Arc<HostTexture>) -> Self {
        Self(Arc::downgrade(texture))
    }
}

impl PartialEq for Id {
    fn eq(&self, other: &Self) -> bool {
        Weak::ptr_eq(&self.0, &other.0)
    }
}

/// When something is translated: the render generation and the frame it is counted for, which is
/// the present it is ahead of. Only [`LATELY`] is asked of the frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct When {
    pub generation: u64,
    pub sequence: u64,
}

/// Frames for which a texture, and that the title culls the opaque words, is taken to still hold.
const LATELY: u64 = 8;
/// Textures remembered of either kind. The title has one for each kind of surface.
const KEPT: usize = 8;

impl When {
    fn lately(self, now: Self) -> bool {
        self.generation == now.generation && self.sequence.abs_diff(now.sequence) <= LATELY
    }
}

/// What a texture of ray words is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Of {
    Opaque,
    /// Water, glass, or a view of another size.
    Other,
}

pub(super) struct Words<T = Id> {
    seen: Vec<(T, Of, When)>,
    culled: Option<When>,
}

impl<T: PartialEq> Words<T> {
    pub(super) const fn new() -> Self {
        Self { seen: Vec::new(), culled: None }
    }

    fn note(&mut self, now: When, texture: T, of: Of) {
        self.seen.retain(|(known, _, _)| *known != texture);
        if self.seen.iter().filter(|(_, kind, _)| *kind == of).count() >= KEPT
            && let Some(oldest) = self.seen.iter().position(|(_, kind, _)| *kind == of)
        {
            self.seen.remove(oldest);
        }
        self.seen.push((texture, of, now));
    }

    /// The opaque prepass of the primary view wrote its words to `texture`. Whether they are to be
    /// copied here: not while its cull, which rewrites them in place, is copied itself. The cull of
    /// a texture that was not known for the opaque one may have come here already.
    pub(super) fn prepass(&mut self, now: When, texture: T) -> bool {
        let known = self.of(now, &texture) == Some(Of::Opaque);
        self.note(now, texture, Of::Opaque);
        !(known && self.culled.is_some_and(|at| at.lately(now)))
    }

    /// The prepass of a view that is not the primary one wrote to `texture`.
    pub(super) fn other(&mut self, now: When, texture: T) {
        self.note(now, texture, Of::Other);
    }

    /// The cull rewrote the words in `texture`: whose they are.
    pub(super) fn cull(&mut self, now: When, texture: T) -> Of {
        let of = self.of(now, &texture).unwrap_or(Of::Other);
        if of == Of::Other {
            self.note(now, texture, of);
        }
        of
    }

    /// The words the opaque cull left were copied.
    pub(super) fn copied(&mut self, now: When) {
        self.culled = Some(now);
    }

    /// Whose words `texture` holds, as far as it was seen lately.
    pub(super) fn of(&self, now: When, texture: &T) -> Option<Of> {
        self.seen.iter().find(|(known, _, at)| known == texture && at.lately(now)).map(|&(_, of, _)| of)
    }

    pub(super) fn clear(&mut self) {
        self.seen.clear();
        self.culled = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPAQUE: u32 = 1;
    const WATER: u32 = 2;
    const GLASS: u32 = 3;

    fn frame(sequence: u64) -> When {
        When { generation: 1, sequence }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Call {
        Prepass(u32),
        Cull(u32),
    }
    use Call::{Cull, Prepass};

    /// Whether the words are copied behind `call`.
    fn come(words: &mut Words<u32>, sequence: u64, call: Call) -> bool {
        match call {
            Prepass(texture) => words.prepass(frame(sequence), texture),
            Cull(texture) => {
                let copied = words.cull(frame(sequence), texture) == Of::Opaque;
                if copied {
                    words.copied(frame(sequence));
                }
                copied
            }
        }
    }

    /// What the texture of ours holds at each resolve of the card, where every list runs in the
    /// title's order and `translated` is the order its dispatches came here in, each with the frame
    /// it was counted for. `lists`: the dispatches of the card in order, `None` a resolve.
    fn resolves(words: &mut Words<u32>, translated: &[(u64, usize)], lists: &[Option<Call>]) -> Vec<Option<Call>> {
        let mut copies = vec![false; lists.len()];
        for &(sequence, at) in translated {
            copies[at] = come(words, sequence, lists[at].expect("a dispatch"));
        }
        let mut held = None;
        let mut seen = Vec::new();
        for (call, copied) in lists.iter().zip(copies) {
            match call {
                None => seen.push(held),
                Some(call) if copied => held = Some(*call),
                Some(_) => {}
            }
        }
        seen
    }

    /// Every way to translate `n` dispatches that keeps those of one list in order; `lists` names
    /// the list each is on.
    fn orders(lists: &[u8]) -> Vec<Vec<usize>> {
        fn go(lists: &[u8], taken: &mut Vec<usize>, all: &mut Vec<Vec<usize>>) {
            if taken.len() == lists.len() {
                all.push(taken.clone());
                return;
            }
            for at in 0..lists.len() {
                let first = !taken.contains(&at)
                    && (0..at).all(|before| lists[before] != lists[at] || taken.contains(&before));
                if first {
                    taken.push(at);
                    go(lists, taken, all);
                    taken.pop();
                }
            }
        }
        let mut all = Vec::new();
        go(lists, &mut Vec::new(), &mut all);
        all
    }

    fn settled() -> Words<u32> {
        let mut words = Words::new();
        come(&mut words, 9, Prepass(OPAQUE));
        come(&mut words, 9, Cull(OPAQUE));
        words
    }

    /// The fault: glass's cull, on a later list, was translated between the opaque prepass and the
    /// opaque cull. It was taken for the opaque one, refused, and took the words away.
    #[test]
    fn the_cull_of_water_and_glass_never_stands_in_for_the_opaque_one() {
        let lists = [Some(Prepass(OPAQUE)), Some(Cull(OPAQUE)), None, Some(Cull(WATER)), Some(Cull(GLASS))];
        // The opaque dispatches are on one list, water's and glass's on another, or on one each.
        for on in [[0, 0, 1, 1], [0, 0, 1, 2], [0, 1, 2, 3]] {
            for order in orders(&on) {
                let calls: Vec<_> = order.iter().map(|&at| (10, [0, 1, 3, 4][at])).collect();
                let seen = resolves(&mut settled(), &calls, &lists);
                assert_eq!(seen, [Some(Cull(OPAQUE))], "translated {calls:?}");
            }
        }
    }

    /// Two frames whose lists overlap, and a present that moves the count on at any point.
    #[test]
    fn a_resolve_has_its_own_frames_words_whatever_is_translated_or_presented_in_between() {
        let lists = [
            Some(Prepass(OPAQUE)), Some(Cull(OPAQUE)), None, Some(Cull(GLASS)),
            Some(Prepass(OPAQUE)), Some(Cull(OPAQUE)), None, Some(Cull(GLASS)),
        ];
        let places = [0, 1, 3, 4, 5, 7];
        for order in orders(&[0, 0, 1, 2, 2, 3]) {
            for presented_at in 0..=order.len() {
                let mut words = settled();
                let calls: Vec<_> = order.iter().enumerate()
                    .map(|(n, &at)| (10 + u64::from(n >= presented_at), places[at])).collect();
                let mut copies: Vec<_> = calls.iter()
                    .filter(|&&(sequence, at)| come(&mut words, sequence, lists[at].unwrap()))
                    .map(|&(_, at)| at).collect();
                copies.sort_unstable();
                assert_eq!(copies, [1, 5], "the two opaque culls, translated {calls:?}");
            }
        }
    }

    /// The title moves its words to a texture not seen before, on any frame: that frame resolves with
    /// its own cull's or, where that was translated ahead of everything known of it, its prepass's.
    #[test]
    fn a_new_texture_never_resolves_with_an_older_frames_words() {
        const NEW: u32 = 7;
        let lists = [Some(Prepass(NEW)), Some(Cull(NEW)), None, Some(Cull(GLASS))];
        for order in orders(&[0, 1, 2]) {
            let calls: Vec<_> = order.iter().map(|&at| (10, [0, 1, 3][at])).collect();
            let ahead = order.iter().position(|&at| at == 1) < order.iter().position(|&at| at == 0);
            let expected = if ahead { Prepass(NEW) } else { Cull(NEW) };
            assert_eq!(resolves(&mut settled(), &calls, &lists), [Some(expected)], "translated {calls:?}");
        }
    }

    /// Two views of one size: each has the words of its own prepass and cull at its resolve,
    /// whether they share the textures or not.
    #[test]
    fn each_of_two_views_resolves_with_its_own_words() {
        for second in [OPAQUE, 7] {
            let lists = [
                Some(Prepass(OPAQUE)), Some(Cull(OPAQUE)), None,
                Some(Prepass(second)), Some(Cull(second)), None,
                Some(Cull(GLASS)),
            ];
            let places = [0, 1, 3, 4, 6];
            for order in orders(&[0, 0, 1, 1, 2]) {
                let calls: Vec<_> = order.iter().map(|&at| (10, places[at])).collect();
                let mut words = settled();
                come(&mut words, 9, Prepass(second));
                let seen = resolves(&mut words, &calls, &lists);
                assert_eq!(seen, [Some(Cull(OPAQUE)), Some(Cull(second))], "translated {calls:?}");
            }
        }
    }

    #[test]
    fn the_prepass_is_copied_where_the_title_does_not_cull() {
        let mut words = Words::new();
        // The first frame, and glass's cull is no sign of the opaque one.
        assert!(words.prepass(frame(1), OPAQUE));
        assert_eq!(words.cull(frame(1), GLASS), Of::Other);
        assert!(words.prepass(frame(2), OPAQUE));
        assert_eq!(words.cull(frame(2), OPAQUE), Of::Opaque);
        assert!(words.prepass(frame(2), OPAQUE), "the cull could not be copied");
        words.copied(frame(2));
        for sequence in 3..=2 + LATELY {
            assert!(!words.prepass(frame(sequence), OPAQUE), "its cull is copied");
        }
        assert!(words.prepass(frame(3 + LATELY), OPAQUE), "no cull for a while");
        // Another render size starts over, also for textures that are still there.
        words.cull(frame(20), OPAQUE);
        let next = When { generation: 2, sequence: 20 };
        assert_eq!(words.of(next, &OPAQUE), None);
        assert!(words.prepass(next, OPAQUE));
    }

    #[test]
    fn a_texture_not_seen_lately_is_nobodys_and_few_are_kept() {
        let mut words = Words::new();
        words.prepass(frame(1), OPAQUE);
        words.cull(frame(1), GLASS);
        assert_eq!((words.of(frame(9), &OPAQUE), words.of(frame(9), &GLASS)), (Some(Of::Opaque), Some(Of::Other)));
        assert_eq!(words.of(frame(10), &OPAQUE), None);
        // One the opaque prepass writes is the opaque one's, whatever it was taken for.
        words.prepass(frame(10), GLASS);
        assert_eq!(words.cull(frame(10), GLASS), Of::Opaque);
        for texture in 100..200 {
            words.prepass(frame(11), texture);
            words.cull(frame(11), texture + 1000);
        }
        assert_eq!(words.seen.len(), 2 * KEPT);
        assert_eq!(words.of(frame(11), &199), Some(Of::Opaque));
        words.clear();
        assert_eq!(words.of(frame(11), &199), None);
    }
}
