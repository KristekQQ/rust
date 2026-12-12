//! Precomputed shot and pan sounds share one nonblocking Android audio mixer.

use serde::Serialize;
use std::{
    collections::VecDeque,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const EVENT_LIMIT: usize = 64;
const EVENT_LIFETIME: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
enum Cue {
    Shot,
    Pan,
}

#[derive(Clone, Copy, Serialize)]
struct AudioEvent {
    id: u64,
    at: u64,
    kind: Cue,
    gain: f32,
    pan: f32,
}

#[derive(Serialize)]
pub(crate) struct AudioSnapshot {
    epoch: String,
    events: Vec<AudioEvent>,
}

pub(crate) fn unix_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub(crate) struct WakeAudio {
    epoch: String,
    latest: u64,
    events: VecDeque<(Instant, AudioEvent)>,
    #[cfg(target_os = "android")]
    output: android::OutputWorker,
}

impl WakeAudio {
    pub(crate) fn new() -> Self {
        let started_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        Self {
            epoch: format!("{}-{started_at}", std::process::id()),
            latest: 0,
            events: VecDeque::with_capacity(EVENT_LIMIT),
            #[cfg(target_os = "android")]
            output: android::OutputWorker::new(),
        }
    }

    pub(crate) fn trigger(&mut self, pan: f32) {
        self.play(Cue::Shot, pan, 1.);
    }

    pub(crate) fn pan_strike(&mut self, pan: f32, grams: f32) {
        self.play(Cue::Pan, pan, (0.50 + grams / 1350.).min(1.35));
    }

    fn play(&mut self, kind: Cue, pan: f32, gain: f32) {
        if !pan.is_finite() {
            return;
        }
        let fired = Instant::now();
        let pan = pan.clamp(-1., 1.);
        self.latest += 1;
        let event = AudioEvent {
            id: self.latest,
            at: unix_millis(),
            kind,
            gain,
            pan,
        };
        if self.events.len() == EVENT_LIMIT {
            self.events.pop_front();
        }
        self.events.push_back((fired, event));
        #[cfg(target_os = "android")]
        self.output.send(kind, pan, gain, fired);
    }

    pub(crate) fn snapshot(&self) -> AudioSnapshot {
        self.snapshot_at(Instant::now())
    }

    fn snapshot_at(&self, now: Instant) -> AudioSnapshot {
        AudioSnapshot {
            epoch: self.epoch.clone(),
            events: self
                .events
                .iter()
                .filter(|(fired, _)| now.duration_since(*fired) <= EVENT_LIFETIME)
                .map(|(_, event)| *event)
                .collect(),
        }
    }

    pub(super) fn clear(&self) {
        // Clear in-flight playback. Already emitted events still belong to this session.
        #[cfg(target_os = "android")]
        self.output.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cue_history_survives_coalescing_and_expires() {
        let mut audio = WakeAudio::new();
        let epoch = audio.snapshot().epoch;
        for _ in 0..EVENT_LIMIT {
            audio.trigger(-0.4);
        }
        audio.pan_strike(0.65, 1350.);
        audio.clear();

        let snapshot = audio.snapshot();
        assert_eq!(snapshot.epoch, epoch);
        assert_eq!(snapshot.events.len(), EVENT_LIMIT);
        assert_eq!(snapshot.events[0].id, 2);
        assert_eq!(snapshot.events[0].gain, 1.);
        let last = snapshot.events.last().unwrap();
        assert_eq!(last.id, EVENT_LIMIT as u64 + 1);
        assert_eq!(last.gain, 1.35);
        assert_eq!(last.pan, 0.65);
        assert_eq!(audio.snapshot().events.last().unwrap().id, last.id);
        assert!(audio
            .snapshot_at(Instant::now() + EVENT_LIFETIME + Duration::from_millis(1))
            .events
            .is_empty());
    }
}

#[cfg(any(target_os = "android", test))]
mod pcm {
    use super::Cue;
    use std::f32::consts::{FRAC_PI_4, TAU};

    pub(super) const SAMPLE_RATE: usize = 48_000;
    const DURATION: f32 = 0.34;
    const VOICES: usize = 4;

    fn smoothstep(start: f32, end: f32, time: f32) -> f32 {
        let x = ((time - start) / (end - start)).clamp(0.0, 1.0);
        x * x * (3.0 - 2.0 * x)
    }

    fn synthesize() -> Vec<f32> {
        let mut random = 0x63ac_9df1_u32;
        let (mut air_low, mut air_high) = (0.0, 0.0);
        let (mut sweep_phase, mut pressure_phase) = (0.0, 0.0);
        (0..(SAMPLE_RATE as f32 * DURATION) as usize)
            .map(|i| {
                let t = i as f32 / SAMPLE_RATE as f32;
                // The high rush drops rapidly as the wake passes the listener.
                let passing = smoothstep(0.023, 0.104, t);
                let receding = smoothstep(0.10, 0.29, t);
                let sweep_hz = 990.0 - 580.0 * passing - 130.0 * receding;
                sweep_phase += TAU * sweep_hz / SAMPLE_RATE as f32;
                let sweep = sweep_phase.sin() + 0.27 * (1.51 * sweep_phase).sin();
                let sweep_env = smoothstep(0.0, 0.026, t) * (1.0 - smoothstep(0.054, 0.225, t));

                // Band-limited turbulence fades to a darker trail.
                random ^= random << 13;
                random ^= random >> 17;
                random ^= random << 5;
                let noise = (random >> 8) as f32 / 8_388_608.0 - 1.0;
                air_high += (0.46 - 0.36 * passing) * (noise - air_high);
                air_low += (0.049 - 0.035 * passing) * (noise - air_low);
                let air_env = smoothstep(0.0, 0.019, t) * (1.0 - smoothstep(0.041, DURATION, t));

                let pressure_hz = 117.0 - 59.0 * smoothstep(0.006, 0.160, t);
                pressure_phase += TAU * pressure_hz / SAMPLE_RATE as f32;
                let pressure = pressure_phase.sin() + 0.22 * (2.0 * pressure_phase).sin();
                let pressure_env = smoothstep(0.0, 0.011, t) * (1.0 - smoothstep(0.024, 0.184, t));

                0.074 * sweep * sweep_env
                    + 0.37 * (air_high - air_low) * air_env
                    + 0.125 * pressure * pressure_env
            })
            .collect()
    }

    fn pan_clip() -> Vec<f32> {
        (0..(SAMPLE_RATE as f32 * 0.30) as usize)
            .map(|i| {
                let t = i as f32 / SAMPLE_RATE as f32;
                let phase = TAU * t;
                let attack = (t / 0.002).min(1.);
                attack
                    * (0.29 * (phase * 118.).sin() * (-33. * t).exp()
                        + 0.16 * (phase * 463.).sin() * (-21. * t).exp()
                        + 0.065 * (phase * 1171.).sin() * (-36. * t).exp())
            })
            .collect()
    }

    struct Voice {
        index: usize,
        left: f32,
        right: f32,
    }

    pub(super) struct Mixer {
        clip: Vec<f32>,
        pan_clip: Vec<f32>,
        voices: [Option<Voice>; VOICES + 1],
    }

    impl Mixer {
        pub(super) fn new() -> Self {
            Self {
                clip: synthesize(),
                pan_clip: pan_clip(),
                voices: std::array::from_fn(|_| None),
            }
        }

        pub(super) fn trigger(&mut self, cue: Cue, pan: f32, gain: f32) {
            let slot = match cue {
                Cue::Shot => self.voices[..VOICES].iter_mut().find(|slot| slot.is_none()),
                Cue::Pan => Some(&mut self.voices[VOICES]),
            };
            if let Some(slot) = slot {
                let angle = FRAC_PI_4 * (1. + 0.85 * pan.clamp(-1., 1.));
                *slot = Some(Voice {
                    index: 0,
                    left: gain * angle.cos(),
                    right: gain * angle.sin(),
                });
            }
        }

        pub(super) fn clear(&mut self) {
            self.voices.fill_with(|| None);
        }

        pub(super) fn render(&mut self, output: &mut [f32]) {
            output.fill(0.0);
            for (i, slot) in self.voices.iter_mut().enumerate() {
                if let Some(voice) = slot {
                    let clip = if i == VOICES {
                        &self.pan_clip
                    } else {
                        &self.clip
                    };
                    let tail = &clip[voice.index..];
                    let samples = tail.len().min(output.len() / 2);
                    for (frame, sample) in output.chunks_exact_mut(2).zip(tail) {
                        frame[0] += sample * voice.left;
                        frame[1] += sample * voice.right;
                    }
                    voice.index += samples;
                    if voice.index == clip.len() {
                        *slot = None;
                    }
                }
            }
            for sample in output {
                // Keep headroom even when a burst overlaps every voice.
                *sample = 0.8 * *sample / (1.0 + sample.abs());
            }
        }
    }
}

#[cfg(target_os = "android")]
mod android {
    use super::{
        pcm::{Mixer, SAMPLE_RATE},
        Cue,
    };
    use std::{
        ffi::c_void,
        ptr,
        sync::{
            atomic::{AtomicBool, AtomicU32, Ordering},
            mpsc::{sync_channel, Receiver, SyncSender},
            Arc,
        },
        thread::{self, JoinHandle},
        time::{Duration, Instant},
    };

    const STALE_SHOT: Duration = Duration::from_millis(120);
    const BLOCK_FRAMES: usize = 192;
    const AAUDIO_OUTPUT: i32 = 0;
    const AAUDIO_PCM_FLOAT: i32 = 2;
    const AAUDIO_LOW_LATENCY: i32 = 12;
    const AAUDIO_GAME: i32 = 14;

    struct Sound {
        cue: Cue,
        gain: f32,
        pan: f32,
        generation: u32,
        fired: Instant,
    }

    #[derive(Default)]
    struct Control {
        stop: AtomicBool,
        generation: AtomicU32,
    }

    pub(super) struct OutputWorker {
        commands: SyncSender<Sound>,
        control: Arc<Control>,
        worker: Option<JoinHandle<()>>,
    }

    impl OutputWorker {
        pub(super) fn new() -> Self {
            let (commands, receiver) = sync_channel(8);
            let control = Arc::new(Control::default());
            let worker_control = Arc::clone(&control);
            let worker = thread::Builder::new()
                .name("bird-hunt-wake-audio".into())
                .spawn(move || run(receiver, worker_control))
                .map_err(|error| log::warn!("Bird Hunt audio worker: {error}"))
                .ok();
            Self {
                commands,
                control,
                worker,
            }
        }

        pub(super) fn send(&self, cue: Cue, pan: f32, gain: f32, fired: Instant) {
            let _ = self.commands.try_send(Sound {
                cue,
                gain,
                pan,
                generation: self.control.generation.load(Ordering::Relaxed),
                fired,
            });
        }

        pub(super) fn clear(&self) {
            self.control.generation.fetch_add(1, Ordering::Release);
        }
    }

    impl Drop for OutputWorker {
        fn drop(&mut self) {
            self.control.stop.store(true, Ordering::Release);
            if let Some(worker) = self.worker.take() {
                worker.thread().unpark();
                let _ = worker.join();
            }
        }
    }

    fn run(commands: Receiver<Sound>, control: Arc<Control>) {
        let mut mixer = Mixer::new();
        let mut generation = 0;
        let mut samples = [0.0; BLOCK_FRAMES * 2];
        let mut output = None;
        let mut retry = Duration::from_millis(100);
        while !control.stop.load(Ordering::Acquire) {
            if output.is_none() {
                match Output::open() {
                    Ok(stream) => output = Some(stream),
                    Err(error) => {
                        log::warn!("Bird Hunt AAudio: {error}");
                        thread::park_timeout(retry);
                        retry = (retry * 2).min(Duration::from_secs(2));
                        continue;
                    }
                }
            }
            let current = control.generation.load(Ordering::Acquire);
            if current != generation {
                generation = current;
                mixer.clear();
            }
            // Bound both work and queue size, even if the game thread refills while we drain.
            for shot in commands.try_iter().take(8) {
                if shot.generation == generation && shot.fired.elapsed() <= STALE_SHOT {
                    mixer.trigger(shot.cue, shot.pan, shot.gain);
                }
            }
            mixer.render(&mut samples);
            if let Some(stream) = &output {
                match stream.write(&samples, &control.stop) {
                    Ok(()) => retry = Duration::from_millis(100),
                    Err(error) => {
                        log::warn!("Bird Hunt AAudio: {error}");
                        output = None;
                        mixer.clear();
                        thread::park_timeout(retry);
                        retry = (retry * 2).min(Duration::from_secs(2));
                    }
                }
            }
        }
    }

    #[repr(C)]
    struct Builder {
        _opaque: [u8; 0],
    }

    #[repr(C)]
    struct Stream {
        _opaque: [u8; 0],
    }

    // Uses the same blocking output approach as native/neon/src/audio.rs.
    #[link(name = "aaudio")]
    unsafe extern "C" {
        fn AAudio_createStreamBuilder(builder: *mut *mut Builder) -> i32;
        fn AAudioStreamBuilder_delete(builder: *mut Builder) -> i32;
        fn AAudioStreamBuilder_setDirection(builder: *mut Builder, value: i32);
        fn AAudioStreamBuilder_setFormat(builder: *mut Builder, value: i32);
        fn AAudioStreamBuilder_setChannelCount(builder: *mut Builder, value: i32);
        fn AAudioStreamBuilder_setSampleRate(builder: *mut Builder, value: i32);
        fn AAudioStreamBuilder_setPerformanceMode(builder: *mut Builder, value: i32);
        fn AAudioStreamBuilder_setUsage(builder: *mut Builder, value: i32);
        fn AAudioStreamBuilder_openStream(builder: *mut Builder, stream: *mut *mut Stream) -> i32;
        fn AAudioStream_getFormat(stream: *mut Stream) -> i32;
        fn AAudioStream_getChannelCount(stream: *mut Stream) -> i32;
        fn AAudioStream_getSampleRate(stream: *mut Stream) -> i32;
        fn AAudioStream_getFramesPerBurst(stream: *mut Stream) -> i32;
        fn AAudioStream_setBufferSizeInFrames(stream: *mut Stream, frames: i32) -> i32;
        fn AAudioStream_requestStart(stream: *mut Stream) -> i32;
        fn AAudioStream_write(
            stream: *mut Stream,
            data: *const c_void,
            frames: i32,
            timeout: i64,
        ) -> i32;
        fn AAudioStream_close(stream: *mut Stream) -> i32;
    }

    struct Output(*mut Stream);

    impl Output {
        fn open() -> Result<Self, String> {
            // All AAudio handles stay on this thread and are closed on every exit path.
            unsafe {
                let mut builder = ptr::null_mut();
                let status = AAudio_createStreamBuilder(&mut builder);
                if status < 0 || builder.is_null() {
                    return Err(format!("builder {status}"));
                }
                AAudioStreamBuilder_setDirection(builder, AAUDIO_OUTPUT);
                AAudioStreamBuilder_setFormat(builder, AAUDIO_PCM_FLOAT);
                AAudioStreamBuilder_setChannelCount(builder, 2);
                AAudioStreamBuilder_setSampleRate(builder, SAMPLE_RATE as i32);
                AAudioStreamBuilder_setPerformanceMode(builder, AAUDIO_LOW_LATENCY);
                AAudioStreamBuilder_setUsage(builder, AAUDIO_GAME);
                let mut stream = ptr::null_mut();
                let status = AAudioStreamBuilder_openStream(builder, &mut stream);
                AAudioStreamBuilder_delete(builder);
                if status < 0 || stream.is_null() {
                    return Err(format!("open {status}"));
                }
                let output = Self(stream);
                if AAudioStream_getFormat(stream) != AAUDIO_PCM_FLOAT
                    || AAudioStream_getChannelCount(stream) != 2
                    || AAudioStream_getSampleRate(stream) != SAMPLE_RATE as i32
                {
                    return Err("unexpected PCM format".into());
                }
                let burst = AAudioStream_getFramesPerBurst(stream);
                if burst > 0 {
                    AAudioStream_setBufferSizeInFrames(stream, 2 * burst);
                }
                let status = AAudioStream_requestStart(stream);
                if status < 0 {
                    return Err(format!("start {status}"));
                }
                log::info!("Bird Hunt AAudio started: {SAMPLE_RATE} Hz stereo");
                Ok(output)
            }
        }

        fn write(&self, samples: &[f32], stop: &AtomicBool) -> Result<(), String> {
            let mut frames = 0;
            let deadline = Instant::now() + Duration::from_millis(30);
            while frames < samples.len() / 2 && !stop.load(Ordering::Acquire) {
                let remaining = samples.len() / 2 - frames;
                let timeout_ns = deadline
                    .saturating_duration_since(Instant::now())
                    .as_nanos();
                if timeout_ns == 0 {
                    return Err("write timed out".into());
                }
                // `frames` is in stereo frames. The slice remains valid for the blocking write.
                let written = unsafe {
                    AAudioStream_write(
                        self.0,
                        samples[frames * 2..].as_ptr().cast(),
                        remaining as i32,
                        timeout_ns as i64,
                    )
                };
                if written <= 0 || written as usize > remaining {
                    return Err(format!("write {written}"));
                }
                frames += written as usize;
            }
            Ok(())
        }
    }

    impl Drop for Output {
        fn drop(&mut self) {
            unsafe { AAudioStream_close(self.0) };
        }
    }
}
