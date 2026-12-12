use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, ErrorKind, Write},
    net::{IpAddr, SocketAddr, TcpStream},
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use webgpu_wasm::scene::SceneManager;

use crate::{
    app::wake_audio::{unix_millis, AudioSnapshot},
    floor::FloorState,
    round::{BOLT_COUNT, COUNT},
};

const INTERVAL: Duration = Duration::from_millis(50);
const IO_TIMEOUT: Duration = Duration::from_millis(500);
const RETRY_DELAY: Duration = Duration::from_secs(1);

#[derive(Serialize)]
pub(crate) struct Pose {
    position: [f32; 3],
    rotation: [f32; 3],
    scale: [f32; 3],
}

impl Pose {
    pub(crate) fn read(scene: &SceneManager, id: u32) -> Option<Self> {
        let transform = scene.objects().get(&id)?.transform;
        Some(Self {
            position: transform.position.to_array(),
            rotation: transform.rotation.to_array(),
            scale: transform.scale.to_array(),
        })
    }

    pub(crate) fn visible(scene: &SceneManager, id: u32) -> Option<Self> {
        Self::read(scene, id).filter(|pose| pose.position[1] > -5.)
    }
}

#[derive(Serialize)]
pub(crate) struct BirdPose {
    #[serde(flatten)]
    pub(crate) pose: Pose,
    pub(crate) frame: usize,
    pub(crate) mirrored: bool,
}

#[derive(Serialize)]
pub(crate) struct CaughtBird {
    pub(crate) id: u32,
    pub(crate) index: usize,
    pub(crate) frame: usize,
    pub(crate) pose: Pose,
    pub(crate) flag: Option<Pose>,
}

#[derive(Serialize)]
pub(crate) struct ScaleLabel {
    pub(crate) text: String,
    pub(crate) pose: Option<Pose>,
}

#[derive(Serialize)]
pub(crate) struct ScaleLabels {
    pub(crate) caption: ScaleLabel,
    pub(crate) mass: ScaleLabel,
    pub(crate) protein: ScaleLabel,
    pub(crate) fat: ScaleLabel,
    pub(crate) carbs: ScaleLabel,
    pub(crate) score: ScaleLabel,
    #[serde(rename = "receipt.0.title")]
    pub(crate) receipt_0_title: ScaleLabel,
    #[serde(rename = "receipt.0.detail")]
    pub(crate) receipt_0_detail: ScaleLabel,
    #[serde(rename = "receipt.1.title")]
    pub(crate) receipt_1_title: ScaleLabel,
    #[serde(rename = "receipt.1.detail")]
    pub(crate) receipt_1_detail: ScaleLabel,
}

#[derive(Serialize)]
pub(crate) struct ScaleText {
    pub(crate) version: u8,
    pub(crate) font: &'static str,
    pub(crate) labels: ScaleLabels,
}

#[derive(Serialize)]
pub(crate) struct MillScaleState {
    pub(crate) pan: Option<Pose>,
    pub(crate) needle: Option<Pose>,
    pub(crate) totals: [f32; 4],
    pub(crate) caught: Vec<CaughtBird>,
    pub(crate) text: ScaleText,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SceneState {
    pub(crate) head: [f32; 16],
    pub(crate) floor: Option<FloorState>,
    pub(crate) seconds: f32,
    pub(crate) intro_cue: i32,
    pub(crate) handoff_progress: f32,
    pub(crate) score: u32,
    pub(crate) best: u32,
    pub(crate) played: bool,
    pub(crate) result_shown: bool,
    pub(crate) rotor_angle: f32,
    pub(crate) shutters: [Option<Pose>; 2],
    pub(crate) birds: [Option<BirdPose>; COUNT],
    pub(crate) bonus: Option<Pose>,
    pub(crate) bonus_time: Option<f32>,
    pub(crate) blasters: [Option<Pose>; 2],
    pub(crate) bolts: [Option<Pose>; BOLT_COUNT],
    pub(crate) ammo: [u8; 2],
    pub(crate) unlimited_seconds: f32,
    pub(crate) scale: MillScaleState,
    pub(crate) audio: AudioSnapshot,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Sample {
    version: u8,
    sampled_at: u64,
    #[serde(flatten)]
    state: SceneState,
}

impl From<SceneState> for Sample {
    fn from(state: SceneState) -> Self {
        Self {
            version: 1,
            sampled_at: unix_millis(),
            state,
        }
    }
}

#[derive(Deserialize)]
struct Config {
    host: IpAddr,
    port: u16,
    token: String,
}

impl Config {
    fn get(path: &Path) -> Result<Option<Self>, String> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.to_string()),
        };
        // Do not log parsing diagnostics containing private file contents.
        let config: Self = serde_json::from_slice(&bytes).map_err(|_| "invalid observer config")?;
        if config.port == 0
            || config.token.len() != 32
            || !config.token.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            return Err("invalid observer port or token".into());
        }
        Ok(Some(config))
    }

    fn connect(&self) -> io::Result<TcpStream> {
        let mut stream =
            TcpStream::connect_timeout(&SocketAddr::new(self.host, self.port), IO_TIMEOUT)?;
        stream.set_write_timeout(Some(IO_TIMEOUT))?;
        stream.set_nodelay(true)?;
        writeln!(stream, "SBV1 {}", self.token)?;
        Ok(stream)
    }
}

type Mailbox = Arc<Mutex<Option<Sample>>>;

pub(crate) struct Observer {
    latest: Mailbox,
    stopping: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    next: Instant,
}

impl Observer {
    pub(crate) fn load(path: Option<&Path>) -> Option<Self> {
        match path {
            None => None,
            Some(path) => match Config::get(path).and_then(|config| {
                config
                    .map(Self::start)
                    .transpose()
                    .map_err(|error| error.to_string())
            }) {
                Ok(observer) => observer,
                Err(error) => {
                    log::warn!("Slot Birds observer disabled: {error}");
                    None
                }
            },
        }
    }

    fn start(config: Config) -> io::Result<Self> {
        let latest = Mailbox::default();
        let stopping = Arc::new(AtomicBool::new(false));
        let worker_latest = Arc::clone(&latest);
        let worker_stop = Arc::clone(&stopping);
        let worker = thread::Builder::new()
            .name("slot-birds-observer".into())
            .spawn(move || {
                run(config, worker_latest, worker_stop);
            })?;
        Ok(Self {
            latest,
            stopping,
            worker: Some(worker),
            next: Instant::now(),
        })
    }

    pub(crate) fn publish(&mut self, now: Instant, capture: impl FnOnce() -> SceneState) {
        if now < self.next {
            return;
        }
        if let Ok(mut slot) = self.latest.try_lock() {
            *slot = Some(capture().into());
            self.next = now + INTERVAL;
            if let Some(worker) = &self.worker {
                worker.thread().unpark();
            }
        }
    }
}

impl Drop for Observer {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            worker.thread().unpark();
            let _ = worker.join();
        }
    }
}

fn run(config: Config, latest: Mailbox, stopping: Arc<AtomicBool>) {
    let mut stream = None;
    let mut retry_at = Instant::now();
    let mut line = Vec::new();
    while !stopping.load(Ordering::Relaxed) {
        let wait = retry_at.saturating_duration_since(Instant::now());
        if !wait.is_zero() {
            thread::park_timeout(wait);
            continue;
        }
        let sample = latest
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take();
        let Some(sample) = sample else {
            thread::park();
            continue;
        };
        if stream.is_none() {
            match config.connect() {
                Ok(connection) => stream = Some(connection),
                Err(_) => {
                    retry_at = Instant::now() + RETRY_DELAY;
                    continue;
                }
            }
        }
        line.clear();
        let result = serde_json::to_writer(&mut line, &sample)
            .map_err(io::Error::other)
            .and_then(|()| {
                line.push(b'\n');
                stream.as_mut().unwrap().write_all(&line)
            });
        if let Err(error) = result {
            log::debug!("Slot Birds observer reconnecting: {error}");
            stream = None;
            retry_at = Instant::now() + RETRY_DELAY;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::BufRead, net::TcpListener};

    #[test]
    fn publisher_sends_authenticated_scene_on_loopback() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let token = "0123456789abcdef0123456789abcdef";
        let mut observer = Observer::start(Config {
            host: addr.ip(),
            port: addr.port(),
            token: token.into(),
        })
        .unwrap();
        let pose = Pose {
            position: [1., 2., -3.],
            rotation: [0., 0.1, 0.2],
            scale: [1.; 3],
        };
        let mut birds = std::array::from_fn(|_| None);
        birds[4] = Some(BirdPose {
            pose,
            frame: 6,
            mirrored: true,
        });
        let label = |text: &str| ScaleLabel {
            text: text.into(),
            pose: None,
        };
        let mut audio = crate::app::wake_audio::WakeAudio::new();
        audio.trigger(-0.4);
        audio.pan_strike(0.65, 270.);
        observer.publish(Instant::now(), || SceneState {
            head: glam::Mat4::IDENTITY.to_cols_array(),
            floor: None,
            seconds: 85.,
            intro_cue: -1,
            handoff_progress: 0.,
            score: 3,
            best: 5,
            played: true,
            result_shown: false,
            rotor_angle: 0.4,
            shutters: [None, None],
            birds,
            bonus: None,
            bonus_time: None,
            blasters: [None, None],
            bolts: std::array::from_fn(|_| None),
            ammo: [3, 5],
            unlimited_seconds: 0.,
            audio: audio.snapshot(),
            scale: MillScaleState {
                pan: None,
                needle: None,
                totals: [15., 3., 1., 0.],
                caught: vec![],
                text: ScaleText {
                    version: 1,
                    font: "pixel",
                    labels: ScaleLabels {
                        caption: label("WEIGHT"),
                        mass: label("0.02 KG"),
                        protein: label("1 G"),
                        fat: label("0 G"),
                        carbs: label("3 G"),
                        score: label("3"),
                        receipt_0_title: label("DUCK 0.015 KG  +3 PTS"),
                        receipt_0_detail: label("3 BASE"),
                        receipt_1_title: label(""),
                        receipt_1_detail: label(""),
                    },
                },
            },
        });
        let until = Instant::now() + Duration::from_secs(2);
        let stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(error) if error.kind() == ErrorKind::WouldBlock && Instant::now() < until => {
                    thread::sleep(Duration::from_millis(5));
                }
                Err(error) => panic!("observer did not connect: {error}"),
            }
        };
        stream.set_read_timeout(Some(IO_TIMEOUT)).unwrap();
        let mut reader = io::BufReader::new(stream);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert_eq!(line, format!("SBV1 {token}\n"));
        line.clear();
        reader.read_line(&mut line).unwrap();
        let message: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(message["version"], 1);
        let sampled_at = message["sampledAt"].as_u64().unwrap();
        assert!(sampled_at > 0);
        assert!(!message["audio"]["epoch"].as_str().unwrap().is_empty());
        let events = message["audio"]["events"].as_array().unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0]["kind"], "shot");
        assert_eq!(events[0]["id"], 1);
        assert_eq!(events[0]["gain"], 1.);
        assert_eq!(events[1]["kind"], "pan");
        assert_eq!(events[1]["id"], 2);
        assert!((events[1]["gain"].as_f64().unwrap() - 0.7).abs() < 1e-6);
        assert!((events[1]["pan"].as_f64().unwrap() - 0.65).abs() < 1e-6);
        assert!(events[1]["at"].as_u64().unwrap() <= sampled_at);
        assert_eq!(
            message["head"],
            serde_json::json!(glam::Mat4::IDENTITY.to_cols_array())
        );
        assert_eq!(message["introCue"], -1);
        assert_eq!(message["scale"]["text"]["font"], "pixel");
        assert_eq!(message["scale"]["text"]["version"], 1);
        assert_eq!(message["scale"]["text"]["labels"]["score"]["text"], "3");
        assert_eq!(
            message["scale"]["text"]["labels"]["receipt.0.detail"]["text"],
            "3 BASE"
        );
        assert_eq!(
            message["scale"]["text"]["labels"]["receipt.1.title"]["text"],
            ""
        );
        assert_eq!(message["birds"][4]["frame"], 6);
        assert_eq!(message["birds"][4]["mirrored"], true);
        assert_eq!(
            message["birds"][4]["position"],
            serde_json::json!([1., 2., -3.])
        );
        assert!(message["birds"][5].is_null());
        assert_eq!(
            message["scale"]["totals"],
            serde_json::json!([15., 3., 1., 0.])
        );
    }
}
