//! One pending locomotion step per tracked player. The renderer never waits on the solver.
//! Hand poses, action edges and gameplay remain owned by the current XR callback.
use super::{Hooks, Player, Reel, Shape, Vec3, Winch, World};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Serialize, Deserialize)]
pub(crate) struct Step {
    pub(super) before: Vec3,
    pub(super) height: f32,
    pub(super) hooks: [Option<Vec3>; 2],
    pub(super) hooked: bool,
    pub(super) axis: [f32; 2],
    pub(super) swinging: bool,
    pub(super) wish: Vec3,
    pub(super) sprint: bool,
    pub(crate) simdt: f32,
}

// No tracking history, model handles, attack state, or renderer references cross threads.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Body {
    position: Vec3,
    velocity: Vec3,
    airborne: bool,
    grapple_flight: bool,
    dash_remaining: f32,
    dash_distance: f32,
    winch: [Option<Winch>; 2],
}
impl Body {
    fn read(p: &Player) -> Self {
        Self {
            position: p.position,
            velocity: p.velocity,
            airborne: p.airborne,
            grapple_flight: p.grapple_flight,
            dash_remaining: p.dash_remaining,
            dash_distance: p.dash_distance,
            winch: p.winch,
        }
    }
    fn apply(self, p: &mut Player) {
        p.position = self.position;
        p.velocity = self.velocity;
        p.airborne = self.airborne;
        p.grapple_flight = self.grapple_flight;
        p.dash_remaining = self.dash_remaining;
        p.dash_distance = self.dash_distance;
        p.winch = self.winch;
    }
}

#[derive(Clone, Copy, Serialize, Deserialize)]
struct Input {
    ticket: u64,
    body: Body,
    step: Step,
    yaw: f32,
    dash_direction: Vec3,
    practice: bool,
    reels: [Reel; 2],
    tuning: Hooks,
}
impl Input {
    fn solve(self, world: &World) -> Reply {
        let mut p = Player::new(self.body.position);
        self.body.apply(&mut p);
        p.practice = self.practice;
        p.hooks = self.step.hooks;
        p.reels = self.reels;
        p.hook_tuning = self.tuning;
        p.yaw = self.yaw;
        p.dash_direction = self.dash_direction;
        p.integrate_motion(world, self.step);
        Reply {
            ticket: self.ticket,
            body: Body::read(&p),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Reply {
    ticket: u64,
    body: Body,
}

#[derive(Serialize, Deserialize)]
enum Geometry {
    // The source is normalized. Rebuild the same median tree once, without
    // normalizing planes a second time and perturbing grazing contacts.
    Init(Vec<Shape>, Vec<bool>, Vec<bool>),
    Patch(Vec<(usize, Shape, bool, bool)>),
}
#[derive(Serialize, Deserialize)]
struct Job {
    input: Input,
    geometry: Geometry,
    mobile: Option<Shape>,
    guard: Option<Shape>,
}
impl Job {
    fn capture(world: &mut World, input: Input) -> Self {
        let geometry = match world.physics_edits.as_mut() {
            None => {
                world.physics_edits = Some(Vec::new());
                Geometry::Init(
                    world.shapes.clone(),
                    world.disabled.clone(),
                    world.step_over.clone(),
                )
            }
            Some(ids) => {
                ids.sort_unstable();
                ids.dedup();
                Geometry::Patch(
                    ids.drain(..)
                        .map(|i| {
                            (
                                i,
                                world.shapes[i].clone(),
                                world.disabled[i],
                                world.step_over[i],
                            )
                        })
                        .collect(),
                )
            }
        };
        Self {
            input,
            geometry,
            mobile: world.mobile.clone(),
            guard: world.body_guard.clone(),
        }
    }
}
#[derive(Default)]
struct Solver(Option<World>);
impl Solver {
    fn run(&mut self, job: Job) -> Option<Reply> {
        match job.geometry {
            Geometry::Init(shapes, disabled, step_over) => {
                if shapes.len() != disabled.len() || shapes.len() != step_over.len() {
                    return None;
                }
                let mut world = World::from_normalized(shapes);
                world.disabled = disabled;
                world.step_over = step_over;
                self.0 = Some(world);
            }
            Geometry::Patch(patches) => {
                let world = self.0.as_mut()?;
                for (i, shape, disabled, step_over) in patches {
                    *world.shapes.get_mut(i)? = shape;
                    world.disabled[i] = disabled;
                    world.step_over[i] = step_over;
                }
            }
        }
        let world = self.0.as_mut()?;
        world.mobile = job.mobile;
        world.body_guard = job.guard;
        Some(job.input.solve(world))
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::*;
    use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TryRecvError};
    pub(super) struct Thread {
        tx: SyncSender<Job>,
        rx: Receiver<Reply>,
        busy: bool,
    }
    impl Thread {
        pub(super) fn spawn() -> Option<Self> {
            let (tx, jobs) = sync_channel(1);
            let (done, rx) = sync_channel(1);
            // Dropping the owner disconnects both channels. No join on the XR thread,
            // including when a map is unloaded while a step is in flight.
            std::thread::Builder::new()
                .name("thal-physics".into())
                .spawn(move || {
                    let mut solver = Solver::default();
                    while let Ok(job) = jobs.recv() {
                        let Some(reply) = solver.run(job) else { break };
                        if done.send(reply).is_err() {
                            break;
                        }
                    }
                })
                .ok()?;
            Some(Self {
                tx,
                rx,
                busy: false,
            })
        }
        pub(super) fn poll(&mut self) -> Result<Option<Reply>, ()> {
            match self.rx.try_recv() {
                Ok(reply) => {
                    self.busy = false;
                    Ok(Some(reply))
                }
                Err(TryRecvError::Empty) => Ok(None),
                Err(TryRecvError::Disconnected) => Err(()),
            }
        }
        pub(super) fn submit(&mut self, world: &mut World, input: Input) -> bool {
            if self.busy {
                return true;
            }
            self.busy = self.tx.try_send(Job::capture(world, input)).is_ok();
            self.busy
        }
    }
}

thread_local! {
    // Survives scene replacement on this host. A reply for an old round never
    // matches the first job of the new one, even if its pose is identical.
    static TICKET:std::cell::Cell<u64>=const {std::cell::Cell::new(0)};
}

// Only two moving convex proxies. Reuse their plane storage across steps.
// The following duel tick may already have turned or lowered the boss by the
// time a deadline is missed. Sweeps must see the same pose on both paths.
#[derive(Default)]
struct Proxies {
    mobile: Option<Shape>,
    guard: Option<Shape>,
}
impl Proxies {
    fn capture(&mut self, world: &World) {
        for (saved, current) in [
            (&mut self.mobile, &world.mobile),
            (&mut self.guard, &world.body_guard),
        ] {
            if let (Some(dst), Some(src)) = (saved.as_mut(), current.as_ref()) {
                dst.bounds = src.bounds;
                dst.planes.clone_from(&src.planes);
            } else {
                *saved = current.clone();
            }
        }
    }
    fn swap(&mut self, world: &mut World) {
        std::mem::swap(&mut self.mobile, &mut world.mobile);
        std::mem::swap(&mut self.guard, &mut world.body_guard);
    }
}

#[derive(Default)]
pub(crate) struct Pipeline {
    proxies: Proxies,
    pending: Option<Input>,
    reply: Option<Reply>,
    #[cfg(not(target_arch = "wasm32"))]
    thread: Option<native::Thread>,
    #[cfg(not(target_arch = "wasm32"))]
    attempted: bool,
    #[cfg(target_arch = "wasm32")]
    sent: bool,
    pub(crate) completed: u64,
    pub(crate) fallback: u64,
    pub(crate) invalidated: u64,
}
impl Pipeline {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn enable(&mut self) {
        if !self.attempted {
            self.attempted = true;
            self.thread = native::Thread::spawn();
        }
    }
    pub(crate) fn cancel(&mut self) {
        if self.pending.take().is_some() {
            self.invalidated += 1;
        }
        self.reply = None;
    }
    pub(crate) fn ready(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.thread.is_some()
        }
        #[cfg(target_arch = "wasm32")]
        {
            WEB_ACTIVE.with(|flag| flag.get())
        }
    }
    pub(crate) fn submit(&mut self, world: &mut World, player: &Player, step: Step) {
        debug_assert!(self.pending.is_none());
        let ticket = TICKET.with(|t| {
            let v = t.get().wrapping_add(1);
            t.set(v);
            v
        });
        let input = Input {
            ticket,
            body: Body::read(player),
            step,
            yaw: player.yaw,
            dash_direction: player.dash_direction,
            practice: player.practice,
            reels: player.reels,
            tuning: player.hook_tuning,
        };
        self.proxies.capture(world);
        self.pending = Some(input);
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(worker) = &mut self.thread {
            if !worker.submit(world, input) {
                self.thread = None;
                world.physics_edits = None;
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = world;
            self.sent = false;
        }
    }
    // Consume on the next tracked callback, before reading its new input.
    // The game can supersede an in-flight pose by teleport, impact or grab.
    pub(crate) fn resolve(&mut self, world: &mut World, p: &mut Player) -> Vec3 {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(worker) = &mut self.thread {
            match worker.poll() {
                Ok(Some(reply)) => self.reply = Some(reply),
                Ok(None) => (),
                Err(()) => {
                    self.thread = None;
                    world.physics_edits = None;
                }
            }
        }
        let Some(input) = self.pending.take() else {
            self.reply = None;
            return Vec3::ZERO;
        };
        let reply = self.reply.take();
        // The boss carries an attached hook during its own tick. Preserve
        // its new anchor, but finish the pull earned before the boss moved.
        if Body::read(p) != input.body
            || p.hooks.map(|h| h.is_some()) != input.step.hooks.map(|h| h.is_some())
        {
            self.invalidated += 1;
            return Vec3::ZERO;
        }
        let body = match reply.filter(|r| {
            r.ticket == input.ticket && world.physics_edits.as_ref().is_none_or(Vec::is_empty)
        }) {
            Some(answer) => {
                self.completed += 1;
                answer.body
            }
            None => {
                self.fallback += 1;
                self.proxies.swap(world);
                let body = input.solve(world).body;
                self.proxies.swap(world);
                body
            }
        };
        let delta = body.position - p.position;
        body.apply(p);
        delta
    }
}
#[cfg(target_arch = "wasm32")]
thread_local! {
    pub(crate) static WEB_ACTIVE:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};
    static SOLVER:std::cell::RefCell<Solver>=const{std::cell::RefCell::new(Solver(None))};
}
#[cfg(target_arch = "wasm32")]
impl Pipeline {
    pub(crate) fn take(&mut self, world: &mut World) -> Vec<u8> {
        let Some(input) = self.pending.filter(|_| !self.sent) else {
            return Vec::new();
        };
        self.sent = true;
        bincode::serialize(&Job::capture(world, input)).expect("serializable physics frame")
    }
    pub(crate) fn accept(&mut self, data: &[u8]) -> Result<(), String> {
        let reply: Reply = decode(data)?;
        if self.pending.is_some_and(|j| j.ticket == reply.ticket) {
            self.reply = Some(reply);
        }
        Ok(())
    }
}
#[cfg(any(test, target_arch = "wasm32"))]
fn decode<T: serde::de::DeserializeOwned>(data: &[u8]) -> Result<T, String> {
    use bincode::Options;
    bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .with_limit(8 * 1024 * 1024)
        .reject_trailing_bytes()
        .deserialize(data)
        .map_err(|e| e.to_string())
}
#[cfg(target_arch = "wasm32")]
pub(crate) fn solve(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let job = decode(bytes)?;
    SOLVER.with(|s| {
        let reply = s.borrow_mut().run(job).ok_or("missing physics world")?;
        bincode::serialize(&reply).map_err(|e| e.to_string())
    })
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::super::tests::box_shape;
    use super::*;

    fn start(p: &mut Player, w: &World) -> Step {
        p.begin_motion(w, 1. / 90., [0.2, 0.61], false, false, false, 1.68, None)
            .unwrap()
    }
    #[test]
    fn wire_motion_matches_inline_through_a_cut_and_a_dual_winch_release() {
        let wall = box_shape(Vec3::new(-8., 0., -4.), Vec3::new(8., 6., -2.));
        let mut world = World::new(vec![wall]).unwrap();
        let mut a = Player::new(Vec3::ZERO);
        let mut b = Player::new(Vec3::ZERO);
        let mut pipeline = Pipeline::default();
        let mut solver = Solver::default();
        for i in 0..165 {
            for p in [&mut a, &mut b] {
                p.practice = true;
                p.swing_course = true;
                p.yaw = 0.2;
                if i == 4 {
                    p.dash_direction = Vec3::NEG_Z;
                    p.dash_remaining = 0.13;
                }
                if i == 29 {
                    p.hooks = [
                        Some(Vec3::new(3., 7., -17.)),
                        Some(Vec3::new(-4., 5., -12.)),
                    ];
                    for j in 0..2 {
                        p.set_winch(j, Some(12.));
                        #[cfg(feature = "native-render")]
                        {
                            p.reels[j] = Reel::Held { power: 0.87 };
                        }
                    }
                }
                if i == 53 || i == 72 {
                    p.release_hook(usize::from(i == 72), None);
                }
            }
            match i {
                19 => world.cap_wall(0, Vec3::Y, 1.),
                25 => {
                    world.uncap_wall(0);
                    world.disable_hulls(&[0]);
                }
                105 => {
                    world.enable_hulls(&[0]);
                    world.set_step_over(0);
                }
                _ => {}
            }
            a.step(
                &world,
                1. / 90.,
                [0.2, 0.61],
                false,
                false,
                false,
                1.68,
                None,
            );
            let step = start(&mut b, &world);
            pipeline.submit(&mut world, &b, step);
            let job = Job::capture(&mut world, pipeline.pending.unwrap());
            match &job.geometry {
                Geometry::Init(..) => assert_eq!(i, 0),
                Geometry::Patch(updates) => {
                    assert_eq!(updates.len(), usize::from(matches!(i, 19 | 25 | 105)))
                }
            }
            let bytes = bincode::serialize(&job).unwrap();
            let reply = solver.run(decode(&bytes).unwrap()).unwrap();
            pipeline.reply = Some(decode(&bincode::serialize(&reply).unwrap()).unwrap());
            pipeline.resolve(&mut world, &mut b);
            assert!(Body::read(&a) == Body::read(&b), "motion diverged at {i}");
            assert_eq!(a.stamina, b.stamina);
        }
        assert_eq!(pipeline.completed, 165);
        assert!(b.dash_distance > 0.);
    }
    #[test]
    fn boss_takes_the_hook_with_it_and_both_deadline_paths_keep_the_old_contact() {
        let run = |on_time: bool| {
            let mut w = World::new(vec![]).unwrap();
            w.mobile = Some(box_shape(Vec3::new(-1., 0., -1.), Vec3::new(1., 4., -0.34)));
            let mut p = Player::new(Vec3::ZERO);
            p.practice = true;
            p.swing_course = true;
            p.hooks[0] = Some(Vec3::new(0., 2., -0.34));
            p.velocity = Vec3::NEG_Z * 14.;
            p.airborne = true;
            let mut pipe = Pipeline::default();
            let step = start(&mut p, &w);
            pipe.submit(&mut w, &p, step);
            if on_time {
                pipe.reply = Some(pipe.pending.unwrap().solve(&w));
            }
            let moved = Vec3::new(8., 2., -0.34);
            p.hooks[0] = Some(moved);
            w.pose_target(Vec3::X * 8., glam::Quat::IDENTITY, 1.);
            pipe.resolve(&mut w, &mut p);
            assert_eq!(pipe.invalidated, 0);
            assert_eq!(pipe.completed, u64::from(on_time));
            assert_eq!(p.hooks[0], Some(moved));
            assert!(w.mobile.as_ref().unwrap().bounds.min_x > 5.);
            assert!(p.position.z < 0. && p.position.z > -0.025);
            Body::read(&p)
        };
        assert!(run(true) == run(false));
    }

    #[test]
    fn timeout_and_teleport_do_not_apply_a_late_step() {
        let mut w = World::new(vec![]).unwrap();
        let mut p = Player::new(Vec3::ZERO);
        let mut pipe = Pipeline::default();
        let step = start(&mut p, &w);
        pipe.submit(&mut w, &p, step);
        let old = pipe.pending.unwrap().solve(&w);
        pipe.cancel();
        let step = start(&mut p, &w);
        pipe.submit(&mut w, &p, step);
        pipe.reply = Some(old);
        assert!(pipe.resolve(&mut w, &mut p).length() > 0.);
        assert_eq!(pipe.fallback, 1);
        assert_eq!(pipe.resolve(&mut w, &mut p), Vec3::ZERO);
        let step = start(&mut p, &w);
        pipe.submit(&mut w, &p, step);
        pipe.reply = Some(pipe.pending.unwrap().solve(&w));
        p.position = Vec3::X * 8.;
        assert_eq!(pipe.resolve(&mut w, &mut p), Vec3::ZERO);
        assert_eq!(p.position, Vec3::X * 8.);
        assert_eq!(pipe.invalidated, 2);
        assert_eq!(pipe.completed, 0);
    }
    #[test]
    fn native_thread_returns_a_step_and_world_edits_invalidate_it() {
        let wall = box_shape(Vec3::new(-2., 0., -3.), Vec3::new(2., 2., -1.));
        let mut w = World::new(vec![wall]).unwrap();
        let mut p = Player::new(Vec3::ZERO);
        let mut pipe = Pipeline::default();
        pipe.enable();
        assert!(pipe.ready());
        for i in 0..3 {
            let step = start(&mut p, &w);
            pipe.submit(&mut w, &p, step);
            if i == 1 {
                w.disable_hulls(&[0]);
            }
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
            // Tests only. Runtime never waits on the worker.
            let reply = loop {
                if let Some(reply) = pipe.thread.as_mut().unwrap().poll().unwrap() {
                    break reply;
                }
                assert!(std::time::Instant::now() < deadline);
                std::thread::yield_now();
            };
            assert_eq!(reply.ticket, pipe.pending.unwrap().ticket);
            pipe.reply = Some(reply);
            assert!(pipe.resolve(&mut w, &mut p).length() > 0.);
        }
        assert_eq!((pipe.completed, pipe.fallback), (2, 1));
    }
}
