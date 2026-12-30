// SPDX-License-Identifier: GPL-3.0-or-later
// The title owns layout and text. The host paints artwork into the empty radio
// sprite's measured rectangle, clipped to the title's scrolling viewport.
use crate::{
    LIFETIME, Services,
    backend::{Info, PAUSED, WHEEL, now, radio_on, spotify_radio_artwork},
    title::HOOK_GATE,
};
use pengvin_mod::hud::Overlay;
use std::{
    cell::RefCell,
    ffi::c_void,
    sync::{Mutex, atomic::Ordering},
};
const SCREEN: u32 = 0x2c790e9c;
const TEXT: usize = 0x61a2c90;
const IMAGE: usize = 0x619dba0;
const LIST: usize = 0x631b060;
const NAMES: [u32; 3] = [0xf73ec61a, 0x9809dd82, 0x9cd9cb41];
const LOGO: &[u8] = include_bytes!("../sonora.png");
const LOGO_KEY: u64 = 0x534f4e414c4f474f;
const COVER_KEY: u64 = 0x534f4e41434f5645;
#[derive(Clone, Copy, Default)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}
impl Rect {
    fn read(s: &Services, widget: usize) -> Option<Self> {
        let mut bytes = [0; 16];
        s.bytes(widget + 0x118, &mut bytes)?;
        let f: [f32; 4] = std::array::from_fn(|i| {
            f32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap())
        });
        f.iter()
            .all(|v| v.is_finite() && v.abs() < 100000.)
            .then_some(Self {
                x: f[2],
                y: f[3],
                w: f[0],
                h: f[1],
            })
    }
    fn normalized(self, root: Self) -> Option<Self> {
        (root.w > 0. && root.h > 0. && self.w > 0. && self.h > 0.).then_some(Self {
            x: self.x / root.w,
            y: self.y / root.h,
            w: self.w / root.w,
            h: self.h / root.h,
        })
    }
}
struct Registry {
    context: usize,
    slots: usize,
    count: usize,
    fields: [Option<usize>; 3],
    list: usize,
    images: Vec<usize>,
}
thread_local! { static REGISTRY:RefCell<Option<Registry>>=const {RefCell::new(None)}; }
fn widget(s: &Services, r: &Registry, index: usize, class: usize, name: u32) -> Option<usize> {
    if index >= r.count {
        return None;
    }
    let w = s.ptr(r.slots + index * 8)?;
    (s.ptr(w)? == s.host.base + class
        && s.u32(w + 0x80)? == SCREEN
        && s.u32(w + 0x130)? == index as u32
        && s.u32(w + 0x134)? == name)
        .then_some(w)
}
pub fn fields(
    s: &Services,
    context: usize,
    slots: usize,
    count: usize,
) -> Option<[Option<usize>; 3]> {
    // Ignore other screens before scanning. The active radio registry grows as
    // the vehicle carousel is created (over 2,200 entries on this title build).
    if s.u32(s.ptr(slots)? + 0x80)? != SCREEN {
        return None;
    }
    REGISTRY.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(r) = cache.as_ref()
            && (r.context, r.slots, r.count) == (context, slots, count)
            && NAMES.iter().enumerate().all(|(i, n)| {
                r.fields[i].is_some_and(|index| widget(s, r, index, TEXT, *n).is_some())
            })
        {
            return Some(r.fields);
        }
        let mut r = Registry {
            context,
            slots,
            count,
            fields: [None; 3],
            list: 0,
            images: Vec::new(),
        };
        for i in 0..count {
            let Some(w) = s.ptr(slots + i * 8) else {
                continue;
            };
            if s.u32(w + 0x80) != Some(SCREEN) || s.u32(w + 0x130) != Some(i as u32) {
                continue;
            }
            let class = s.ptr(w)?;
            let name = s.u32(w + 0x134)?;
            if class == s.host.base + TEXT {
                if let Some(f) = NAMES.iter().position(|n| *n == name)
                    && r.fields[f].replace(i).is_some()
                {
                    return None;
                }
            } else if class == s.host.base + LIST && name == 0x01d5b133 {
                r.list = i;
            } else if class == s.host.base + IMAGE && name == 0xfdfa48e7 {
                r.images.push(i);
            }
        }
        r.fields[0]?;
        let fields = r.fields;
        *cache = Some(r);
        Some(fields)
    })
}
#[derive(Clone, Copy, Default)]
struct Tile {
    rect: Rect,
    clip: Rect,
    selected: bool,
    visible: bool,
    at: u64,
}
fn visible(s: &Services, mut w: usize, root: usize) -> bool {
    // The native UI forwards +0x155 to its render object's visibility setter
    // (0x591980 / 0x5915b0). Layout and app activation alone do not imply
    // visibility: the radio carousel remains allocated behind the weapon menu.
    for _ in 0..64 {
        if s.u8(w + 0x155) != Some(1) {
            return false;
        }
        if w == root {
            return true;
        }
        let Some(parent) = s.ptr(w + 0x70) else {
            return false;
        };
        w = parent;
    }
    false
}
fn tile(s: &Services, r: &Registry) -> Option<Tile> {
    let list = widget(s, r, r.list, LIST, 0x01d5b133)?;
    // The live unlocked stations plus two wraparound cells.
    if s.u32(list + 0x1c4)? != crate::title::unlocked_count(s)? + 2 {
        return None;
    }
    let viewport = s.ptr(list + 0x70)?;
    if s.ptr(viewport)? != s.host.base + 0x6311690 {
        return None;
    }
    let clip = Rect::read(s, viewport)?;
    let scroll = Rect::read(s, list)?;
    let root = Rect::read(s, r.context + 0x18)?;
    let mut empty = None;
    for index in &r.images {
        let w = widget(s, r, *index, IMAGE, 0xfdfa48e7)?;
        // This private station is the only broadcast icon with no texture
        // binding. An absent/ambiguous binding fails closed.
        if s.u64(w + 0x178)? != 0 {
            continue;
        }
        let content = s.ptr(w + 0x70)?;
        let cell = s.ptr(content + 0x70)?;
        if s.ptr(cell + 0x70) != Some(list) {
            continue;
        }
        if empty.replace((w, content)).is_some() {
            return None;
        }
    }
    let (image, content) = empty?;
    let mut rect = Rect::read(s, content)?;
    // Children retain their layout origin while the carousel scrolls its list.
    rect.x += scroll.x - clip.x;
    rect.y += scroll.y - clip.y;
    let selected = (rect.x + rect.w * 0.5 - (clip.x + clip.w * 0.5)).abs() < 2.;
    Some(Tile {
        rect: rect.normalized(root)?,
        clip: clip.normalized(root)?,
        selected,
        visible: visible(s, image, r.context + 0x18),
        at: now(),
    })
}
pub fn selected(s: &Services, context: usize) -> Option<bool> {
    REGISTRY.with(|r| {
        let r = r.borrow();
        let r = r.as_ref()?;
        (r.context == context).then_some(())?;
        Some(tile(s, r)?.selected)
    })
}
pub fn update(s: &Services, context: usize) -> Option<bool> {
    let tile = REGISTRY.with(|r| {
        let r = r.borrow();
        let r = r.as_ref()?;
        (r.context == context).then_some(())?;
        tile(s, r)
    });
    if let Ok(mut art) = ART.try_lock() {
        art.tile = tile.unwrap_or_default();
    }
    tile.map(|t| t.selected)
}
struct Art {
    upcoming: [[u8; 256]; 3],
    playing: bool,
    routed: bool,
    volume: u8,
    revision: u64,
    bytes: Vec<u8>,
    uploaded: Option<u64>,
    cover: bool,
    logo: bool,
    flags: u32,
    tile: Tile,
}
impl Art {
    fn image_key(&self) -> u64 {
        if radio_on(self.flags) && self.cover {
            COVER_KEY
        } else {
            LOGO_KEY
        }
    }
}
static ART: Mutex<Art> = Mutex::new(Art {
    upcoming: [[0; 256]; 3],
    playing: false,
    routed: false,
    volume: 100,
    revision: 0,
    bytes: Vec::new(),
    uploaded: None,
    cover: false,
    logo: false,
    flags: 0,
    tile: Tile {
        rect: Rect {
            x: 0.,
            y: 0.,
            w: 0.,
            h: 0.,
        },
        clip: Rect {
            x: 0.,
            y: 0.,
            w: 0.,
            h: 0.,
        },
        selected: false,
        visible: false,
        at: 0,
    },
});
static ACTIVE_UNTIL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub fn controls_active() -> bool {
    now() < ACTIVE_UNTIL.load(Ordering::Relaxed)
}
pub fn publish(runtime: *mut c_void, info: Option<&Info>, flags: u32, volume: u8) {
    use crate::backend::FOCUSED;
    let active = radio_on(flags) && flags & (WHEEL | FOCUSED | PAUSED) == WHEEL | FOCUSED;
    ACTIVE_UNTIL.store(
        if active { now() + 200_000_000 } else { 0 },
        Ordering::Relaxed,
    );
    let Ok(mut art) = ART.try_lock() else { return };
    art.flags = flags;
    art.volume = volume;
    if let Some(i) = info {
        art.upcoming = i.upcoming;
        art.playing = i.playing != 0;
        art.routed = i.status.starts_with(b"Sonora audio routed\0");
    }
    // Retain the cache for power-on, but show the logo while powered off.
    if !radio_on(flags) {
        return;
    }
    let Some(info) = info else { return };
    if art.revision == info.artwork_revision {
        return;
    }
    art.revision = info.artwork_revision;
    art.bytes.clear();
    if info.title[0] == 0 && info.artist[0] == 0 {
        return;
    }
    let n = unsafe { spotify_radio_artwork(runtime, art.revision, std::ptr::null_mut(), 0) };
    if n == 0 || n > 4 * 1024 * 1024 {
        return;
    }
    let mut bytes = vec![0; n];
    if unsafe { spotify_radio_artwork(runtime, art.revision, bytes.as_mut_ptr(), n) } == n {
        art.bytes = bytes;
    }
}
pub extern "C" fn draw(o: &Overlay) {
    let _ = std::panic::catch_unwind(|| {
        let Ok(_life) = LIFETIME.try_read() else {
            return;
        };
        if HOOK_GATE.load(Ordering::Acquire) == 0 {
            return;
        }
        let Ok(mut art) = ART.try_lock() else { return };
        if art.flags & (WHEEL | PAUSED) != WHEEL
            || !art.tile.visible
            || art.tile.at == 0
            || now().saturating_sub(art.tile.at) > 200_000_000
        {
            return;
        }
        let mut w = 0;
        let mut h = 0;
        unsafe {
            if !art.logo {
                art.logo = (o.image_load_memory)(
                    o.ctx,
                    LOGO_KEY,
                    LOGO.as_ptr(),
                    LOGO.len(),
                    &mut w,
                    &mut h,
                ) != 0;
            }
            if art.uploaded != Some(art.revision) {
                (o.image_release_memory)(o.ctx, COVER_KEY);
                art.cover = !art.bytes.is_empty()
                    && (o.image_load_memory)(
                        o.ctx,
                        COVER_KEY,
                        art.bytes.as_ptr(),
                        art.bytes.len(),
                        &mut w,
                        &mut h,
                    ) != 0;
                art.uploaded = Some(art.revision);
            }
            let r = art.tile.rect;
            let c = art.tile.clip;
            (o.push_clip)(
                o.ctx,
                c.x * o.width,
                c.y * o.height,
                c.w * o.width,
                c.h * o.height,
            );
            (o.image_draw_memory)(
                o.ctx,
                art.image_key(),
                r.x * o.width,
                r.y * o.height,
                r.w * o.width,
                r.h * o.height,
                1.,
                1.,
                1.,
                1.,
                0,
            );
            (o.pop_clip)(o.ctx);
            if art.tile.selected && radio_on(art.flags) {
                panel(o, &art);
            }
        }
    });
}

fn panel(o: &Overlay, art: &Art) {
    use pengvin_mod::hud::Utf8;
    let unit = (o.height / 1080.).min(o.width / 1600.);
    if unit <= 0. {
        return;
    }
    let x = o.width - 428. * unit;
    let y = o.height * 0.13;
    unsafe {
        (o.rect)(
            o.ctx,
            x,
            y,
            388. * unit,
            266. * unit,
            0.035,
            0.033,
            0.075,
            0.94,
            14. * unit,
        );
        let label = |s: &str, left: f32, top: f32, size: f32, accent: bool| {
            let mut w = 0.;
            let mut h = 0.;
            (o.measure)(o.ctx, Utf8::new("Mg"), 1., &mut w, &mut h);
            let scale = size * unit / h.max(1.);
            let (r, g, b) = if accent {
                (0.48, 0.93, 0.86)
            } else {
                (0.98, 0.97, 1.)
            };
            let mut end = s.len();
            let mut val = s.to_owned();
            loop {
                (o.measure)(o.ctx, Utf8::new(&val), scale, &mut w, &mut h);
                if w <= (368. - left) * unit || end == 0 {
                    break;
                }
                end = s[..end].char_indices().next_back().map_or(0, |i| i.0);
                val = format!("{}…", &s[..end]);
            }
            (o.text)(
                o.ctx,
                x + left * unit,
                y + top * unit,
                Utf8::new(&val),
                scale,
                r,
                g,
                b,
                1.,
                0,
            );
        };
        label(
            if art.routed {
                "SONORA    /    UP NEXT"
            } else {
                "SONORA    /    AUDIO NOT ROUTED"
            },
            20.,
            15.,
            18.,
            true,
        );
        for (i, row) in art.upcoming.iter().enumerate() {
            let raw = &row[..row.iter().position(|v| *v == 0).unwrap_or(row.len())];
            if raw.is_empty() {
                if i == 0 {
                    label("Queue unavailable or empty", 20., 52., 19., false);
                }
                break;
            }
            let top = 50. + i as f32 * 30.;
            label(&format!("0{}", i + 1), 20., top, 17., true);
            label(&String::from_utf8_lossy(raw), 56., top, 19., false);
        }
        (o.rect)(
            o.ctx,
            x + 20. * unit,
            y + 147. * unit,
            348. * unit,
            unit,
            1.,
            1.,
            1.,
            0.22,
            0.,
        );
        label("J / X   Previous       L / B   Next", 20., 160., 18., false);
        label(
            if art.playing {
                "K / Y   Pause"
            } else {
                "K / Y   Play"
            },
            20.,
            188.,
            18.,
            true,
        );
        label("[ / ]   Y + X / Y + B", 20., 217., 17., false);
        label(&format!("Vol  {}%", art.volume), 276., 217., 17., true);
        (o.rect)(
            o.ctx,
            x + 20. * unit,
            y + 245. * unit,
            348. * unit,
            4. * unit,
            1.,
            1.,
            1.,
            0.22,
            2. * unit,
        );
        if art.volume > 0 {
            (o.rect)(
                o.ctx,
                x + 20. * unit,
                y + 245. * unit,
                348. * unit * f32::from(art.volume) / 100.,
                4. * unit,
                0.48,
                0.93,
                0.86,
                1.,
                2. * unit,
            );
        }
    }
}
