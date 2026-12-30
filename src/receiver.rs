// SPDX-License-Identifier: GPL-3.0-or-later
use crate::backend::{INTERIOR, POWERED, SELECTED, State};

#[derive(Default)]
pub struct Vehicle {
    selected: bool,
}

impl Vehicle {
    pub fn apply(&mut self, state: &mut State, seated: bool, ours: bool, powered: bool) {
        state.flags &= !(INTERIOR | POWERED);
        if seated {
            self.selected = ours;
            state.flags |= INTERIOR;
            if ours && powered {
                state.flags |= POWERED;
            }
        }
        // Keep the stopped receiver's identity while on foot so the desktop
        // worker can acknowledge its pause even if it misses the exit tick.
        // Personal receivers are applied afterwards and can explicitly power on.
        if self.selected {
            state.flags |= SELECTED;
        }
    }
}

#[derive(Default)]
pub struct DefaultTune {
    receiver: Option<([u64; 2], bool)>,
    attempts: u8,
    next: u64,
}
impl DefaultTune {
    pub fn request(
        &mut self,
        key: Option<([u64; 2], bool)>,
        now: u64,
        settled: bool,
        manual: bool,
        selected: bool,
    ) -> bool {
        if self.receiver != key {
            *self = Self {
                receiver: key,
                next: now + 250_000_000,
                attempts: 0,
            };
        }
        if manual || selected {
            self.attempts = 3;
        }
        if key.is_none() || !settled || self.attempts >= 3 || now < self.next {
            return false;
        }
        self.attempts += 1;
        self.next = now + 800_000_000;
        true
    }
    pub fn accepted(&mut self) {
        self.attempts = 3;
    }
}

#[test]
fn default_only_on_new_receiver_or_reopen() {
    let mut d = DefaultTune::default();
    for key in [
        Some(([4, 2], false)),
        Some(([6, 1], true)),
        None,
        Some(([6, 1], true)),
    ] {
        assert!(!d.request(key, 0, true, false, false));
        assert_eq!(
            d.request(key, 300_000_000, true, false, false),
            key.is_some()
        );
        d.accepted();
        assert!(!d.request(key, 2_000_000_000, true, false, false));
    }
}
