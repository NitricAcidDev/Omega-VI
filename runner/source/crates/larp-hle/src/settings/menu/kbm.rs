//! The native keyboard and mouse editor's state in F1: navigation, capture,
//! search and the test view. The catalog and file are `mnk::kbm`; the
//! picture is `larp_gpu::overlay::kbm_editor`.

use larp_gpu::overlay::kbm_editor::{self as view, Click, Line, Mark, Model, VISIBLE};

use super::{BACK, CONFIRM, DOWN, LEFT, NEXT_PAGE, PREV_PAGE, RIGHT, UP};
use crate::modules::gameinput::mnk::{self, kbm};

struct Capture {
    action: usize,
    slot: usize,
    wait_release: bool,
    ignored: Vec<u8>,
}

#[derive(Default)]
pub(super) struct Editor {
    tab: usize,
    top: usize,
    cursor: usize,
    slot: usize,
    search: String,
    searching: bool,
    pinned: u8,
    capture: Option<Capture>,
    testing: Option<kbm::Router>,
    note: String,
    /// Raw keys at the last poll.
    keys: Vec<u8>,
}

/// One key per meaning: left and right modifiers are the same key.
fn generic(vk: u8) -> u8 {
    match vk {
        0xA0 | 0xA1 => 0x10,
        0xA2 | 0xA3 => 0x11,
        0xA4 | 0xA5 => 0x12,
        vk => vk,
    }
}

impl Editor {
    pub(super) fn new() -> Self {
        Self {
            note: "Classic keeps your bindings.ini. Native has its own keys. Switching applies at once; prompt pictures follow fully after a restart.".to_owned(),
            ..Self::default()
        }
    }

    /// The tab's actions, narrowed by the search and the pinned key.
    fn list(&self, profile: &kbm::Profile) -> Vec<usize> {
        let mask = kbm::TABS[self.tab].1;
        let wanted = self.search.to_ascii_lowercase();
        (0..kbm::ACTIONS.len())
            .filter(|&i| {
                let a = &kbm::ACTIONS[i];
                a.ctx & mask != 0
                    && a.label.to_ascii_lowercase().contains(&wanted)
                    && (self.pinned == 0 || profile.keys[i].contains(&self.pinned))
            })
            .collect()
    }

    /// A poll while the editor is up. False once it closed.
    pub(super) fn poll(
        &mut self, pressed: u32, held: u32, escape: bool, raw: &[u8], click: Option<Click>, wheel: i32,
    ) -> bool {
        let profile = kbm::profile();
        let mut keys: Vec<u8> = raw.iter().copied().map(generic).filter(|&vk| vk != 0).collect();
        keys.dedup();
        let fresh: Vec<u8> = keys.iter().copied().filter(|vk| !self.keys.contains(vk)).collect();
        self.keys = keys.clone();
        if self.capture.is_some() {
            self.capture_poll(held, escape, &keys, wheel);
            return true;
        }
        if self.testing.is_some() {
            if escape || click == Some(Click::Test) {
                self.testing = None;
            }
            return true;
        }
        if let Some(click) = click {
            return self.click(click, &profile);
        }
        if wheel != 0 {
            let count = self.list(&profile).len();
            self.top = self.top.saturating_add_signed(-(wheel as isize) * 3).min(count.saturating_sub(VISIBLE));
            self.cursor = self.cursor.clamp(self.top, (self.top + VISIBLE - 1).min(count.saturating_sub(1)));
            return true;
        }
        if self.searching {
            if escape || fresh.contains(&0x0D) {
                self.searching = false;
            } else if fresh.contains(&0x08) {
                self.search.pop();
            } else {
                for vk in fresh {
                    if (vk == b' ' || vk.is_ascii_uppercase() || vk.is_ascii_digit()) && self.search.len() < 24 {
                        self.search.push(char::from(vk.to_ascii_lowercase()));
                    }
                }
            }
            (self.top, self.cursor) = (0, 0);
            return true;
        }
        if pressed & BACK != 0 {
            return false;
        }
        let list = self.list(&profile);
        let count = list.len().max(1);
        if pressed & UP != 0 {
            self.cursor = (self.cursor + count - 1) % count;
        } else if pressed & DOWN != 0 {
            self.cursor = (self.cursor + 1) % count;
        } else if pressed & (LEFT | RIGHT) != 0 {
            self.slot ^= 1;
        } else if pressed & (PREV_PAGE | NEXT_PAGE) != 0 {
            let step = if pressed & NEXT_PAGE != 0 { 1 } else { kbm::TABS.len() - 1 };
            self.open_tab((self.tab + step) % kbm::TABS.len());
        } else if pressed & CONFIRM != 0 {
            self.listen(&list);
        } else if fresh.contains(&0x2E)
            && let Some(&i) = list.get(self.cursor)
        {
            self.note = said(kbm::set_key(i, self.slot, 0), format!("Cleared {}.", kbm::ACTIONS[i].label));
        }
        self.top = self.top.min(self.cursor).max((self.cursor + 1).saturating_sub(VISIBLE));
        true
    }

    fn open_tab(&mut self, tab: usize) {
        self.tab = tab;
        (self.top, self.cursor, self.pinned) = (0, 0, 0);
    }

    fn listen(&mut self, list: &[usize]) {
        if let Some(&action) = list.get(self.cursor) {
            self.capture = Some(Capture { action, slot: self.slot, wait_release: true, ignored: Vec::new() });
            self.note = "Press a key, mouse button or wheel. Esc cancels.".to_owned();
        }
    }

    fn click(&mut self, click: Click, profile: &kbm::Profile) -> bool {
        let list = self.list(profile);
        match click {
            Click::Close => return false,
            Click::Tab(tab) if usize::from(tab) < kbm::TABS.len() => self.open_tab(tab.into()),
            Click::Slot(row, slot) => {
                self.cursor = self.top + usize::from(row);
                self.slot = usize::from(slot);
                self.listen(&list);
            }
            Click::Reset(row) => {
                if let Some(&i) = list.get(self.top + usize::from(row)) {
                    self.note = said(kbm::reset(&[i]), format!("Reset {}.", kbm::ACTIONS[i].label));
                }
            }
            Click::ResetTab => {
                let all: Vec<usize> = (0..kbm::ACTIONS.len())
                    .filter(|&i| kbm::ACTIONS[i].ctx & kbm::TABS[self.tab].1 != 0)
                    .collect();
                self.note = said(kbm::reset(&all), format!("Reset the {} keys.", kbm::TABS[self.tab].0));
            }
            Click::Key(vk) => {
                self.pinned = if self.pinned == vk { 0 } else { vk };
                (self.top, self.cursor) = (0, 0);
            }
            Click::Mode => {
                let on = !profile.native;
                let done = if on { "Native mode on." } else { "Classic mode on: bindings.ini as before." };
                self.note = said(kbm::set_mode(on), done.to_owned());
            }
            Click::Test => self.testing = Some(kbm::Router::default()),
            Click::Search => {
                self.searching = !self.searching;
                self.pinned = 0;
            }
            Click::Tab(_) => {}
        }
        true
    }

    fn capture_poll(&mut self, held: u32, escape: bool, keys: &[u8], wheel: i32) {
        let Some(capture) = &mut self.capture else { return };
        if capture.wait_release && !escape {
            mnk::set_capturing_rebind(false);
            let _ = mnk::take_rebind_mouse_vk();
            if held & CONFIRM == 0 {
                capture.wait_release = false;
                capture.ignored = keys.to_vec();
                mnk::set_capturing_rebind(true);
            }
            return;
        }
        capture.ignored.retain(|vk| keys.contains(vk));
        let vk = if escape {
            Some(0x1B)
        } else {
            mnk::take_rebind_mouse_vk()
                .or_else(|| (wheel != 0).then_some(if wheel > 0 { 0x0E } else { 0x0F }))
                .or_else(|| keys.iter().copied().find(|vk| !capture.ignored.contains(vk)))
        };
        let Some(vk) = vk else { return };
        let (action, slot) = (capture.action, capture.slot);
        mnk::set_capturing_rebind(false);
        self.capture = None;
        let label = kbm::ACTIONS[action].label;
        self.note = if vk == 0x1B {
            "Rebind cancelled.".to_owned()
        } else if mnk::overlay_hotkeys().contains(&vk) || vk == 0x74 {
            format!("{} is Omega's own key.", kbm::key_name(vk))
        } else {
            let mut said = said(kbm::set_key(action, slot, vk), format!("{label}: {}.", kbm::key_name(vk)));
            if let Some(other) = kbm::profile().conflict(action, vk) {
                said.push_str(&format!(" Also on {} in the same context.", kbm::ACTIONS[other].label));
            }
            said
        };
    }

    /// Hands the card its model; `down` asks whether a mouse button or key is held.
    pub(super) fn show(&mut self) {
        let profile = kbm::profile();
        let list = self.list(&profile);
        self.cursor = self.cursor.min(list.len().saturating_sub(1));
        self.top = self.top.min(list.len().saturating_sub(VISIBLE)).min(self.cursor);
        let mask = kbm::TABS[self.tab].1;
        let name = |vk: u8| if vk == 0 { "none".to_owned() } else { kbm::key_name(vk) };
        let lines = list
            .iter()
            .skip(self.top)
            .take(VISIBLE)
            .map(|&i| {
                let keys = profile.keys[i];
                Line {
                    label: kbm::ACTIONS[i].label.to_owned(),
                    keys: keys.map(name),
                    conflict: keys.map(|vk| profile.conflict(i, vk).is_some()),
                    changed: keys != kbm::ACTIONS[i].keys,
                }
            })
            .collect();
        let down = |vk: u8| self.keys.contains(&vk) || (mnk::is_mouse_button(vk) && mnk::os_button_down(vk));
        let mut marks: Vec<Mark> = Vec::new();
        let mut actions = Vec::new();
        for (i, a) in kbm::ACTIONS.iter().enumerate().filter(|(_, a)| a.ctx & mask != 0) {
            for vk in profile.keys[i].into_iter().filter(|&vk| vk != 0) {
                actions.push((vk, a.label.to_owned()));
                let conflict = profile.conflict(i, vk).is_some();
                match marks.iter_mut().find(|m| m.vk == vk) {
                    Some(mark) => mark.conflict |= conflict,
                    None => marks.push(Mark { vk, bound: true, conflict, down: false }),
                }
            }
        }
        for vk in 1..=u8::MAX {
            if down(vk) {
                match marks.iter_mut().find(|m| m.vk == vk) {
                    Some(mark) => mark.down = true,
                    None => marks.push(Mark { vk, down: true, ..Mark::default() }),
                }
            }
        }
        // The test view answers for the tab's first context.
        let mut tested = Vec::new();
        if let Some(router) = &mut self.testing {
            let ctx = test_context(self.tab);
            let frame = router.resolve(&profile, ctx, down);
            for &i in &frame.actions {
                let a = &kbm::ACTIONS[i];
                let keys: Vec<String> = profile.keys[i].iter().filter(|&&vk| vk != 0 && down(vk)).map(|&vk| name(vk)).collect();
                tested.push(format!("{}  ->  {}  ({})", keys.join(" + "), a.label, a.id));
            }
        }
        view::set(Some(Model {
            tabs: kbm::TABS.iter().map(|&(name, _)| name.to_owned()).collect(),
            tab: self.tab,
            native: profile.native,
            lines,
            total: list.len(),
            top: self.top,
            selected: (self.cursor - self.top, self.slot),
            capturing: self.capture.is_some(),
            testing: self.testing.is_some(),
            searching: self.searching,
            search: self.search.clone(),
            pinned: self.pinned,
            marks,
            actions,
            note: self.note.clone(),
            tested,
        }));
    }
}

fn test_context(tab: usize) -> kbm::Ctx {
    use kbm::Ctx;
    [Ctx::Foot, Ctx::Drive, Ctx::Plane, Ctx::Phone, Ctx::Wheel, Ctx::Activity, Ctx::Menu][tab.min(6)]
}

fn said(result: Result<(), String>, done: String) -> String {
    result.map_or_else(|error| error, |()| done)
}
