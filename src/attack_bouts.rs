//! Offline measurements of the same 90 Hz duel used by the preview.
//! No drawing, wall clock, RNG probes or telemetry in the shipped build.
use super::*;
use std::io::{BufWriter, Write};
use std::path::Path;

#[test]
#[ignore = "opt-in paired duel records; set THALASSA_BOUT_DIR to a fresh directory"]
fn record_bouts() {
    let dir = std::env::var("THALASSA_BOUT_DIR").expect("output directory");
    std::fs::create_dir_all(&dir).unwrap();
    let seeds = [
        17, 701, 9631, 112055, 42301, 3518, 93472, 6127, 3229, 43, 123459, 50776, 951, 1337, 49331,
        98854,
    ];
    let count = if std::env::var_os("THALASSA_BOUT_ALL").is_some() {
        seeds.len()
    } else {
        8
    };
    std::thread::scope(|s| {
        for weapon in ["sword", "axe", "staff"] {
            let folder = Path::new(&dir);
            let seeds = &seeds[..count];
            s.spawn(move || record_weapon(folder, weapon, seeds));
        }
    });
}

fn record_weapon(folder: &Path, weapon: &str, seeds: &[u32]) {
    let mut scene = SceneManager::default();
    let mut setup = tests::setup(&mut scene, weapon, true, 17);
    if std::env::var_os("THALASSA_PORCELAIN").is_some() {
        use super::super::tests::load;
        setup.boss = load(&mut scene, "thalassa-attacks/porcelain");
        setup.hand_throw = true;
        setup.weapon_model = Some(load(
            &mut scene,
            match weapon {
                "staff" => "thalassa-attacks/moon-staff",
                "axe" => "thalassa-attacks/court-axe",
                _ => "thalassa-attacks/court-sword",
            },
        ));
    }
    let mut d = Duel::bind(&mut scene, setup).unwrap();
    let file = std::fs::File::create_new(folder.join(format!("{weapon}.csv"))).unwrap();
    let mut out = BufWriter::new(file);
    let mut reach = BufWriter::new(
        std::fs::File::create_new(folder.join(format!("{weapon}-reach.csv"))).unwrap(),
    );
    writeln!(reach,"set,seed,tick,action,strike,age,separation,blade_radius_from_boss,hunter_radius_from_boss,blade_y,hunter_y").unwrap();
    writeln!(out,"set,seed,tick,hp,bhp,shield,action,counter,hunter,slot,arc,speed,y,dist,seen_error,behind,hits,weak,air,tries,boss_hits,uses,early,dashes,escapes,reads,longest,charged_weak,left,right,ground_tries,seal_tries,ground_contacts,seal_contacts,pass_contacts,tugs").unwrap();
    for (i, &seed) in seeds.iter().enumerate() {
        d.rng = seed;
        d.reset(&mut scene);
        let split = if i < 8 { "train" } else { "check" };
        let mut last = None;
        let mut swings = [0; 3];
        let mut contacts = [0; 3];
        let mut kind = 0;
        for tick in 1..=90 * 85 {
            let swinging = d.fighter.swing.is_some();
            let landed = swinging && d.fighter.landed;
            d.tick(&mut scene);
            let (b, f, a) = (&d.boss, &d.fighter, &d.stats);
            if !swinging && f.swing.is_some() {
                kind = if f.pass.is_some() {
                    2
                } else {
                    usize::from(f.latched_seal())
                };
                swings[kind] += 1;
            }
            if f.swing.is_some() && !landed && f.landed {
                contacts[kind] += 1; // Includes parries, excludes empty swings.
            }
            if b.phase == Phase::Strike {
                let action = &b.actions[b.index];
                for (index, strike) in action.pose.clip.strikes.iter().enumerate() {
                    if contact_kind(strike.kind) && (strike.start..=strike.end).contains(&b.time) {
                        // Diagnostic center distance, never a gameplay hit test.
                        let p = f.player.position + Vec3::Y * 0.19;
                        let point = closest(p, b.geom(b.key(d.time, 0.)).blade);
                        writeln!(
                            reach,
                            "{split},{seed},{tick},{},{index},{:.3},{:.2},{:.2},{:.2},{:.2},{:.2}",
                            action.id,
                            b.time,
                            point.distance(p),
                            flat(point - b.pos).length(),
                            flat(p - b.pos).length(),
                            point.y,
                            p.y
                        )
                        .unwrap();
                    }
                }
            }
            let counter = match b.phase {
                Phase::Throw(hand) => hand.action(b.time),
                _ => "-",
            };
            let phase = (
                b.phase,
                b.index,
                counter,
                b.vitals.hp,
                b.vitals.shield,
                a.hero_hits,
                a.boss_hits,
                a.uses,
                a.early,
                a.attempts,
                a.dashes,
                a.escapes,
            );
            let motion = (
                f.player.hooks.map(|h| h.is_some()),
                f.outbound.map(|h| h.is_some()),
                f.paths.map(|r| r.tip().is_some()),
                f.coast,
                f.circling,
                f.swing.is_some(),
                f.stagger > 0.,
            );
            let key = (phase, motion);
            if last == Some(key) && tick % 18 != 0 && d.over <= 0. {
                continue;
            }
            last = Some(key);
            let action = match b.phase {
                Phase::Strike => b.actions[b.index].id.as_str(),
                Phase::Stomp => "stomp",
                Phase::Throw(grab) => grab.action(b.time),
                Phase::Pursue => "chase",
            };
            let status = d.status();
            let hunter = status["heroAction"].as_str().unwrap();
            let p = f.player.position;
            let delta = flat(p - b.pos);
            let behind = delta
                .normalize_or_zero()
                .dot(Quat::from_rotation_y(b.yaw) * Vec3::Z)
                < -0.18;
            let grip = if f.dash.is_none() && f.player.hooks[f.lead_hand()].is_some() {
                f.slot as i32
            } else {
                -1
            };
            writeln!(
                out,
                "{split},{seed},{tick},{},{},{},{action},{counter},{hunter},{grip},{:.1},{:.2},{:.2},{:.2},{:.2},{},{},{},{},{},{},{},{},{},{},{},{:.2},{},{},{},{},{},{},{},{},{}",
                f.vitals.hp, b.vitals.hp, b.vitals.shield, f.arc.to_degrees(),
                f.velocity.length(), p.y, delta.length(), b.seen.distance(p), behind as u8,
                a.hero_hits, a.weak_hits, a.air_hits, a.attempts, a.boss_hits,
                a.uses, a.early, a.dashes, a.escapes, b.reads, a.longest, a.charged_weak,
                status["cables"][0][0].as_str().unwrap(), status["cables"][1][0].as_str().unwrap(),
                swings[0], swings[1], contacts[0], contacts[1], contacts[2], a.tugs
            ).unwrap();
            if d.over > 0. {
                break;
            }
        }
    }
    out.flush().unwrap();
    reach.flush().unwrap();
}
