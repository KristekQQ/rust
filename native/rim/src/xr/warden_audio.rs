//! Belfry audio. The OpenXR thread publishes poses; the worker owns AAudio and PCM.
use glam::{Mat4, Vec3};
use std::ffi::c_void;
use std::ptr;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const RATE: usize = 48_000;
const BLOCK: usize = 384;
// Two contacts in the warden's 7.2 m gait cycle (src/rim_pose.rs).
const STEP_METRES: f32 = 3.6;

#[derive(Clone, Copy)]
struct Frame {
    ear: Vec3,
    right: Vec3,
    boss: Vec3,
    travel: f32,
    collapsed: u32,
}

#[derive(Default)]
struct Input {
    frame: Option<Frame>,
    epoch: u32,
    stop: bool,
}

pub(super) struct WardenAudio {
    input: Arc<Mutex<Input>>,
    worker: Option<JoinHandle<()>>,
}

impl WardenAudio {
    pub(super) fn new() -> Self {
        let input = Arc::new(Mutex::new(Input::default()));
        let copy = input.clone();
        let worker = thread::Builder::new()
            .name("warden-audio".into())
            .spawn(move || playback(copy))
            .map_err(|error| log::warn!("Could not start Belfry audio worker: {error}"))
            .ok();
        Self { input, worker }
    }

    pub(super) fn update(&self, head: Mat4, (boss, travel, collapsed): (Vec3, f32, u32)) {
        if !head.is_finite() || !boss.is_finite() || !travel.is_finite() {
            self.pause();
            return;
        }
        let Some(worker) = &self.worker else { return };
        // The worker never holds this lock while generating PCM or calling AAudio.
        self.input.lock().unwrap().frame = Some(Frame {
            ear: head.w_axis.truncate(),
            right: head.x_axis.truncate().normalize_or_zero(),
            boss,
            travel,
            collapsed,
        });
        worker.thread().unpark();
    }

    pub(super) fn pause(&self) {
        let Some(worker) = &self.worker else { return };
        let mut input = self.input.lock().unwrap();
        if input.frame.take().is_some() {
            input.epoch = input.epoch.wrapping_add(1);
            worker.thread().unpark();
        }
    }
}

impl Drop for WardenAudio {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            self.input.lock().unwrap().stop = true;
            worker.thread().unpark();
            let _ = worker.join();
        }
    }
}

fn playback(input: Arc<Mutex<Input>>) {
    let mut mixer = Mixer::new();
    let mut stream = None;
    let mut retry = Instant::now();
    let mut epoch = 0;
    let mut block = [0.; BLOCK * 2];
    loop {
        let (frame, generation, stop) = {
            let input = input.lock().unwrap();
            (input.frame, input.epoch, input.stop)
        };
        if stop {
            return;
        }
        if epoch != generation {
            epoch = generation;
            stream = None;
            mixer.reset();
        }
        let Some(frame) = frame else {
            thread::park();
            continue;
        };
        if stream.is_none() {
            let remaining = retry.saturating_duration_since(Instant::now());
            if !remaining.is_zero() {
                thread::park_timeout(remaining);
                continue;
            }
            match Stream::open() {
                Ok(opened) => stream = Some(opened),
                Err(error) => {
                    log::warn!("Belfry AAudio unavailable: {error}");
                    retry = Instant::now() + Duration::from_secs(2);
                    continue;
                }
            }
        }

        mixer.render(frame, &mut block);
        if let Err(error) = stream.as_ref().unwrap().write(&block) {
            log::warn!("Belfry AAudio write: {error}");
            stream = None;
            mixer.reset();
            retry = Instant::now() + Duration::from_secs(2);
        }
    }
}

#[derive(Clone, Copy)]
enum Sound {
    LeftStep,
    RightStep,
    Roar,
    Collapse,
}

impl Sound {
    fn distance(self) -> f32 {
        match self {
            Self::LeftStep | Self::RightStep => 19.,
            Self::Roar => 32.,
            Self::Collapse => 28.,
        }
    }
}

struct Voice {
    pcm: Vec<f32>,
    cursor: usize,
    origin: Vec3,
    gain: [f32; 2],
}

impl Voice {
    fn new(sound: Sound) -> Self {
        let pcm = synthesize(sound);
        Self {
            cursor: pcm.len(),
            pcm,
            origin: Vec3::ZERO,
            gain: [0.; 2],
        }
    }

    fn ring(&mut self, origin: Vec3) {
        self.cursor = 0;
        self.origin = origin;
        self.gain = [0.; 2];
    }
}

struct Mixer {
    voices: [Voice; 4],
    previous: Option<Frame>,
    roar_wait: f32,
}

impl Mixer {
    const SOUNDS: [Sound; 4] = [
        Sound::LeftStep,
        Sound::RightStep,
        Sound::Roar,
        Sound::Collapse,
    ];

    fn new() -> Self {
        Self {
            voices: Self::SOUNDS.map(Voice::new),
            previous: None,
            roar_wait: 0.,
        }
    }

    fn reset(&mut self) {
        self.previous = None;
        self.roar_wait = 0.;
        for voice in &mut self.voices {
            voice.cursor = voice.pcm.len();
        }
    }

    fn render(&mut self, frame: Frame, block: &mut [f32; BLOCK * 2]) {
        block.fill(0.);
        if let Some(prev) = self.previous {
            if frame.travel < prev.travel || frame.collapsed < prev.collapsed {
                self.reset();
            } else {
                let step = (frame.travel / STEP_METRES) as u32;
                if step > (prev.travel / STEP_METRES) as u32 {
                    self.voices[step as usize % 2].ring(frame.boss);
                }
                if frame.collapsed > prev.collapsed {
                    // One impact layers several masonry breaks, even when blocks fall together.
                    self.voices[Sound::Collapse as usize].ring(frame.boss);
                }
                if self.roar_wait <= 0. && frame.travel > prev.travel {
                    self.voices[Sound::Roar as usize].ring(frame.boss + Vec3::Y * 4.);
                    self.roar_wait = 7.0 + 1.8 * (frame.travel * 0.17).sin();
                }
            }
        }
        self.previous = Some(frame);
        self.roar_wait -= BLOCK as f32 / RATE as f32;
        // The throat moves with the warden. Impact tails stay at the original position.
        self.voices[Sound::Roar as usize].origin = frame.boss + Vec3::Y * 4.;
        for (voice, sound) in self.voices.iter_mut().zip(Self::SOUNDS) {
            let delta = voice.origin - frame.ear;
            let distance = delta.length();
            let attenuation = 1. / (1. + (distance / sound.distance()).powi(2));
            let pan = delta.normalize_or_zero().dot(frame.right) * 0.85;
            let target = [1. - pan, 1. + pan].map(|ear| (0.5 * ear).sqrt() * attenuation);
            for (stereo, &pcm) in block.chunks_exact_mut(2).zip(&voice.pcm[voice.cursor..]) {
                for ear in 0..2 {
                    voice.gain[ear] += (target[ear] - voice.gain[ear]) * 0.006;
                    stereo[ear] += pcm * voice.gain[ear];
                }
                voice.cursor += 1;
            }
        }
        for sample in block {
            *sample = 0.82 * *sample / (1. + sample.abs());
        }
    }
}

fn synthesize(sound: Sound) -> Vec<f32> {
    use std::f32::consts::TAU;
    let (length, seed) = match sound {
        Sound::LeftStep => (0.57, 589),
        Sound::RightStep => (0.61, 1103),
        Sound::Roar => (1.70, 811),
        Sound::Collapse => (1.78, 1597),
    };
    let mut rng = seed as u32;
    let (mut bass, mut grit, mut phase) = (0., 0., 0.);
    (0..(length * RATE as f32) as usize)
        .map(|index| {
            let t = index as f32 / RATE as f32;
            rng ^= rng << 13;
            rng ^= rng >> 17;
            rng ^= rng << 5;
            let white = (rng >> 8) as f32 / 8_388_608. - 1.;
            bass += (white - bass) * 0.027;
            grit += (white - grit) * 0.17;
            let value = match sound {
                Sound::LeftStep | Sound::RightStep => {
                    let pitch = if seed == 589 { 68. } else { 77. };
                    let body = (TAU * (pitch * t + 3.2 * (1. - (-t * 13.).exp()))).sin();
                    let stone = (TAU * 153. * t).sin() * (-t * 17.).exp();
                    body * 0.46 * (-t * 8.).exp()
                        + stone * 0.14
                        + 0.39 * grit * (-t * 24.).exp()
                        + 0.5 * bass * (-t * 6.).exp()
                }
                Sound::Roar => {
                    let pitch = 42. + 36. * (-t * 1.6).exp() + 6. * (TAU * 4.7 * t).sin();
                    phase += TAU * pitch / RATE as f32;
                    let mouth = (phase + 2. * phase.sin()).sin();
                    let throat = (phase * 2.).sin() * 0.17 + mouth * 0.30;
                    let rasp = grit * (0.44 + 0.42 * phase.sin().max(0.));
                    let envelope =
                        (t / 0.25).min(1.).powf(1.7) * ((length - t) / 0.83).min(1.).powi(2);
                    (throat + rasp + 0.55 * bass) * envelope * 0.76
                }
                Sound::Collapse => {
                    let mut rubble = bass * 1.5 * (-t * 2.15).exp();
                    rubble += grit * 0.7 * (-t * 2.7).exp();
                    for (at, weight) in [(0., 0.76), (0.11, 0.6), (0.28, 0.46), (0.49, 0.31)] {
                        if t >= at {
                            let fall = t - at;
                            let rock =
                                (TAU * (51. * fall + 2.1 * (1. - (-fall * 18.).exp()))).sin();
                            rubble += weight
                                * (fall * 550.).min(1.)
                                * (rock * 0.49 + grit * 1.1 + (white - grit) * 0.21)
                                * (-fall * 13.).exp();
                        }
                    }
                    rubble * 0.72
                }
            };
            value * (t * 350.).min(1.) * ((length - t) * 15.).min(1.)
        })
        .collect()
}

type AAudio = *mut c_void;
struct Stream(AAudio);

#[link(name = "aaudio")]
extern "C" {
    fn AAudio_createStreamBuilder(builder: *mut AAudio) -> i32;
    fn AAudioStreamBuilder_delete(builder: AAudio) -> i32;
    fn AAudioStreamBuilder_setDirection(builder: AAudio, direction: i32);
    fn AAudioStreamBuilder_setFormat(builder: AAudio, format: i32);
    fn AAudioStreamBuilder_setChannelCount(builder: AAudio, channels: i32);
    fn AAudioStreamBuilder_setSampleRate(builder: AAudio, rate: i32);
    fn AAudioStreamBuilder_setPerformanceMode(builder: AAudio, mode: i32);
    fn AAudioStreamBuilder_setUsage(builder: AAudio, usage: i32);
    fn AAudioStreamBuilder_openStream(builder: AAudio, stream: *mut AAudio) -> i32;
    fn AAudioStream_getFormat(stream: AAudio) -> i32;
    fn AAudioStream_getChannelCount(stream: AAudio) -> i32;
    fn AAudioStream_getSampleRate(stream: AAudio) -> i32;
    fn AAudioStream_getFramesPerBurst(stream: AAudio) -> i32;
    fn AAudioStream_setBufferSizeInFrames(stream: AAudio, frames: i32) -> i32;
    fn AAudioStream_requestStart(stream: AAudio) -> i32;
    fn AAudioStream_write(stream: AAudio, pcm: *const c_void, frames: i32, timeout: i64) -> i32;
    fn AAudioStream_close(stream: AAudio) -> i32;
}

impl Stream {
    fn open() -> Result<Self, String> {
        const PCM_FLOAT: i32 = 2;
        // The builder and stream stay on the worker; no platform callbacks use Rust data.
        unsafe {
            let mut builder = ptr::null_mut();
            let status = AAudio_createStreamBuilder(&mut builder);
            if status < 0 || builder.is_null() {
                return Err(format!("builder {status}"));
            }
            AAudioStreamBuilder_setDirection(builder, 0); // OUTPUT
            AAudioStreamBuilder_setFormat(builder, PCM_FLOAT);
            AAudioStreamBuilder_setChannelCount(builder, 2);
            AAudioStreamBuilder_setSampleRate(builder, RATE as i32);
            AAudioStreamBuilder_setPerformanceMode(builder, 12); // LOW_LATENCY
            AAudioStreamBuilder_setUsage(builder, 14); // GAME
            let mut stream = ptr::null_mut();
            let status = AAudioStreamBuilder_openStream(builder, &mut stream);
            AAudioStreamBuilder_delete(builder);
            if status < 0 || stream.is_null() {
                return Err(format!("open {status}"));
            }
            let output = Self(stream);
            if AAudioStream_getFormat(stream) != PCM_FLOAT
                || AAudioStream_getChannelCount(stream) != 2
                || AAudioStream_getSampleRate(stream) != RATE as i32
            {
                return Err("unsupported PCM format".into());
            }
            let burst = AAudioStream_getFramesPerBurst(stream);
            if burst > 0 {
                AAudioStream_setBufferSizeInFrames(stream, burst * 3);
            }
            let status = AAudioStream_requestStart(stream);
            if status < 0 {
                return Err(format!("start {status}"));
            }
            log::info!("Belfry AAudio started at {RATE} Hz stereo");
            Ok(output)
        }
    }

    fn write(&self, block: &[f32]) -> Result<(), i32> {
        let mut samples = block;
        let deadline = Instant::now() + Duration::from_millis(32);
        while !samples.is_empty() {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(0);
            }
            let frames = (samples.len() / 2) as i32;
            let written = unsafe {
                AAudioStream_write(
                    self.0,
                    samples.as_ptr().cast(),
                    frames,
                    remaining.as_nanos() as i64,
                )
            };
            if written <= 0 || written > frames {
                return Err(written);
            }
            samples = &samples[written as usize * 2..];
        }
        Ok(())
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        unsafe { AAudioStream_close(self.0) };
    }
}
