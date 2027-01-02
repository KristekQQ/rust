use super::{label_width, Color, Mat4, Panel, RoomMarkers, Vec2, Vec3, DARK, MAX_VERTICES};

const DISTANCE: f32 = 1.65;
const PITCH: f32 = std::f32::consts::PI * 27. / 180.;
const HALF_WIDTH: f32 = 0.32;
const HALF_HEIGHT: f32 = 0.061;
const TRACK_LEFT: f32 = -0.281;
const TRACK_RIGHT: f32 = 0.281;
const TRACK_BOTTOM: f32 = -0.037;
const TRACK_TOP: f32 = -0.011;
const LABEL_LEFT: f32 = -0.281;
const LABEL_RIGHT: f32 = 0.281;
const LABEL_Y: f32 = 0.021;
const TITLE_PIXEL: f32 = 0.0065;
const DEFEATED_PIXEL: f32 = 0.0060;
const HP_PIXEL: f32 = 0.0076;
const TITLE: &[u8] = b"STRAZCE";
const DEFEATED: &[u8] = b"STRAZCE PORAZEN";

const FRAME: Color = [0.18, 0.13, 0.083, 1.];
const GOLD: Color = [0.58, 0.40, 0.21, 1.];
const IVORY: Color = [0.97, 0.86, 0.69, 1.];
const TRACK: Color = [0.045, 0.019, 0.020, 1.];
const LIFE: Color = [0.67, 0.035, 0.055, 1.];
const LIFE_EDGE: Color = [0.96, 0.13, 0.16, 1.];
const TRAIL: Color = [0.64, 0.25, 0.066, 1.];
const TRAIL_EDGE: Color = [0.93, 0.52, 0.18, 1.];

pub(super) fn prepare(
    markers: &mut RoomMarkers,
    head: Mat4,
    (hp, max_hp): (u32, u32),
    trail: f32,
    skills: webgpu_wasm::rim_game::duel::BladeSkills,
) {
    if !head.is_finite() {
        return;
    }
    let panel = boss_panel(head);
    let [life_end, trail_end] = track_ends(hp, max_hp, trail);
    let point = |x, y| panel.at(Vec2::new(x, y));

    bevel(markers, panel, HALF_WIDTH, HALF_HEIGHT, 0.017, FRAME);
    bevel(
        markers,
        panel,
        HALF_WIDTH - 0.002,
        HALF_HEIGHT - 0.002,
        0.016,
        DARK,
    );

    markers.rect(
        panel,
        Vec2::new(TRACK_LEFT - 0.002, TRACK_BOTTOM - 0.002),
        Vec2::new(TRACK_RIGHT + 0.002, TRACK_TOP + 0.002),
        FRAME,
    );
    markers.rect(
        panel,
        Vec2::new(TRACK_LEFT, TRACK_BOTTOM),
        Vec2::new(TRACK_RIGHT, TRACK_TOP),
        TRACK,
    );
    for (left, right, color, edge) in [
        (life_end, trail_end, TRAIL, TRAIL_EDGE),
        (TRACK_LEFT, life_end, LIFE, LIFE_EDGE),
    ] {
        if right > left {
            markers.rect(
                panel,
                Vec2::new(left, TRACK_BOTTOM),
                Vec2::new(right, TRACK_TOP),
                color,
            );
            markers.rect(
                panel,
                Vec2::new(left, TRACK_TOP - 0.003),
                Vec2::new(right, TRACK_TOP),
                edge,
            );
        }
    }
    for x in [-0.299, 0.299] {
        let y = (TRACK_BOTTOM + TRACK_TOP) * 0.5;
        markers.quad(
            [
                point(x, y - 0.009),
                point(x + 0.007, y),
                point(x, y + 0.009),
                point(x - 0.007, y),
            ],
            GOLD,
        );
        markers.quad(
            [
                point(x, y - 0.003),
                point(x + 0.0025, y),
                point(x, y + 0.003),
                point(x - 0.0025, y),
            ],
            IVORY,
        );
    }

    let (title, title_pixel) = if hp == 0 {
        (DEFEATED, DEFEATED_PIXEL)
    } else {
        (TITLE, TITLE_PIXEL)
    };
    let (storage, start) = hp_text(hp, max_hp);
    let value = &storage[start..];
    for (label, pixel, x) in [
        (
            title,
            title_pixel,
            LABEL_LEFT + label_width(title, title_pixel) * 0.5,
        ),
        (
            value,
            HP_PIXEL,
            LABEL_RIGHT - label_width(value, HP_PIXEL) * 0.5,
        ),
    ] {
        markers.label_text(
            label,
            Panel {
                center: point(x, LABEL_Y),
                ..panel
            },
            pixel,
            IVORY,
        );
    }
    let mut tag = |label: &[u8], x: f32, colour| {
        markers.label(
            label,
            point(x, -0.091),
            panel.right,
            panel.up,
            0.0068,
            colour,
        );
    };
    if hp == 0 {
        let mut text = *b"START 3";
        text[6] = b'0' + skills.restart_left.ceil().clamp(0., 3.) as u8;
        tag(&text, 0., IVORY);
    } else {
        use webgpu_wasm::rim_game::loadout::Skill;
        let paired = skills.slots.iter().all(Option::is_some);
        for (index, effect) in skills.slots.into_iter().enumerate() {
            let Some(effect) = effect else { continue };
            let x = if paired { [-0.139, 0.139][index] } else { 0. };
            let key = b"AB"[index];
            match effect {
                Skill::NextHit { .. } => {
                    let mut text = *b"A NABITO";
                    text[0] = key;
                    tag(&text, x, super::CYAN);
                }
                Skill::Permanent { .. } => {
                    let mut text = *b"B AKTIVNI";
                    text[0] = key;
                    tag(&text, x, super::AMBER);
                }
                Skill::Timed { seconds, .. } => {
                    let left = seconds.ceil().clamp(1., 999.) as u16;
                    let mut text = [key, b' ', b' ', b' ', b'0' + (left % 10) as u8, b' ', b'S'];
                    if left >= 10 {
                        text[3] = b'0' + ((left / 10) % 10) as u8;
                    }
                    if left >= 100 {
                        text[2] = b'0' + (left / 100) as u8;
                    }
                    tag(&text, x, super::AMBER);
                }
            }
        }
    }
    debug_assert!(markers.vertices.len() <= MAX_VERTICES);
}

// The tracking-space panel stays fixed. Only the heading calculation uses
// the game-space head, so a snap turn also rotates the cue.
fn turn_side(eye: Mat4, boss: Vec3) -> Option<f32> {
    let toward = (boss - eye.w_axis.truncate()).with_y(0.).try_normalize()?;
    let forward = (-eye.z_axis.truncate()).with_y(0.).try_normalize()?;
    if forward.dot(toward) >= 0.82 {
        return None;
    }
    Some(if forward.cross(Vec3::Y).dot(toward) < 0. {
        -1.
    } else {
        1.
    })
}

impl RoomMarkers {
    pub(in super::super) fn prepare_boss_bearing(&mut self, head: Mat4, eye: Mat4, boss: Vec3) {
        let Some(side) = turn_side(eye, boss) else {
            return;
        };
        let panel = boss_panel(head);
        for (width, color) in [(0.013, DARK), (0.008, super::AMBER)] {
            for dy in [-0.031, 0.031] {
                self.line(
                    panel.at(Vec2::new(0.344 * side, dy)),
                    panel.at(Vec2::new(0.381 * side, 0.)),
                    panel.right * width,
                    color,
                );
            }
        }
        debug_assert!(self.vertices.len() <= MAX_VERTICES);
    }
}

fn boss_panel(head: Mat4) -> Panel {
    let (sin, cos) = PITCH.sin_cos();
    Panel {
        center: head.transform_point3(Vec3::new(0., sin, -cos) * DISTANCE),
        right: head.x_axis.truncate(),
        up: head.transform_vector3(Vec3::new(0., cos, sin)),
    }
}

fn bevel(
    markers: &mut RoomMarkers,
    panel: Panel,
    width: f32,
    height: f32,
    corner: f32,
    color: Color,
) {
    let point = |x, y| panel.at(Vec2::new(x, y));
    markers.rect(
        panel,
        Vec2::new(-width, -height + corner),
        Vec2::new(width, height - corner),
        color,
    );
    for y in [-height, height] {
        let inner = y - y.signum() * corner;
        markers.quad(
            [
                point(-width, inner),
                point(width, inner),
                point(width - corner, y),
                point(-width + corner, y),
            ],
            color,
        );
    }
}

fn track_ends(hp: u32, max_hp: u32, trail: f32) -> [f32; 2] {
    let fraction = hp.min(max_hp) as f32 / max_hp.max(1) as f32;
    let trail = if trail.is_finite() {
        trail.clamp(fraction, 1.)
    } else {
        fraction
    };
    [fraction, trail].map(|value| TRACK_LEFT + (TRACK_RIGHT - TRACK_LEFT) * value)
}

fn hp_text(hp: u32, max_hp: u32) -> ([u8; 21], usize) {
    // Decimal digits for two u32 values and the separator, with no frame allocation.
    let mut text = [0; 21];
    let mut start = text.len();
    for (index, mut value) in [max_hp, hp].into_iter().enumerate() {
        loop {
            start -= 1;
            text[start] = b'0' + (value % 10) as u8;
            value /= 10;
            if value == 0 {
                break;
            }
        }
        if index == 0 {
            start -= 1;
            text[start] = b'/';
        }
    }
    (text, start)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xr::room_markers::glyph;

    #[test]
    fn boss_hp_direction_tracks_turns_and_hides_in_front() {
        let at = Vec3::new(20., 2., -10.);
        let eye = Mat4::from_translation(at);
        assert_eq!(turn_side(eye, at - Vec3::Z), None);
        assert_eq!(turn_side(eye, at + Vec3::X), Some(1.));
        assert_eq!(turn_side(eye, at - Vec3::X), Some(-1.));
        let turned = eye * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2);
        assert_eq!(turn_side(turned, at - Vec3::Z), Some(1.));
        assert_eq!(turn_side(turned, at - Vec3::X), None);
    }

    #[test]
    fn boss_panel_follows_rotated_head_at_stereo_depth() {
        let head = Mat4::from_translation(Vec3::new(-2., 1.7, 4.))
            * Mat4::from_rotation_y(0.8)
            * Mat4::from_rotation_x(-0.9)
            * Mat4::from_rotation_z(0.3);
        let panel = boss_panel(head);
        let center = head.inverse().transform_point3(panel.center);
        assert!(center.x.abs() < 1e-5);
        assert!((center.y.atan2(-center.z).to_degrees() - 27.).abs() < 1e-4);
        assert!((center.length() - DISTANCE).abs() < 1e-5);
        assert!(center.dot(head.inverse().transform_vector3(panel.up)).abs() < 1e-5);
        for eye_x in [-0.032, 0.032] {
            for x in [-HALF_WIDTH, HALF_WIDTH] {
                for y in [-HALF_HEIGHT, HALF_HEIGHT] {
                    let point = head.inverse().transform_point3(panel.at(Vec2::new(x, y)));
                    let ray = point - Vec3::X * eye_x;
                    assert!((-1.6..-1.4).contains(&ray.z));
                    assert!((24. ..30.).contains(&ray.y.atan2(-ray.z).to_degrees()));
                    assert!(ray.x.atan2(-ray.z).to_degrees().abs() < 14.);
                }
            }
        }
    }

    #[test]
    fn boss_hp_numbers_and_defeat_fit_without_missing_glyphs() {
        for (hp, max_hp, expected) in [
            (0, 100, "0/100"),
            (9, 100, "9/100"),
            (10, 100, "10/100"),
            (99, 100, "99/100"),
            (100, 100, "100/100"),
            (0, 1000, "0/1000"),
            (976, 1000, "976/1000"),
            (1000, 1000, "1000/1000"),
        ] {
            let (storage, start) = hp_text(hp, max_hp);
            assert_eq!(&storage[start..], expected.as_bytes());
        }
        for digit in b'0'..=b'9' {
            assert_ne!(glyph(digit), [0; 5]);
        }
        assert_ne!(glyph(b'0'), glyph(b'9'));
        for title in [TITLE, DEFEATED] {
            for &letter in title.iter().filter(|&&letter| letter != b' ') {
                assert_ne!(glyph(letter), [0; 5]);
            }
        }
        assert!(
            LABEL_LEFT + label_width(DEFEATED, DEFEATED_PIXEL) + 0.02
                < LABEL_RIGHT - label_width(b"0/1000", HP_PIXEL)
        );
        assert!(
            LABEL_LEFT + label_width(TITLE, TITLE_PIXEL) + 0.02
                < LABEL_RIGHT - label_width(b"1000/1000", HP_PIXEL)
        );
    }

    #[test]
    fn boss_hp_track_is_bounded_and_trail_starts_at_current_hp() {
        assert_eq!(track_ends(0, 100, -0.2), [TRACK_LEFT; 2]);
        assert_eq!(track_ends(1000, 1000, 1.05), [TRACK_RIGHT; 2]);
        assert_eq!(track_ends(400, 1000, 0.2), track_ends(40, 100, f32::NAN));
        let [life, trail] = track_ends(250, 1000, 0.5);
        assert!((life - TRACK_LEFT * 0.5).abs() < 1e-6);
        assert!(trail.abs() < 1e-6);
    }
}
