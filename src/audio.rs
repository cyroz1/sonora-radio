// SPDX-License-Identifier: GPL-3.0-or-later
use crate::Services;
use std::sync::atomic::{AtomicU8, Ordering};
struct OutputBuffer {
    samples: [f32; 16384],
    gain: f32,
}
impl OutputBuffer {
    fn apply(&mut self, data: &[f32], volume: u8) -> &[f32] {
        let target = f32::from(volume.min(100)) / 100.;
        // Ramp over at most 5 ms, with the same gain for each stereo pair.
        let frames = (data.len() / 2).min(240);
        let start = self.gain;
        for (i, pair) in data.as_chunks::<2>().0.iter().enumerate() {
            let gain = if i + 1 >= frames {
                target
            } else {
                start + (target - start) * (i + 1) as f32 / frames as f32
            };
            self.samples[i * 2] = pair[0] * gain;
            self.samples[i * 2 + 1] = pair[1] * gain;
        }
        self.gain = target;
        &self.samples[..data.len()]
    }
}
use std::{ffi::c_void, sync::Mutex};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Output {
    context: *mut c_void,
    write: unsafe extern "C" fn(*mut c_void, *const f32, usize) -> usize,
    flush: unsafe extern "C" fn(*mut c_void),
}
// The C backend borrows this box until its joined destruction completes.
pub struct Audio {
    services: &'static Services,
    handle: u32,
    lock: Mutex<OutputBuffer>,
    volume: AtomicU8,
}
impl Audio {
    pub fn open(services: &'static Services) -> Option<Box<Self>> {
        Some(Box::new(Self {
            services,
            handle: services.streams.open(48000, 2, 1.)?,
            lock: Mutex::new(OutputBuffer {
                samples: [0.; 16384],
                gain: 1.,
            }),
            volume: AtomicU8::new(100),
        }))
    }
    pub fn set_volume(&self, level: u8) {
        self.volume.store(level, Ordering::Relaxed);
    }
    pub fn output(&self) -> Output {
        Output {
            context: (self as *const Self).cast_mut().cast(),
            write,
            flush,
        }
    }
}
impl Drop for Audio {
    fn drop(&mut self) {
        self.services.streams.close(self.handle);
    }
}
unsafe extern "C" fn write(context: *mut c_void, data: *const f32, len: usize) -> usize {
    if context.is_null() || data.is_null() || len > 16384 || !len.is_multiple_of(2) {
        return 0;
    }
    let audio = unsafe { &*context.cast::<Audio>() };
    let mut buffer = audio.lock.lock().unwrap_or_else(|e| e.into_inner());
    // Bound latency after device stalls; never replay an old vehicle's audio.
    if audio.services.streams.queued(audio.handle) > 1920 {
        unsafe {
            (audio.services.audio.stream_flush)(audio.services.audio.ctx, audio.handle);
        }
    }
    let samples = unsafe { std::slice::from_raw_parts(data, len) };
    audio.services.streams.write(
        audio.handle,
        buffer.apply(samples, audio.volume.load(Ordering::Relaxed)),
    )
}
unsafe extern "C" fn flush(context: *mut c_void) {
    if context.is_null() {
        return;
    }
    let audio = unsafe { &*context.cast::<Audio>() };
    let _lock = audio.lock.lock().unwrap_or_else(|e| e.into_inner());
    unsafe {
        (audio.services.audio.stream_flush)(audio.services.audio.ctx, audio.handle);
    }
}

#[test]
fn final_stereo_level() {
    let mut b = OutputBuffer {
        samples: [0.; 16384],
        gain: 1.,
    };
    let data = [0.8, -0.4].repeat(480);
    for level in [100, 50, 0, 100] {
        let gain = level as f32 / 100.;
        let out = b.apply(&data, level);
        assert!(
            out[480..]
                .chunks_exact(2)
                .all(|s| s == [0.8 * gain, -0.4 * gain])
        );
    }
}
