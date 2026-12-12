use std::cell::RefCell;

#[allow(dead_code)]
#[path = "../../../native/bird-hunt/src/round.rs"]
mod round;
use round::{Round, COUNT};

#[cfg(test)]
#[path = "../../../native/bird-hunt/src/trigger.rs"]
mod trigger;

const TRAVEL_BEGINS_AT: f32 = 0.80;
const DOCKED_AT: f32 = 0.18;
const GO_SECONDS: f32 = 0.42;

thread_local! {
    static STATE: RefCell<Round> = RefCell::new({
        let mut game = Round::new(168);
        game.start();
        game.animate_flights(0.05);
        game
    });
    // 1.5 s to read the instructions, then three audible/visible beats.
    static INTRO: RefCell<f32> = const { RefCell::new(-1.) };
    static NUTRITION: RefCell<[f32; 4]> = RefCell::new([0.; 4]);
    static BONUS: RefCell<[f32; 6]> = RefCell::new([0.;6]);
    static SHUTTER: RefCell<[f32; 4]> = RefCell::new([0.;4]);
    static GLARE: RefCell<[f32; 4]> = RefCell::new([0.;4]);
    static POSES: RefCell<[[f32; 8]; COUNT]> = RefCell::new([[0.; 8]; COUNT]);
}

#[no_mangle]
pub extern "C" fn frame(dt: f32, x: f32, y: f32, z: f32) -> *const [f32; 8] {
    STATE.with_borrow_mut(|game| {
        game.viewer = glam::Vec3::new(x, y, z);
        let waiting = INTRO.with_borrow_mut(|remaining| {
            let before = *remaining;
            *remaining = (before - dt).max(-1.);
            if before > 0. {
                game.advance_rotor(dt.min(before).min(0.1));
                if *remaining > 0. {
                    return true;
                }
                game.cue_opening_pair();
                game.tick((-*remaining).min(0.1));
            } else {
                game.tick(dt.min(0.1));
            }
            false
        });
        POSES.with_borrow_mut(|poses| {
            for (pose, bird) in poses.iter_mut().zip(game.birds) {
                let p = bird.center();
                let r = game.billboard_rotation(p, bird.mirrored(), bird.tilt());
                *pose = [
                    p.x,
                    if !waiting && bird.visible() { p.y } else { -5. },
                    p.z,
                    r.x,
                    r.y,
                    r.z,
                    bird.frame() as f32,
                    bird.size(),
                ];
            }
            poses.as_ptr()
        })
    })
}

#[no_mangle]
pub extern "C" fn rotor_angle() -> f32 {
    STATE.with_borrow(|game| game.rotor_angle)
}

#[no_mangle]
pub extern "C" fn glare_pose(
    x: f32,
    y: f32,
    z: f32,
    dx: f32,
    dy: f32,
    dz: f32,
    dt: f32,
) -> *const f32 {
    let (p, radius) = STATE.with_borrow_mut(|game| {
        game.sun_glare(glam::Vec3::new(x, y, z), glam::Vec3::new(dx, dy, dz), dt)
    });
    GLARE.with_borrow_mut(|pose| {
        *pose = [p.x, p.y, p.z, radius];
        pose.as_ptr()
    })
}

#[no_mangle]
pub extern "C" fn bonus_pose() -> *const f32 {
    STATE.with_borrow(|game| {
        BONUS.with_borrow_mut(|pose| {
            let p = game
                .bonus_position()
                .unwrap_or(glam::Vec3::new(0., -1000., 0.));
            let r = game.billboard_rotation(p, false, 0.);
            *pose = [p.x, p.y, p.z, 2. * round::BONUS_RADIUS, r.x, r.y];
            pose.as_ptr()
        })
    })
}

#[no_mangle]
pub extern "C" fn shutter_pose(index: usize) -> *const f32 {
    STATE.with_borrow(|game| {
        let (p, yaw) = game.shutter_pose(index);
        SHUTTER.with_borrow_mut(|pose| {
            *pose = [p.x, p.y, p.z, yaw];
            pose.as_ptr()
        })
    })
}

// Deterministic UI preview event. The desktop controls exercise the score
// presentation without requiring an XR controller gesture.
#[no_mangle]
pub extern "C" fn preview_bird(dx: f32, dy: f32, dz: f32, pick: bool) -> i32 {
    if INTRO.with_borrow(|time| *time > 0.) { return -1; }
    STATE.with_borrow(|game| {
        let ray = glam::Vec3::new(dx, dy, dz).normalize_or_zero();
        game.birds
            .iter()
            .enumerate()
            .filter(|(_, b)| b.visible())
            .filter_map(|(i, b)| {
                let offset = b.center() - game.viewer;
                let along = offset.dot(ray);
                if along <= 0. {
                    return None;
                }
                let miss = (offset - ray * along).length();
                if pick && miss > b.size() * 0.55 {
                    return None;
                }
                Some((i, if pick { along } else { miss / along }))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map_or(-1, |(i, _)| i as i32)
    })
}
#[no_mangle]
pub extern "C" fn preview_nutrition() -> *const f32 {
    NUTRITION.with_borrow(|profile| profile.as_ptr())
}
#[no_mangle]
pub extern "C" fn preview_species_points(i: usize) -> u32 {
    round::species_points(i)
}
#[no_mangle]
pub extern "C" fn preview_base(i: usize) -> u32 {
    STATE.with_borrow(|game| if i < COUNT { game.bird_base_points(i) } else { 0 })
}
#[no_mangle]
pub extern "C" fn preview_award(i: usize, curved: bool) -> u32 {
    if INTRO.with_borrow(|time| *time > 0.) { return 0; }
    STATE.with_borrow_mut(|game| {
        if game.seconds > 0. && i < COUNT && game.birds[i].visible() {
            NUTRITION.with_borrow_mut(|n| *n = game.nutrition(i));
            game.score_bird(i, if curved { 320 } else { 100 })
        } else {
            0
        }
    })
}
#[no_mangle]
pub extern "C" fn preview_score() -> u32 {
    STATE.with_borrow(|game| game.score)
}
#[no_mangle]
pub extern "C" fn preview_seconds() -> f32 {
    STATE.with_borrow(|game| game.seconds)
}
#[no_mangle]
pub extern "C" fn preview_finish() {
    INTRO.with_borrow_mut(|time| *time = -1.);
    STATE.with_borrow_mut(Round::finish_round);
}
#[no_mangle]
pub extern "C" fn preview_haul_grams() -> u32 {
    STATE.with_borrow(|game| game.haul_grams)
}
#[no_mangle]
pub extern "C" fn preview_haul_bonus() -> u32 {
    STATE.with_borrow(|game| game.haul_bonus())
}
#[no_mangle]
pub extern "C" fn preview_verdict() -> *const u8 {
    STATE.with_borrow(|game| game.haul_verdict().as_ptr())
}
#[no_mangle]
pub extern "C" fn preview_verdict_len() -> usize {
    STATE.with_borrow(|game| game.haul_verdict().len())
}
#[no_mangle]
pub extern "C" fn preview_restart() {
    INTRO.with_borrow_mut(|time| *time = -1.);
    STATE.with_borrow_mut(Round::start);
}

#[no_mangle]
pub extern "C" fn preview_begin_intro() {
    preview_restart();
    INTRO.with_borrow_mut(|time| *time = 4.5);
}

// 4 = instructions, 3/2/1 = seconds, 0 = GO, -1 = no sign.
#[no_mangle]
pub extern "C" fn preview_intro_cue() -> i32 {
    INTRO.with_borrow(|time| {
        if *time > 3. { 4 } else if *time > 0. { time.ceil() as i32 }
        else if *time > -GO_SECONDS { 0 } else { -1 }
    })
}


#[no_mangle]
pub extern "C" fn preview_handoff_progress() -> f32 {
    INTRO.with_borrow(|time| ((TRAVEL_BEGINS_AT - *time) / (TRAVEL_BEGINS_AT - DOCKED_AT)).clamp(0., 1.))
}
