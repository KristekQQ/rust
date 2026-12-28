//! World-space club scoreboard. Each legend is baked once from the engine's
//! pixel alphabet. Only counters and the angle use mutable glyph meshes.
use super::{Game, SceneManager, HIDE, Z};
use glam::{vec3, Quat, Vec2, Vec3};
use std::f32::consts::FRAC_PI_2;
use webgpu_wasm::{
    gltf_loader::{ImportedMesh, ImportedVertex},
    info_panel::{geometry, PanelKind},
};

type Ink = [f32; 3];
const GOLD: Ink = [1., 0.54, 0.12];
const MINT: Ink = [0.24, 0.95, 0.70];
const PAPER: Ink = [0.98, 0.93, 0.78];
const DARK: Ink = [0.006, 0.021, 0.022];
const RULE: Ink = [0.064, 0.154, 0.14];
const RED: Ink = [1., 0.12, 0.085];
const COLS: [f32; 4] = [-0.75, -0.25, 0.25, 0.75];
struct Card(ImportedMesh);
impl Card {
    fn new() -> Self {
        Self(ImportedMesh {
            vertices: vec![],
            indices: vec![],
            bounds_min: [-1.04, -0.54, 0.],
            bounds_max: [1.04, 0.54, 0.012],
            warnings: vec![],
        })
    }
    fn polygon(&mut self, xy: impl Iterator<Item = (f32, f32)>, z: f32, color: Ink) {
        let n = self.0.vertices.len() as u32;
        for (i, (x, y)) in xy.enumerate() {
            self.0.vertices.push(ImportedVertex {
                position: [x, y, z],
                normal: [0., 0., 1.],
                color,
            });
            if i >= 2 {
                self.0.indices.extend([n, n + i as u32 - 1, n + i as u32]);
            }
        }
    }
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, z: f32, c: Ink) {
        let (a, b) = (w * 0.5, h * 0.5);
        self.polygon(
            [
                (x - a, y - b),
                (x + a, y - b),
                (x + a, y + b),
                (x - a, y + b),
            ]
            .into_iter(),
            z,
            c,
        );
    }
    fn dot(&mut self, x: f32, y: f32, r: f32, c: Ink) {
        self.polygon(
            (0..24).map(|i| {
                let (s, k) = (i as f32 * std::f32::consts::TAU / 24.).sin_cos();
                (x + r * k, y + r * s)
            }),
            0.004,
            c,
        );
    }
    fn frame(&mut self) {
        for (d, c, z) in [
            (0., [0.016, 0.011, 0.007], 0.),
            (0.017, [0.65, 0.36, 0.1], 0.001),
            (0.025, DARK, 0.002),
        ] {
            let (w, h) = (1.04 - d, 0.54 - d);
            self.polygon(
                [
                    (-w + 0.06, -h),
                    (w - 0.06, -h),
                    (w, -h + 0.06),
                    (w, h - 0.06),
                    (w - 0.06, h),
                    (-w + 0.06, h),
                    (-w, h - 0.06),
                    (-w, -h + 0.06),
                ]
                .into_iter(),
                z,
                c,
            );
        }
    }
    fn text(&mut self, x: f32, y: f32, h: f32, s: &str, c: Ink) {
        let u = h / 7.;
        let left = x - (s.chars().count() as f32 * 6. - 1.) * u * 0.5;
        let mut ascii = String::new();
        for (i, ch) in s.chars().enumerate() {
            let base = match ch {
                'Á' => 'A',
                'Č' => 'C',
                'Ď' => 'D',
                'É' | 'Ě' => 'E',
                'Í' => 'I',
                'Ň' => 'N',
                'Ó' => 'O',
                'Ř' => 'R',
                'Š' => 'S',
                'Ť' => 'T',
                'Ú' | 'Ů' => 'U',
                'Ý' => 'Y',
                'Ž' => 'Z',
                _ => ch,
            };
            debug_assert!(base.is_ascii(), "Unsupported letter {ch}");
            ascii.push(base);
            if ch != base {
                let px = left + (i as f32 * 6. + 2.5) * u;
                let top = y + 4.8 * u;
                let dots: &[(i32, i32)] = match ch {
                    'Ů' => &[(-1, 1), (1, 1), (0, 0), (0, 2)],
                    'Á' | 'É' | 'Í' | 'Ó' | 'Ú' | 'Ý' => &[(0, 0), (1, 1)],
                    _ => &[(-1, 1), (0, 0), (1, 1)],
                };
                for &(a, b) in dots {
                    self.rect(
                        px + a as f32 * u,
                        top + b as f32 * u,
                        u * 1.1,
                        u * 1.1,
                        0.007,
                        c,
                    );
                }
            }
        }
        let mesh = geometry(PanelKind::DebugText, 4., h / 0.9, &[("", ascii)]);
        debug_assert!(
            mesh.vertices
                .iter()
                .all(|v| (v.position[0] + x).abs() < 1.015 && (v.position[1] + y).abs() < 0.515),
            "{s}"
        );
        let n = self.0.vertices.len() as u32;
        self.0
            .vertices
            .extend(mesh.vertices.into_iter().map(|mut v| {
                v.position[0] += x;
                v.position[1] += y;
                v.position[2] = 0.007;
                v.color = c;
                v
            }));
        self.0
            .indices
            .extend(mesh.indices.into_iter().map(|i| i + n));
    }
    fn add(self, sc: &mut SceneManager) -> Result<u32, String> {
        let id = sc.add_illustration_panel(self.0)?;
        sc.set_object_position(id, HIDE);
        Ok(id)
    }
}
fn panel(sc: &mut SceneManager, demo: bool, hands: bool) -> Result<u32, String> {
    let mut m = Card::new();
    m.frame();
    let ai = demo;
    m.text(
        0.,
        0.37,
        0.105,
        if ai { "KARAMBOL AI" } else { "KARAMBOL" },
        GOLD,
    );
    for (x, c) in [
        (-0.88, PAPER),
        (-0.76, GOLD),
        (-0.64, RED),
        (0.64, RED),
        (0.76, GOLD),
        (0.88, PAPER),
    ] {
        m.dot(x, 0.37, 0.037, c);
    }
    for y in [0.251, -0.134] {
        m.rect(0., y, 1.88, 0.006, 0.004, RULE);
    }
    for x in [-0.5, 0., 0.5] {
        m.rect(x, 0.062, 0.006, 0.27, 0.004, RULE);
    }
    for (x, s) in COLS.into_iter().zip(["BODY", "SÉRIE", "STRKY", "MAX"]) {
        m.text(x, 0.152, 0.055, s, MINT);
    }
    if !cfg!(target_arch = "wasm32") || !demo {
        m.text(
            0.,
            -0.418,
            0.049,
            if hands {
                "PRAVÁ DRŽÍ TÁGO    LEVÁ MÍŘÍ"
            } else if cfg!(target_arch = "wasm32") {
                "B  NÁVOD     DRŽ A  NOVÁ HRA"
            } else if demo {
                "A  ZPĚT DO HRY"
            } else {
                "B  NÁVOD     LEVÁ SPOUŠŤ + A  UKÁZKA AI"
            },
            GOLD,
        );
    }
    m.add(sc)
}
fn manual(sc: &mut SceneManager) -> Result<u32, String> {
    let mut m = Card::new();
    m.frame();
    m.text(0., 0.388, 0.088, "BÍLOU TREF OBĚ KOULE", GOLD);
    m.rect(0., 0.276, 1.88, 0.006, 0.004, RULE);
    for (i, (key, what)) in [
        ("OBA BOKY", "UCHOP TÁGO"),
        ("LEVÁ RUKA", "OPORA PŘED TEBOU"),
        ("PRAVÁ RUKA", "ZPĚT A VPŘED"),
        ("SPOUŠTĚ", "VEDENÝ STRK"),
        ("PRAVÁ PÁČKA", "JEMNÝ ÚHEL STRKU"),
        ("LEVÁ PÁČKA", "MÍSTO ZÁSAHU"),
        ("SKOK", "ZVEDNI ZADNÍ RUKU"),
        ("PÁČKY  L / P", "CHŮZE / OTOČENÍ"),
        if cfg!(target_arch = "wasm32") {
            ("DRŽ A", "NOVÁ HRA")
        } else {
            ("A / DRŽ A", "OBRAT / NOVÁ HRA")
        },
        if cfg!(target_arch = "wasm32") {
            ("META", "UKONČIT VR")
        } else {
            ("LEVÁ SPOUŠŤ + A", "UKÁZKA AI")
        },
    ]
    .into_iter()
    .enumerate()
    {
        let y = 0.220 - i as f32 * 0.063;
        m.text(-0.536, y, 0.048, key, MINT);
        m.text(0.421, y, 0.048, what, PAPER);
    }
    m.text(0., -0.425, 0.051, "B  ZAVŘÍT", GOLD);
    m.add(sc)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hint {
    Aim,
    TakeLeft,
    TakeRight,
    Live,
    LetGo,
    OffLine,
    Bridge,
    Jump,
    Scoop,
    Out,
    Both,
    PlaceBridge,
    Grab,
    OpenHand,
    PinchBridge,
    HandDraw,
    HandPush,
    Draw,
    Push,
    Reverse,
    Flying,
    Red,
    Yellow,
    Success,
    Demo,
    Reset,
    Release,
    Controller,
    Goal,
}
const HINTS: &[(Hint, &str, Ink)] = &[
    (Hint::Aim, "DRŽ OBĚ BOČNÍ TLAČÍTKA", MINT),
    (Hint::TakeLeft, "LEVOU VPŘED / SEVŘI BOK", MINT),
    (Hint::TakeRight, "SEVŘI PRAVÉ BOČNÍ TLAČÍTKO", MINT),
    (Hint::Live, "MIŘ A STÁHNI PRAVOU RUKU", GOLD),
    (Hint::OffLine, "ŠPIČKOU MIŘ NA BÍLOU", GOLD),
    (Hint::LetGo, "PUSŤ A ZNOVU UCHOP TÁGO", MINT),
    (Hint::Jump, "SKOK / STRČ ŠIKMO DOLŮ", MINT),
    (Hint::Scoop, "NÍZKO / RIZIKO PODEBRÁNÍ", GOLD),
    (Hint::Out, "MIMO STŮL / BEZ BODU", RED),
    (Hint::Both, "OBĚ KOULE ZASAŽENY", MINT),
    (Hint::Bridge, "OBĚ RUCE / PRAVÁ SPOUŠŤ", PAPER),
    (Hint::Grab, "VPRAVO SPOJ PALEC A UKAZOVÁK", MINT),
    (Hint::OpenHand, "OTEVŘI PRAVOU RUKU", PAPER),
    (Hint::PinchBridge, "VLEVO SPOJ PALEC A UKAZOVÁK", MINT),
    (Hint::HandDraw, "PRAVOU RUKU K SOBĚ", GOLD),
    (Hint::HandPush, "STRČ PRAVOU VPŘED", MINT),
    (Hint::PlaceBridge, "LEVOU RUKU DÁL VPŘED", GOLD),
    (Hint::Draw, "STÁHNI TÁGO K SOBĚ", GOLD),
    (Hint::Push, "STRČ PLYNULE VPŘED", MINT),
    (Hint::Reverse, "OBRÁCENÝ SMĚR", GOLD),
    (Hint::Flying, "BÍLOU TREF OBĚ KOULE", PAPER),
    (Hint::Red, "1/2   ZBÝVÁ ČERVENÁ", RED),
    (Hint::Yellow, "1/2   ZBÝVÁ ŽLUTÁ", GOLD),
    (Hint::Success, "KARAMBOL  +1", MINT),
    (Hint::Demo, "AI MÍŘÍ", PAPER),
    (Hint::Reset, "DRŽ A PRO NOVOU HRU", GOLD),
    (Hint::Release, "PUSŤ PRAVOU SPOUŠŤ", GOLD),
    (Hint::Controller, "ZVEDNI PRAVÝ OVLADAČ", PAPER),
    (Hint::Goal, "BÍLOU TREF OBĚ KOULE", PAPER),
];
impl Hint {
    pub fn live(g: &Game, ai: bool, idle: Self) -> Self {
        if g.moving() {
            if g.foul {
                return Self::Out;
            }
            match g.hits {
                1 => Self::Red,
                2 => Self::Yellow,
                3 if g.point_pending => Self::Both,
                3 => Self::Success,
                _ => Self::Flying,
            }
        } else if ai {
            Self::Demo
        } else {
            idle
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Near,
    Right,
    Far,
    Left,
}
impl Side {
    fn select(self, p: Vec3) -> Self {
        let d = p.z - Z;
        let v = [d / 1.53, p.x / 0.92, -d / 1.53, -p.x / 0.92];
        let choices = [Self::Near, Self::Right, Self::Far, Self::Left];
        let mut best = self;
        for side in choices {
            if v[side as usize] > v[best as usize] + 0.16 {
                best = side;
            }
        }
        best
    }
    fn mount(self) -> (Vec3, f32, f32) {
        match self {
            Self::Near => (vec3(0., 1.625, -3.39), 0., 1.),
            Self::Far => (vec3(0., 1.625, 0.64), 2. * FRAC_PI_2, 1.),
            Self::Right => (vec3(-1.43, 1.54, Z), FRAC_PI_2, 0.74),
            Self::Left => (vec3(1.43, 1.54, Z), -FRAC_PI_2, 0.74),
        }
    }
}
// Front view of the cue ball, in the same frame as the aiming hand.
// A separate marker moves over one immutable card, with no text rebuild.
const BALL_Y: f32 = -0.024;
const BALL_RADIUS: f32 = 0.105;
fn spin_card(sc: &mut SceneManager) -> Result<[u32; 2], String> {
    let mut m = Card::new();
    m.rect(0., 0.055, 0.445, 0.357, 0., DARK);
    m.text(0., 0.158, 0.053, "ZÁSAH", MINT);
    m.dot(0., BALL_Y, BALL_RADIUS, PAPER);
    for sign in [-1., 1.] {
        m.rect(0.080 * sign, BALL_Y, 0.032, 0.007, 0.006, RULE);
        m.rect(0., BALL_Y + 0.080 * sign, 0.007, 0.032, 0.006, RULE);
    }
    let mut dot = Card::new();
    dot.dot(0., 0., 0.025, [0.84, 0.019, 0.008]);
    Ok([m.add(sc)?, dot.add(sc)?])
}
pub struct Board {
    face: [u32; 3],
    pub hands: bool,
    help: u32,
    captions: Vec<(Hint, u32)>,
    numbers: [u32; 4],
    pub angle: f32,
    readout: u32,
    last_tenth: Option<i16>,
    spin_card: [u32; 2],
    side: Side,
    placed: Option<(Side, usize, bool, Hint, bool)>,
    values: Option<[u32; 4]>,
    pub open: bool,
    pub idle: Hint,
}
impl Board {
    pub fn new(sc: &mut SceneManager) -> Result<Self, String> {
        let mut numbers = [0; 4];
        for id in &mut numbers {
            *id = sc.add_info_panel("debug-text", 0.419, 0.168)?;
            sc.set_object_position(*id, HIDE);
        }
        let mut captions = vec![];
        for &(hint, s, c) in HINTS {
            let mut m = Card::new();
            if hint == Hint::Draw {
                m.text(-0.385, -0.263, 0.079, "PRAVÁ PÁČKA", MINT);
                m.dot(0.771, -0.22, 0.018, GOLD);
                m.rect(0.771, -0.22, 0.015, 0.015, 0.006, DARK);
                m.rect(0., -0.418, 1.96, 0.131, 0.009, DARK);
                let base = m.0.vertices.len();
                m.text(0., -0.418, 0.068, "STÁHNI TÁGO K SOBĚ", PAPER);
                for v in &mut m.0.vertices[base..] {
                    v.position[2] = 0.011;
                }
            } else {
                m.text(
                    0.,
                    -0.263,
                    (2.14 / s.chars().count() as f32).min(0.094),
                    s,
                    c,
                );
            }
            captions.push((hint, m.add(sc)?));
        }
        let readout = sc.add_info_panel("debug-text", 0.51, 0.104)?;
        sc.set_object_position(readout, HIDE);
        Ok(Self {
            angle: 0.,
            readout,
            last_tenth: None,
            face: [
                panel(sc, false, false)?,
                panel(sc, true, false)?,
                panel(sc, false, true)?,
            ],
            hands: false,
            help: manual(sc)?,
            captions,
            numbers,
            spin_card: spin_card(sc)?,
            side: Side::Near,
            placed: None,
            values: None,
            open: false,
            idle: Hint::Goal,
        })
    }
    pub fn viewer(&mut self, p: Vec3) {
        self.side = self.side.select(p);
    }
    pub fn update(&mut self, sc: &mut SceneManager, g: &Game, ai: bool, contact: Option<Vec2>) {
        let values = [g.score, g.streak, g.shots, g.best];
        if self.values != Some(values) {
            for (i, id) in self.numbers.iter().enumerate() {
                if self.values.is_none_or(|old| old[i] != values[i]) {
                    sc.update_info_panel(
                        *id,
                        &[(
                            if i == 0 { "XP PAYOUT" } else { "" },
                            format!("{:02}", values[i]),
                        )],
                    );
                }
            }
            self.values = Some(values);
        }
        let hint = Hint::live(g, ai, self.idle);
        let tuning = hint == Hint::Draw && !self.open;
        if tuning {
            let tenth = (self.angle * 10.).round() as i16;
            if self.last_tenth != Some(tenth) {
                sc.update_info_panel(
                    self.readout,
                    &[("XP PAYOUT", format!("{:+05.1}", tenth as f32 / 10.))],
                );
                self.last_tenth = Some(tenth);
            }
        }
        let (anchor, yaw, k) = self.side.mount();
        let show = |sc: &mut SceneManager, id, on, offset: Vec3| {
            let p = if on {
                anchor + Quat::from_rotation_y(yaw) * (offset * k)
            } else {
                HIDE
            };
            sc.set_object_transform(id, p, vec3(0., yaw, 0.), Vec3::splat(k));
        };
        let contact = contact.filter(|_| !self.open && !ai && !g.moving());
        let visible = contact.is_some();
        let face = if self.hands && !ai { 2 } else { ai as usize };
        let layout = (self.side, face, self.open, hint, visible);
        if let Some(offset) = contact {
            let p = offset * BALL_RADIUS;
            show(
                sc,
                self.spin_card[1],
                true,
                vec3(COLS[3] + p.x, BALL_Y + p.y, 0.022),
            );
        }
        if self.placed == Some(layout) {
            return;
        }
        if !visible {
            sc.set_object_position(self.spin_card[1], HIDE);
        }
        show(sc, self.spin_card[0], visible, vec3(COLS[3], 0., 0.012));
        show(sc, self.help, self.open, Vec3::ZERO);
        show(sc, self.readout, tuning, vec3(0.51, -0.263, 0.008));
        for (i, id) in self.face.into_iter().enumerate() {
            show(sc, id, !self.open && i == face, Vec3::ZERO);
        }
        for &(msg, id) in &self.captions {
            show(sc, id, !self.open && msg == hint, Vec3::ZERO);
        }
        for (x, id) in COLS.into_iter().zip(self.numbers) {
            show(
                sc,
                id,
                !self.open && (!visible || id != self.numbers[3]),
                vec3(x, -0.01, 0.008),
            );
        }
        self.placed = Some(layout);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn score_faces_each_aisle_and_does_not_flicker_in_corners() {
        for (side, p) in [
            (Side::Near, vec3(0., 1.6, 0.)),
            (Side::Far, vec3(0., 1.6, -3.2)),
            (Side::Right, vec3(1.2, 1.6, Z)),
            (Side::Left, vec3(-1.2, 1.6, Z)),
        ] {
            let (a, yaw, k) = side.mount();
            assert_eq!(Side::Near.select(p), side);
            assert!((Quat::from_rotation_y(yaw) * Vec3::Z).dot((p - a).normalize()) > 0.98);
            assert!(a.y - 0.54 * k > 1.);
        }
        let corner = vec3(0.94, 1.6, 0.);
        assert_eq!(Side::Right.select(corner), Side::Right);
        assert_eq!(Side::Near.select(corner), Side::Near);
    }
    #[test]
    fn contact_prompts_name_the_missing_ball() {
        let mut g = Game::default();
        assert!(g.shoot(Vec2::X, 1.));
        for (hit, hint) in [
            (0, Hint::Flying),
            (1, Hint::Red),
            (2, Hint::Yellow),
            (3, Hint::Success),
        ] {
            g.hits = hit;
            assert_eq!(Hint::live(&g, false, Hint::Aim), hint);
        }
    }
    use glam::Vec2;
}
