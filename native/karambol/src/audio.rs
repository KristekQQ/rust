//! Short, non-musical impact transients. The real-time callback only mixes
//! precomputed samples and consumes one atomic peak per contact type.
#[cfg(target_os = "android")]
use ndk::audio::{
    AudioCallbackResult, AudioFormat, AudioPerformanceMode, AudioStream, AudioStreamBuilder,
    AudioUsage,
};
use std::sync::{
    atomic::{AtomicU32, Ordering},
    Arc,
};

const N: usize = 3360;
const RATE: i32 = 48000;
#[derive(Clone, Copy)]
pub enum Sound {
    Tip,
    Ball,
    Rail,
    Cloth,
}
type Peaks = Arc<[AtomicU32; 4]>;
pub struct Audio {
    peaks: Peaks,
    #[cfg(target_os = "android")]
    _stream: Option<AudioStream>,
}
impl Audio {
    pub fn new() -> Self {
        let peaks = Arc::new(std::array::from_fn(|_| AtomicU32::new(0)));
        #[cfg(target_os = "android")]
        let _stream = open(peaks.clone())
            .map_err(|e| log::warn!("AAudio: {e}"))
            .ok();
        Self {
            peaks,
            #[cfg(target_os = "android")]
            _stream,
        }
    }
    pub fn hit(&self, sound: Sound, speed: f32) {
        let gain = (speed / 3.3).clamp(0., 1.).sqrt();
        self.peaks[sound as usize].fetch_max(gain.to_bits(), Ordering::Relaxed);
    }
}
struct Mixer {
    peaks: Peaks,
    samples: [Vec<f32>; 4],
    voices: [(usize, f32); 4],
}
impl Mixer {
    fn new(peaks: Peaks) -> Self {
        let samples = [
            (610., 1860., 86.),
            (1340., 3240., 147.),
            (167., 438., 58.),
            (104., 277., 81.),
        ]
        .map(|(low, high, decay)| {
            let mut rng = 3217u32;
            (0..N)
                .map(|i| {
                    let t = i as f32 / RATE as f32;
                    let phase = std::f32::consts::TAU * t;
                    rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
                    let noise = rng as f32 / u32::MAX as f32 - 0.5;
                    0.32 * (low * phase).sin() * (-t * decay).exp()
                        + 0.28 * (high * phase).sin() * (-t * decay * 2.).exp()
                        + noise * 0.68 * (-t * 680.).exp()
                })
                .collect()
        });
        Self {
            peaks,
            samples,
            voices: [(N, 0.); 4],
        }
    }
    fn mix(&mut self, out: &mut [f32]) {
        out.fill(0.);
        for i in 0..self.voices.len() {
            let gain = f32::from_bits(self.peaks[i].swap(0, Ordering::Relaxed));
            if gain > 0. {
                self.voices[i] = (0, gain);
            }
            let (cursor, volume) = &mut self.voices[i];
            for v in out.iter_mut().take(N - *cursor) {
                *v = (*v + self.samples[i][*cursor] * *volume).clamp(-1., 1.);
                *cursor += 1;
            }
        }
    }
}
#[cfg(target_os = "android")]
fn open(peaks: Peaks) -> Result<AudioStream, ndk::audio::AudioError> {
    let mut mixer = Mixer::new(peaks);
    let stream = AudioStreamBuilder::new()?
        .channel_count(1)
        .sample_rate(RATE)
        .format(AudioFormat::PCM_Float)
        .performance_mode(AudioPerformanceMode::LowLatency)
        .usage(AudioUsage::Game)
        .data_callback(Box::new(move |_, dst, frames| {
            // AAudio supplies exactly 'frames' writable mono f32 samples for this callback.
            if frames > 0 && !dst.is_null() {
                mixer.mix(unsafe {
                    std::slice::from_raw_parts_mut(dst.cast::<f32>(), frames as usize)
                });
            }
            AudioCallbackResult::Continue
        }))
        .open_stream()?;
    stream.request_start()?;
    Ok(stream)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn impacts_are_distinct_bounded_and_decay_to_silence() {
        let a = Audio::new();
        let mut m = Mixer::new(a.peaks.clone());
        let mut prev = vec![0.; N];
        for kind in [Sound::Tip, Sound::Ball, Sound::Rail, Sound::Cloth] {
            let mut buf = vec![0.; N];
            a.hit(kind, 3.);
            m.mix(&mut buf);
            assert_ne!(buf, prev);
            assert!(buf.iter().all(|v| v.abs() <= 1.));
            assert!(buf[N - 100..].iter().all(|v| v.abs() < 0.01));
            prev = buf;
        }
        m.mix(&mut prev);
        assert!(prev.iter().all(|v| *v == 0.));
    }
}
