use std::collections::VecDeque;

use glam::{EulerRot, Quat, Vec3};
use webgpu_wasm::{
    render::renderer::SceneRenderer,
    scene::{RenderOptions, SceneManager},
};

use crate::round::{
    golden, species_points, BirdCatch, Mask, Round, COUNT, SPECIES, SPENT_BIRD_FRAME, SPIN_SECONDS,
};

const ORIGIN: Vec3 = Vec3::new(-2.05, -0.035, -7.20);
const YAW: f32 = -0.10;
const PAN: Vec3 = Vec3::new(0., 1.755, -0.075);
const PAN_TILT: f32 = 0.34;
const NEEDLE_PIVOT: Vec3 = Vec3::new(0., 1.025, 0.317);
const NEEDLE_TRAVEL: f32 = 103. * std::f32::consts::PI / 180.;
const MAX_GRAMS: f32 = 165_000.;
const SETTLE_SECONDS: f32 = 0.9;
const NUTRIENTS: [(&str, usize); 3] = [("PROTEIN", 2), ("FAT", 3), ("CARBS", 1)];
const SCORE_X: f32 = -1.38;
const SCORE_Z: f32 = 0.247;
const RECEIPT_Y: [[f32; 2]; 2] = [[0.968, 0.868], [0.756, 0.656]];
const RECEIPT_SLIDE: f32 = 0.18;
const CONTACT_REVEAL: f32 = 0.065;
const SCORE_PUNCH: f32 = 0.18;
const SCORE_GOLD: [f32; 3] = [1., 0.80, 0.45];
const SCORE_CREAM: [f32; 3] = [0.97, 0.91, 0.75];

fn world(local: Vec3) -> Vec3 {
    ORIGIN + Quat::from_rotation_y(YAW) * local
}

fn pan_position(offset: Vec3, dip: f32, pitch: f32) -> Vec3 {
    world(PAN - Vec3::Y * dip + Quat::from_rotation_x(pitch) * offset)
}

fn grams(value: f32) -> String {
    let tenths = (value * 10.).round() as u32;
    if tenths % 10 == 0 {
        format!("{} G", tenths / 10)
    } else {
        format!("{}.{} G", tenths / 10, tenths % 10)
    }
}

fn turn(from: f32, to: f32, factor: f32) -> f32 {
    let (sin, cos) = (to - from).sin_cos();
    from + factor * sin.atan2(cos)
}

fn smoothstep(value: f32) -> f32 {
    let t = value.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

const SCALE_FONT: &str = "pixel";

struct DisplayText {
    id: u32,
    text: String,
}

impl DisplayText {
    fn set(&mut self, scene: &mut SceneManager, text: &str) -> Result<(), String> {
        if self.text != text {
            scene.update_font3d_text(self.id, text, "{}")?;
            self.text.clear();
            self.text.push_str(text);
        }
        Ok(())
    }

    fn snapshot(&self, scene: &SceneManager) -> crate::observer::ScaleLabel {
        crate::observer::ScaleLabel {
            text: self.text.clone(),
            pose: crate::observer::Pose::read(scene, self.id),
        }
    }
}

fn display(
    scene: &mut SceneManager,
    font: u32,
    text: &str,
    position: Vec3,
    size: f32,
    width: f32,
    color: [f32; 3],
    emission: f32,
    align: &str,
) -> Result<DisplayText, String> {
    let style = serde_json::json!({
        "size": size, "maxWidth": width, "color": color, "align": align, "sideIntensity": 0.72,
    });
    let id = scene.add_font3d_text(font, text, &style.to_string())?;
    scene.set_object_transform(id, world(position), Vec3::Y * YAW, Vec3::new(1., 1., 0.18));
    scene.set_render_options(
        id,
        RenderOptions {
            is_static: true,
            casts_shadow: false,
            receives_shadow: false,
            ..Default::default()
        },
    );
    scene.set_emission(id, emission);
    Ok(DisplayText {
        id,
        text: text.into(),
    })
}

#[derive(Clone, Copy)]
struct Receipt {
    index: usize,
    grams: u32,
    base_points: u32,
    points: u32,
    curve_percent: u32,
}

impl From<BirdCatch> for Receipt {
    fn from(catch: BirdCatch) -> Self {
        Self {
            index: catch.index,
            grams: catch.nutrition[0] as u32,
            base_points: catch.base_points,
            points: catch.points,
            curve_percent: catch.curve_percent,
        }
    }
}

impl Receipt {
    fn lines(self) -> [String; 2] {
        let species = crate::round::catalog::name(self.index);
        let gold = golden(self.index);
        let prefix = if gold { "GOLD " } else { "" };

        let bird = species_points(self.index);
        let range = self.base_points - bird;
        let mut detail = format!("{bird} BASE");
        if range > 0 {
            detail.push_str(&format!(" +{range} RANGE"));
        }
        if gold {
            detail.push_str(&format!(
                " / GOLD {}X",
                crate::round::catalog::gold_multiplier()
            ));
        }
        if self.curve_percent != 100 {
            let curve = format!(
                "{}.{:02}",
                self.curve_percent / 100,
                self.curve_percent % 100
            );
            let curve = curve.trim_end_matches('0').trim_end_matches('.');
            detail.push_str(&format!(" / CURVE {curve}X"));
        }
        let kg = self.grams as f32 / 1000.;
        [
            format!("{prefix}{species} {kg} KG  +{} PTS", self.points),
            detail,
        ]
    }
}

struct ShownReceipt {
    receipt: Receipt,
    appeared: f32,
}

struct ScoreBoard {
    total: DisplayText,
    shown_score: u32,
    rows: [[DisplayText; 2]; 2],
    sliding: [bool; 2],
    receipts: [Option<ShownReceipt>; 2],
    receipts_changed: bool,
    score_pulse: Option<f32>,
}

impl ScoreBoard {
    fn new(scene: &mut SceneManager, font: u32) -> Result<Self, String> {
        display(
            scene,
            font,
            "SCORE",
            Vec3::new(SCORE_X, 1.318, SCORE_Z),
            0.085,
            1.18,
            SCORE_CREAM,
            0.45,
            "center",
        )?;
        let total = display(
            scene,
            font,
            "0",
            Vec3::new(SCORE_X, 1.133, SCORE_Z),
            0.17,
            1.18,
            SCORE_GOLD,
            0.60,
            "center",
        )?;
        let receipt_row = |scene: &mut SceneManager, [title_y, detail_y]: [f32; 2]| {
            let title = display(
                scene,
                font,
                "",
                Vec3::new(SCORE_X, title_y, SCORE_Z),
                0.090,
                1.23,
                SCORE_CREAM,
                0.48,
                "center",
            )?;
            let detail = display(
                scene,
                font,
                "",
                Vec3::new(SCORE_X, detail_y, SCORE_Z),
                0.077,
                1.23,
                SCORE_GOLD,
                0.42,
                "center",
            )?;
            Ok::<_, String>([title, detail])
        };
        Ok(Self {
            total,
            shown_score: 0,
            rows: [
                receipt_row(scene, RECEIPT_Y[0])?,
                receipt_row(scene, RECEIPT_Y[1])?,
            ],
            sliding: [false; 2],
            receipts: [None, None],
            receipts_changed: false,
            score_pulse: None,
        })
    }

    fn set_score(&mut self, scene: &mut SceneManager, score: u32) -> Result<(), String> {
        if self.shown_score != score {
            self.total.set(scene, &score.to_string())?;
            self.shown_score = score;
        }
        Ok(())
    }

    fn reveal(&mut self, catch: BirdCatch, now: f32) {
        self.receipts[1] = self.receipts[0].take();
        self.receipts[0] = Some(ShownReceipt {
            receipt: catch.into(),
            appeared: now,
        });
        self.receipts_changed = true;
        self.score_pulse = Some(now);
    }

    fn result_ready(&self, now: f32) -> bool {
        self.receipts[0]
            .as_ref()
            .is_none_or(|last| now >= last.appeared + RECEIPT_SLIDE + 1.)
    }

    fn tick(&mut self, scene: &mut SceneManager, now: f32) -> Result<(), String> {
        if let Some(started) = self.score_pulse {
            let progress = ((now - started) / SCORE_PUNCH).clamp(0., 1.);
            let punch = 1. + 0.12 * (1. - progress).powi(2);
            scene.set_object_transform(
                self.total.id,
                world(Vec3::new(SCORE_X, 1.133 - 0.085 * (punch - 1.), SCORE_Z)),
                Vec3::Y * YAW,
                Vec3::new(punch, punch, 0.18),
            );
            if progress == 1. {
                self.score_pulse = None;
            }
        }
        let promoted = std::mem::take(&mut self.receipts_changed);
        for (i, shown) in self.receipts.iter().enumerate() {
            let Some(shown) = shown else {
                continue;
            };
            if promoted {
                for (label, line) in self.rows[i].iter_mut().zip(shown.receipt.lines()) {
                    label.set(scene, &line)?;
                }
            }
            if promoted || self.sliding[i] {
                let progress = ((now - shown.appeared) / RECEIPT_SLIDE).clamp(0., 1.);
                let x = SCORE_X + 0.10 * (1. - smoothstep(progress));
                for (label, y) in self.rows[i].iter().zip(RECEIPT_Y[i]) {
                    scene.set_object_position(label.id, world(Vec3::new(x, y, SCORE_Z)));
                }
                self.sliding[i] = progress < 1.;
            }
        }
        Ok(())
    }

    fn show_haul(&mut self, scene: &mut SceneManager, round: &Round) -> Result<(), String> {
        let kg = format!(
            "{}.{:03}",
            round.haul_grams / 1_000,
            round.haul_grams % 1_000
        );
        let kg = kg.trim_end_matches('0').trim_end_matches('.');
        let lines = [
            [
                format!("HAUL {kg} KG"),
                format!("HAUL BONUS +{} PTS", round.haul_bonus()),
            ],
            [round.haul_verdict().into(), "1 PT PER 100 G".into()],
        ];
        for (i, row) in lines.into_iter().enumerate() {
            for ((label, line), y) in self.rows[i].iter_mut().zip(row).zip(RECEIPT_Y[i]) {
                label.set(scene, &line)?;
                scene.set_object_position(label.id, world(Vec3::new(SCORE_X, y, SCORE_Z)));
            }
        }
        Ok(())
    }

    fn reset(&mut self, scene: &mut SceneManager) -> Result<(), String> {
        self.set_score(scene, 0)?;
        self.receipts = [None, None];
        self.receipts_changed = false;
        self.score_pulse = None;
        scene.set_object_transform(
            self.total.id,
            world(Vec3::new(SCORE_X, 1.133, SCORE_Z)),
            Vec3::Y * YAW,
            Vec3::new(1., 1., 0.18),
        );
        for label in self.rows.iter_mut().flatten() {
            label.set(scene, "")?;
        }
        self.sliding = [false; 2];
        Ok(())
    }
}

// The atlas pose is a flat mesh. Sample the opaque silhouette so transparent
// margins cannot make the settled model appear to hover above the brass.
fn spent_silhouette(mask: &Mask) -> Vec<Vec3> {
    let width = mask.width / 4;
    let height = mask.height / 4;
    let col = (SPENT_BIRD_FRAME % 4) * width;
    let row = (SPENT_BIRD_FRAME / 4) * height;
    let mut support = Vec::new();
    for y in (0..height).step_by(5) {
        let alpha = &mask.alpha[(row + y) * mask.width + col..][..width];
        let Some(left) = alpha.iter().position(|&a| a >= 128) else {
            continue;
        };
        let right = alpha.iter().rposition(|&a| a >= 128).unwrap();
        for x in [left, (left + right) / 2, right] {
            support.push(Vec3::new(
                (x as f32 + 0.5) / width as f32 - 0.5,
                0.5 - (y as f32 + 0.5) / height as f32,
                0.,
            ));
        }
    }
    support
}

fn bowl_surface(radius: f32) -> f32 {
    // Measured along the inner profile of the shared mill-scale-pan asset.
    const PROFILE: [(f32, f32); 7] = [
        (0.119, 0.001),
        (0.295, 0.005),
        (0.408, 0.032),
        (0.509, 0.087),
        (0.593, 0.149),
        (0.611, 0.171),
        (0.645, 0.171),
    ];
    let radius = radius.clamp(PROFILE[0].0, PROFILE[6].0);
    for pair in PROFILE.windows(2) {
        let [(inner, low), (outer, high)] = [pair[0], pair[1]];
        if radius <= outer {
            return low + (high - low) * (radius - inner) / (outer - inner);
        }
    }
    PROFILE[6].1
}

fn bowl_support(silhouette: &[Vec3], offset: Vec3, rotation: Vec3, size: f32) -> f32 {
    let tilted_pan = Quat::from_rotation_y(YAW) * Quat::from_rotation_x(PAN_TILT);
    let bird = Quat::from_euler(EulerRot::YXZ, rotation.y, rotation.x, rotation.z);
    let basis = tilted_pan.inverse() * bird;
    silhouette
        .iter()
        .fold(bowl_surface(offset.x.hypot(offset.z)), |base, point| {
            let p = basis * (*point * size);
            let radius = (offset.x + p.x).hypot(offset.z + p.z);
            if radius <= 0.645 {
                base.max(bowl_surface(radius) - p.y)
            } else {
                base
            }
        })
}

fn pile_support(bird: &PanBird, pile: &[PanBird]) -> Vec3 {
    let base = bird.offset;
    let height = pile.iter().fold(base.y, |height, existing| {
        let gap = base - existing.offset;
        let reach = 0.30 * (bird.size + existing.size);
        let overlap = (1. - gap.x.hypot(gap.z) / reach).max(0.);
        let supported_height = existing.offset.y + 0.16 * existing.size + 0.13 * bird.size;
        height.max(base.y + overlap * (supported_height - base.y).max(0.))
    });
    base.with_y(height.min(base.y + 0.24))
}

fn transfer_position(start: Vec3, target: Vec3, arc: f32, drop: f32, t: f32) -> Vec3 {
    if t <= 0.8 {
        let q = 1. - (1. - t / 0.8).powf(1.66);
        start.lerp(target + Vec3::Y * drop, q) + Vec3::Y * (std::f32::consts::PI * q).sin() * arc
    } else {
        let falling = (t - 0.8) / 0.2;
        target + Vec3::Y * drop * (1. - falling * falling).max(0.)
    }
}

struct PanBird {
    id: u32,
    index: usize,
    offset: Vec3,
    rotation: Vec3,
    size: f32,
}

struct Transfer {
    bird: PanBird,
    flag: u32,
    start: Vec3,
    start_rotation: Vec3,
    start_scale: Vec3,
    duration: f32,
    arc: f32,
    drop: f32,
}

struct Incoming {
    catch: BirdCatch,
    slot: usize,
    started: f32,
    transfer: Option<Transfer>,
}

pub(super) struct MillScale {
    pan: u32,
    needle: u32,
    flag_source: u32,
    caption: DisplayText,
    mass: DisplayText,
    nutrients: [DisplayText; 3],
    score_board: ScoreBoard,
    clock: f32,
    last_impact: f32,
    spring_cos: f32,
    spring_sin: f32,
    needle_grams: f32,
    totals: [f32; 4],
    presented_points: u32,
    best_curve: u32,
    silhouettes: [Vec<Vec3>; SPECIES],
    reveals: VecDeque<(f32, BirdCatch)>,
    incoming: Vec<Incoming>,
    pile: Vec<PanBird>,
    finished: bool,
    result_shown: bool,
}

impl MillScale {
    pub(super) fn new(
        renderer: &mut SceneRenderer,
        read: &dyn Fn(&str) -> Result<Vec<u8>, String>,
        masks: &[Mask],
    ) -> Result<Self, String> {
        let body = super::load_model(renderer, "mill-scale-body.gltf", read)?.0;
        let pan = super::load_model(renderer, "mill-scale-pan.gltf", read)?.0;
        let needle = super::load_model(renderer, "mill-scale-needle.gltf", read)?.0;
        let flag_source = super::load_model(renderer, "mill-scale-flag.gltf", read)?.0;
        let scene = &mut renderer.scene;
        scene.set_object_transform(body, ORIGIN, Vec3::Y * YAW, Vec3::ONE);
        scene.set_object_position(flag_source, Vec3::new(0., -1000., 0.));
        for id in [body, pan, needle, flag_source] {
            scene.set_render_options(
                id,
                RenderOptions {
                    is_static: id == body,
                    casts_shadow: id == body,
                    receives_shadow: false,
                    ..Default::default()
                },
            );
        }
        let font = scene.builtin_font3d(SCALE_FONT)?;
        let caption = display(
            scene,
            font,
            "WEIGHT",
            Vec3::new(0., 0.919, 0.290),
            0.048,
            0.385,
            [0.054, 0.081, 0.070],
            0.18,
            "center",
        )?;
        let gold = [1., 0.80, 0.45];
        let mass = display(
            scene,
            font,
            "0 KG",
            Vec3::new(0., 0.724, 0.313),
            0.140,
            0.535,
            gold,
            0.6,
            "center",
        )?;
        let nutrient_row = |scene: &mut SceneManager, i: usize, label| {
            let size = if i == 0 { 0.067 } else { 0.059 };
            let y = 0.342 - i as f32 * 0.079;
            display(
                scene,
                font,
                label,
                Vec3::new(-0.405, y, 0.450),
                size,
                0.40,
                [0.85, 0.74, 0.54],
                0.26,
                "left",
            )?;
            display(
                scene,
                font,
                "0 G",
                Vec3::new(0.405, y, 0.450),
                size,
                0.37,
                gold,
                0.35,
                "right",
            )
        };
        let nutrients = [
            nutrient_row(scene, 0, NUTRIENTS[0].0)?,
            nutrient_row(scene, 1, NUTRIENTS[1].0)?,
            nutrient_row(scene, 2, NUTRIENTS[2].0)?,
        ];
        let scale = Self {
            pan,
            needle,
            flag_source,
            caption,
            mass,
            nutrients,
            score_board: ScoreBoard::new(scene, font)?,
            clock: 0.,
            last_impact: f32::NEG_INFINITY,
            spring_cos: 0.,
            spring_sin: 0.,
            needle_grams: 0.,
            totals: [0.; 4],
            presented_points: 0,
            best_curve: 100,
            silhouettes: std::array::from_fn(|i| spent_silhouette(&masks[i])),
            reveals: VecDeque::new(),
            incoming: Vec::new(),
            pile: Vec::new(),
            finished: false,
            result_shown: false,
        };
        scale.update_needle(scene);
        scale.rest_pile(scene);
        Ok(scale)
    }

    pub(super) fn catch(&mut self, catch: BirdCatch) {
        self.incoming.push(Incoming {
            catch,
            slot: self.incoming.len() + self.pile.len(),
            started: self.clock,
            transfer: None,
        });
    }

    pub(super) fn result_shown(&self) -> bool {
        self.result_shown
    }

    pub(super) fn visible_score(&self, round: &Round) -> u32 {
        if self.result_shown {
            round.score
        } else {
            self.presented_points
        }
    }

    pub(super) fn displayed_score(&self) -> u32 {
        self.score_board.shown_score
    }

    pub(super) fn best_curve(&self) -> u32 {
        self.best_curve
    }

    pub(super) fn observer_state(&self, scene: &SceneManager) -> crate::observer::MillScaleState {
        use crate::observer::{CaughtBird, MillScaleState, Pose, ScaleLabels, ScaleText};

        let flying = self.incoming.iter().filter_map(|item| {
            let transfer = item.transfer.as_ref()?;
            Some((&transfer.bird, Some(transfer.flag)))
        });
        let resting = self.pile.iter().map(|bird| (bird, None));
        let caught = flying
            .chain(resting)
            .filter_map(|(bird, flag)| {
                Some(CaughtBird {
                    id: bird.id,
                    index: bird.index,
                    frame: scene.model(bird.id)?.scene,
                    pose: Pose::read(scene, bird.id)?,
                    flag: flag.and_then(|id| Pose::read(scene, id)),
                })
            })
            .collect();
        MillScaleState {
            pan: Pose::read(scene, self.pan),
            needle: Pose::read(scene, self.needle),
            totals: self.totals,
            caught,
            text: ScaleText {
                version: 1,
                font: SCALE_FONT,
                labels: ScaleLabels {
                    caption: self.caption.snapshot(scene),
                    mass: self.mass.snapshot(scene),
                    protein: self.nutrients[0].snapshot(scene),
                    fat: self.nutrients[1].snapshot(scene),
                    carbs: self.nutrients[2].snapshot(scene),
                    score: self.score_board.total.snapshot(scene),
                    receipt_0_title: self.score_board.rows[0][0].snapshot(scene),
                    receipt_0_detail: self.score_board.rows[0][1].snapshot(scene),
                    receipt_1_title: self.score_board.rows[1][0].snapshot(scene),
                    receipt_1_detail: self.score_board.rows[1][1].snapshot(scene),
                },
            },
        }
    }

    pub(super) fn impact_point() -> Vec3 {
        world(PAN)
    }

    fn update_needle(&self, scene: &mut SceneManager) {
        let fraction = (self.needle_grams / MAX_GRAMS).clamp(0., 1.);
        let angle = NEEDLE_TRAVEL * (2. * fraction - 1.);
        scene.set_object_transform(
            self.needle,
            world(NEEDLE_PIVOT),
            Vec3::new(0., YAW, -angle),
            Vec3::ONE,
        );
    }

    fn update_totals(&mut self, scene: &mut SceneManager) -> Result<(), String> {
        let kg = (self.totals[0].min(MAX_GRAMS) / 10.).round() / 100.;
        self.mass.set(scene, &format!("{kg} KG"))?;
        for (label, (_, nutrient)) in self.nutrients.iter_mut().zip(NUTRIENTS) {
            label.set(scene, &grams(self.totals[nutrient]))?;
        }
        Ok(())
    }

    fn start_transfer(
        renderer: &mut SceneRenderer,
        sources: [u32; COUNT],
        round: &Round,
        incoming: &Incoming,
        flag_source: u32,
        silhouette: &[Vec3],
    ) -> Result<Transfer, String> {
        let slot = incoming.slot as f32;
        let angle = slot * 2.399963;
        let radius = if slot == 0. {
            0.
        } else {
            0.29 + 0.052 * (slot * 2.1).sin()
        };
        let size = 0.42 + (0.17 * (incoming.catch.nutrition[0] / 1_000.).sqrt()).min(0.25);
        let offset = Vec3::new(radius * angle.cos(), 0., radius * angle.sin());
        let roll = (1.53 + 0.17 * slot.sin()) * if incoming.slot % 2 == 0 { -1. } else { 1. };
        let rotation = Vec3::new(0.44, YAW + 0.21 + (slot * 0.018) % 0.38, roll);
        let offset = offset.with_y(bowl_support(silhouette, offset, rotation, size));
        let asset = renderer
            .scene
            .model(sources[incoming.catch.index])
            .ok_or("Missing catch bird model")?
            .asset
            .clone();
        let id = renderer.import_gltf_model(asset)?;
        let (start, tilt, frame, start_scale) = incoming.catch.fall.transfer_pose();
        let start_rotation =
            round.billboard_rotation(start, incoming.catch.fall.bird.mirrored(), tilt);
        // Keep the spent fall silhouette throughout the carry and in the pan.
        renderer.scene.select_model_scene(id, frame)?;
        renderer.scene.set_render_options(
            id,
            RenderOptions {
                casts_shadow: false,
                receives_shadow: false,
                ..Default::default()
            },
        );
        let flag_asset = renderer
            .scene
            .model(flag_source)
            .ok_or("Missing catch flag model")?
            .asset
            .clone();
        let flag = renderer.import_gltf_model(flag_asset)?;
        renderer.scene.set_render_options(
            flag,
            RenderOptions {
                casts_shadow: false,
                receives_shadow: false,
                ..Default::default()
            },
        );
        let target = pan_position(offset, 0., PAN_TILT);
        let distance = start.distance(target);
        Ok(Transfer {
            flag,
            bird: PanBird {
                id,
                index: incoming.catch.index,
                offset,
                rotation,
                size,
            },
            start,
            start_rotation,
            start_scale,
            duration: (0.56 + distance * 0.029).min(1.3),
            arc: (0.34 + distance * 0.073).min(2.1),
            drop: (0.27 + distance * 0.025).clamp(0.30, 0.56),
        })
    }

    fn update_transfers(
        &mut self,
        renderer: &mut SceneRenderer,
        sources: [u32; COUNT],
        round: &Round,
    ) -> Result<f32, String> {
        let mut landed_grams = 0.;
        let dip = self.spring_dip(self.clock - self.last_impact);
        let mut index = 0;
        while index < self.incoming.len() {
            let item = &mut self.incoming[index];
            // Reuse the original falling bird until its existing feather burst takes over.
            let age = self.clock - item.started - SPIN_SECONDS;
            if age < 0. {
                index += 1;
                continue;
            }
            if item.transfer.is_none() {
                item.transfer = Some(Self::start_transfer(
                    renderer,
                    sources,
                    round,
                    item,
                    self.flag_source,
                    &self.silhouettes[item.catch.index % SPECIES],
                )?);
            }
            let transfer = item.transfer.as_mut().unwrap();
            let t = (age / transfer.duration).min(1.);
            let travel = smoothstep(t / 0.8);
            let support = pile_support(&transfer.bird, &self.pile);
            let target = pan_position(support, dip, PAN_TILT + dip);
            let final_scale = Vec3::splat(transfer.bird.size);
            let destination = transfer.bird.rotation;
            let turn_factor = travel * travel;
            let rotation = Vec3::new(
                turn(transfer.start_rotation.x, destination.x, turn_factor),
                turn(transfer.start_rotation.y, destination.y, turn_factor),
                turn(transfer.start_rotation.z, destination.z, turn_factor),
            );
            let position =
                transfer_position(transfer.start, target, transfer.arc, transfer.drop, t);
            let scale = transfer.start_scale.lerp(final_scale, travel);
            renderer
                .scene
                .set_object_transform(transfer.bird.id, position, rotation, scale);
            if t < 1. {
                let sight = round.viewer - position;
                let flag_yaw = sight.x.atan2(sight.z);
                let shoulder = Vec3::new(0.20 * scale.x, 0.15 * scale.y, -0.07 * scale.z);
                let grip = position + Quat::from_rotation_y(flag_yaw) * shoulder;
                let flag_size =
                    (scale.max_element() * 1.28 + sight.length() * 0.024).clamp(0.68, 1.62);
                let furl = smoothstep(t / 0.16) * smoothstep((1. - t) / 0.22);
                let sway = (8.5 * age).sin();
                renderer.scene.set_object_transform(
                    transfer.flag,
                    grip,
                    Vec3::new(0.12 * sway, flag_yaw, 0.10 * sway - 0.49 * (1. - furl)),
                    Vec3::new(0.12 + 0.88 * furl, 0.32 + 0.68 * furl, 1.) * flag_size,
                );
            }
            if t < 1. {
                index += 1;
                continue;
            }
            let caught = self.incoming.remove(index);
            let Transfer { mut bird, flag, .. } = caught.transfer.unwrap();
            renderer.scene.remove_object(flag);
            bird.offset = support;
            self.pile.push(bird);
            landed_grams += caught.catch.nutrition[0];
            self.reveals
                .push_back((self.clock + CONTACT_REVEAL, caught.catch));
        }
        Ok(landed_grams)
    }

    fn spring_dip(&self, age: f32) -> f32 {
        if age >= SETTLE_SECONDS {
            return 0.;
        }
        let (sin, cos) = (24. * age).sin_cos();
        ((-7. * age).exp() * (self.spring_cos * cos + self.spring_sin * sin)).clamp(-0.027, 0.087)
    }

    fn pose_pile(&self, scene: &mut SceneManager, dip: f32) {
        let pitch = PAN_TILT + dip;
        scene.set_object_transform(
            self.pan,
            world(PAN - Vec3::Y * dip),
            Vec3::new(pitch, YAW, 0.),
            Vec3::ONE,
        );
        for (i, bird) in self.pile.iter().enumerate() {
            let wobble = dip * (8. + 2. * (i as f32).sin());
            scene.set_object_transform(
                bird.id,
                pan_position(bird.offset, dip, pitch) + Vec3::Y * wobble.abs() * 0.045,
                bird.rotation + Vec3::new(0.23 * wobble, 0., 0.27 * wobble),
                Vec3::splat(bird.size),
            );
        }
    }

    fn rest_pile(&self, scene: &mut SceneManager) {
        self.pose_pile(scene, 0.);
    }

    pub(super) fn tick(
        &mut self,
        renderer: &mut SceneRenderer,
        sources: [u32; COUNT],
        round: &Round,
        dt: f32,
        finished: bool,
    ) -> Result<f32, String> {
        let was_moving = self.clock - self.last_impact < SETTLE_SECONDS;
        self.clock += dt;
        let landed_grams = self.update_transfers(renderer, sources, round)?;
        if landed_grams > 0. {
            let age = (self.clock - self.last_impact).min(1.);
            let (sin, cos) = (24. * age).sin_cos();
            let decay = (-7. * age).exp();
            let current = decay * (self.spring_cos * cos + self.spring_sin * sin);
            let impulse = (0.023 + landed_grams * 0.000065).min(0.082);
            self.spring_sin = (decay * (self.spring_sin * cos - self.spring_cos * sin)
                + 1.35 * impulse)
                .clamp(-0.13, 0.13);
            self.spring_cos = (current + 0.56 * impulse).clamp(-0.027, 0.087);
            self.last_impact = self.clock;
            log::info!(
                "Bird hunt scale contact: {} birds, +{landed_grams:.0} g",
                self.pile.len()
            );
        }
        let scene = &mut renderer.scene;
        let impact_age = self.clock - self.last_impact;
        if impact_age < SETTLE_SECONDS {
            self.pose_pile(scene, self.spring_dip(impact_age));
        } else if was_moving {
            self.rest_pile(scene);
        }

        let mut revealed = false;
        while self
            .reveals
            .front()
            .is_some_and(|(due, _)| self.clock >= *due)
        {
            let (_, catch) = self.reveals.pop_front().unwrap();
            for (total, nutrient) in self.totals.iter_mut().zip(catch.nutrition) {
                *total += nutrient;
            }
            self.presented_points += catch.points;
            self.best_curve = self.best_curve.max(catch.curve_percent);
            self.score_board.reveal(catch, self.clock);
            revealed = true;
        }
        if revealed {
            self.update_totals(scene)?;
        }
        if !self.result_shown {
            self.score_board.tick(scene, self.clock)?;
            if finished
                && self.incoming.is_empty()
                && self.reveals.is_empty()
                && self.score_board.result_ready(self.clock)
            {
                self.score_board.show_haul(scene, round)?;
                self.result_shown = true;
            }
            let score = self.visible_score(round);
            self.score_board.set_score(scene, score)?;
        }
        let target = self.totals[0].min(MAX_GRAMS);
        if self.needle_grams != target {
            let remaining = target - self.needle_grams;
            self.needle_grams = if remaining.abs() < 1. {
                target
            } else {
                self.needle_grams + remaining * (1. - (-12. * dt).exp())
            };
            self.update_needle(scene);
        }
        if self.finished != finished {
            self.finished = finished;
            self.caption
                .set(scene, if finished { "ROUND OVER" } else { "WEIGHT" })?;
        }
        Ok(landed_grams)
    }

    pub(super) fn reset(&mut self, scene: &mut SceneManager) -> Result<(), String> {
        for incoming in self.incoming.drain(..) {
            if let Some(transfer) = incoming.transfer {
                scene.remove_object(transfer.bird.id);
                scene.remove_object(transfer.flag);
            }
        }
        for bird in self.pile.drain(..) {
            scene.remove_object(bird.id);
        }
        self.clock = 0.;
        self.spring_cos = 0.;
        self.spring_sin = 0.;
        self.last_impact = f32::NEG_INFINITY;
        self.needle_grams = 0.;
        self.totals = [0.; 4];
        self.presented_points = 0;
        self.best_curve = 100;
        self.reveals.clear();
        self.finished = false;
        self.result_shown = false;
        self.score_board.reset(scene)?;
        self.caption.set(scene, "WEIGHT")?;
        self.update_totals(scene)?;
        self.update_needle(scene);
        self.rest_pile(scene);
        Ok(())
    }
}
