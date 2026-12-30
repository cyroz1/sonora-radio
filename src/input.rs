// SPDX-License-Identifier: GPL-3.0-or-later
use std::collections::VecDeque;
#[derive(Default)]
pub struct Input {
    keys: [bool; 7],
    pads: [bool; 5],
    chord: bool,
    repeat: Option<(u32, u64)>,
    queue: VecDeque<(u32, u64)>,
    pub power: bool,
}
impl Input {
    fn push(&mut self, command: u32, now: u64) {
        if self.queue.len() < 32 {
            self.queue.push_back((command, now));
        }
    }
    pub fn keys(&mut self, held: &[u8], now: u64) {
        let ctrl = [0x11, 0xa2, 0xa3].iter().any(|v| held.contains(v));
        let shift = [0x10, 0xa0, 0xa1].iter().any(|v| held.contains(v));
        let alt = [0x12, 0xa4, 0xa5].iter().any(|v| held.contains(v));
        for (i, (key, command)) in [
            (b'L', 1),
            (b'J', 2),
            (b'K', if ctrl && alt { 8 } else { 3 }),
            (0xdb, 4),
            (0xdd, 5),
            (b'H', 6),
            (b'P', 7),
        ]
        .into_iter()
        .enumerate()
        {
            let down = held.contains(&key)
                && match command {
                    1..=5 | 8 => true,
                    _ => ctrl && shift,
                };
            if down && !self.keys[i] {
                self.push(command, now);
            }
            self.keys[i] = down;
        }
    }
    pub fn pad(&mut self, buttons: u32, now: u64) {
        self.power = buttons & (1 << 2) != 0;
        let b = buttons & (1 << 3) != 0;
        let x = buttons & (1 << 4) != 0;
        let y = buttons & (1 << 5) != 0;
        // Delay the toggle until Y is released. Never convert a held chord
        // into a skip when Y is released before the other button.
        if y && (x || b) {
            self.chord = true;
        }
        if !y && self.pads[2] {
            if !self.chord {
                self.push(3, now);
            }
            self.chord = false;
        }
        for (index, down) in [b, x].into_iter().enumerate() {
            if down && !self.pads[index] && !self.pads[2] && !y {
                self.push(index as u32 + 1, now);
            }
        }
        let lower = y && x && !b;
        let raise = y && b && !x;
        if lower && !self.pads[3] {
            self.push(4, now);
        }
        if raise && !self.pads[4] {
            self.push(5, now);
        }
        self.pads = [b, x, y, lower, raise];
    }
    pub fn drain(&mut self, now: u64, eligible: bool) -> Vec<u32> {
        let direction = match (self.keys[3] || self.pads[3], self.keys[4] || self.pads[4]) {
            (true, false) => 4,
            (false, true) => 5,
            _ => 0,
        };
        if !eligible || direction == 0 {
            self.repeat = None;
        } else if let Some((cmd, due)) = self.repeat
            && cmd == direction
        {
            if now >= due {
                self.push(cmd, now);
                self.repeat = Some((cmd, now + 120_000_000));
            }
        } else {
            self.repeat = Some((direction, now + 400_000_000));
        }
        self.queue
            .drain(..)
            .filter_map(|(command, at)| {
                (eligible && now >= at && now - at <= 250_000_000).then_some(command)
            })
            .collect()
    }
}

pub fn level(volume: u8, cmd: u32) -> u8 {
    match cmd {
        4 => volume.saturating_sub(5),
        5 => volume.saturating_add(5).min(100),
        _ => volume,
    }
}
#[test]
fn controls() {
    for (key, button, cmd) in [(b'K', 5, 3), (0xdb, 4, 4), (0xdd, 3, 5)] {
        for pad in [false, true] {
            let mut i = Input::default();
            if pad {
                i.pad((1 << 8) | (1 << 5) | (1 << button), 0);
                if cmd == 3 {
                    i.pad(1 << 8, 0);
                }
            } else {
                i.keys(&[key], 0)
            }
            assert_eq!(i.drain(0, true), vec![cmd]);
            assert!(i.drain(100_000_000, true).is_empty());
            assert_eq!(i.drain(400_000_000, true).len(), usize::from(cmd != 3));
            i.keys(&[], 500_000_000);
            i.pad(0, 500_000_000);
            assert!(i.drain(600_000_000, true).is_empty());
        }
    }
    let mut i = Input::default();
    i.keys(&[0x11, 0x12, b'K'], 0);
    assert_eq!(i.drain(0, true), vec![8]);
    assert_eq!(
        (level(100, 5), level(0, 4), level(50, 4), level(50, 5)),
        (100, 0, 45, 55)
    );
}

#[test]
fn wheel_chord_release_order_and_station_controls() {
    let mut i = Input::default();
    let left = 1 << 8;
    let y = 1 << 5;
    let x = 1 << 4;
    let b = 1 << 3;
    for mask in [
        left,
        left | 1024,
        left | 2048,
        left,
        left | y,
        left | y | x,
        left | x,
        left,
        left | y,
        left | y | b,
        left | y,
        left,
        left | x,
        left,
        left | b,
        left,
        left | y,
        left,
    ] {
        i.pad(mask, 0);
    }
    assert_eq!(i.drain(1, true), [4, 5, 2, 1, 3]);
}
