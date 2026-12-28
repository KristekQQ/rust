use crate::{
    player::{Player, STEP},
    spectator::Spectator,
    table::{Gloves, Table},
};
use glam::{vec3, Mat4};
use wasm_bindgen::prelude::*;
use web_sys::HtmlCanvasElement;
use webgpu_wasm::render::state::State;

#[wasm_bindgen]
pub struct Demo {
    state: State,
    table: Table,
    gloves: Gloves,
    viewer: Spectator,
    peaks: [f32; 3],
    ai: Player,
    fraction: f32,
    camera: u8,
    play: crate::play::Play,
    presenting: bool,
}

#[wasm_bindgen]
impl Demo {
    pub async fn create(canvas: HtmlCanvasElement) -> Result<Demo, JsValue> {
        console_error_panic_hook::set_once();
        let mut state = State::new(&canvas, || Ok(())).await?;
        if !matches!(state.backend.as_str(), "BrowserWebGpu" | "Gl") {
            return Err("Není dostupné WebGPU ani WebGL 2.".into());
        }
        state.set_grid_visible(false);
        state.set_light_helpers_visible(false);
        state.set_effects(false, false);
        for (i, bytes) in [
            include_bytes!("../../../native/karambol/assets/reference-room.glb").as_slice(),
            include_bytes!("../../../native/karambol/assets/exterior-rain.glb").as_slice(),
            include_bytes!("../../../native/karambol/assets/glass-impacts.glb").as_slice(),
        ]
        .into_iter()
        .enumerate()
        {
            let mut asset = webgpu_wasm::gltf_loader::parse_model(bytes, &[], &[])?;
            if i == 0 {
                for m in &mut asset.materials {
                    if m.name.as_deref() == Some("Baked warm lamps and rainy skyline")
                        && m.emissive_texture.is_some()
                    {
                        m.base_color_texture = m.emissive_texture.take();
                        m.base_color_factor = [1.; 4];
                        m.emissive_factor = [0.; 3];
                        m.unlit = true;
                    }
                }
            }
            let id = state.import_gltf_model(std::sync::Arc::new(asset))?;
            state.scene.set_object_scale(id, vec3(-1., 1., 1.));
            if i != 0 {
                state.scene.play_model_animation(id, 0, true, 1.)?;
            }
        }
        let mut table = Table::new(&mut state.scene)?;
        table.help(&mut state.scene, false);
        table.mode(&mut state.scene, true);
        let gloves = Gloves::new(&mut state.scene)?;
        let mut demo = Demo {
            gloves,
            viewer: Spectator::default(),
            peaks: [0.; 3],
            state,
            table,
            ai: Player::default(),
            fraction: 0.,
            camera: 0,
            play: crate::play::Play::new()?,
            presenting: false,
        };
        demo.reset();
        Ok(demo)
    }
    pub fn reset(&mut self) {
        self.table.hide_cue(&mut self.state.scene);
        self.ai = Player::default();
        self.viewer = Spectator::default();
        self.peaks = [0.; 3];
        self.ai.step();
        self.fraction = 0.;
    }
    pub fn resize(&mut self, width: u32, height: u32) {
        if !self.presenting {
            self.state.resize(width, height);
        }
    }
    pub fn view(&mut self, id: u8) {
        self.camera = id;
    }
    pub fn impact(&mut self, kind: usize) -> f32 {
        self.peaks.get_mut(kind).map(std::mem::take).unwrap_or(0.)
    }
    pub fn frame(&mut self, seconds: f32) -> Result<u32, JsValue> {
        if self.presenting {
            return Err("Běží VR".into());
        }
        let dt = seconds.clamp(0., 0.2);
        self.fraction += dt;
        let mut elapsed = 0.;
        let mut since_strike = None;
        while self.fraction >= STEP {
            self.fraction -= STEP;
            elapsed += STEP;
            if let Some(strike) = self.ai.step() {
                self.table.strike(self.ai.game.pos[0], &strike);
                since_strike = Some(elapsed);
            }
        }
        let g = &self.ai.game;
        self.peaks = std::mem::take(&mut self.ai.sounds);
        let pose = self.ai.pose.filter(|_| self.ai.addressing());
        self.viewer.update(g.pos[0], pose, elapsed);
        let a = self.state.aspect;
        let (eye, at, up, fov) = self.viewer.camera(self.camera, a);
        self.table.board.viewer(eye);
        self.table.update(
            &mut self.state.scene,
            g,
            elapsed - since_strike.unwrap_or(0.),
            pose,
            false,
            false,
        );
        if let Some((front, rear, axis)) = self.table.demo_hands(g.pos[0], pose) {
            self.gloves
                .hold_controllers(&mut self.state.scene, front, rear, axis);
        } else {
            self.gloves.hide(&mut self.state.scene);
        }
        self.state.set_fixed_camera(eye, at - eye, up, fov, a);
        self.state.update(dt, Mat4::IDENTITY, eye);
        self.state.render()?;
        let flags = if g.moving() { g.hits as u32 + 1 } else { 0 };
        Ok(flags | (g.shots.min(16383) << 3) | (g.score.min(32767) << 17))
    }
}

fn matrix(values: &[f32]) -> Option<Mat4> {
    let m = Mat4::from_cols_array(values.try_into().ok()?);
    (m.is_finite() && m.determinant().abs() > 1e-6).then_some(m)
}

#[wasm_bindgen]
impl Demo {
    pub fn backend(&self) -> String {
        self.state.backend.clone()
    }
    pub fn xr_supported(&self) -> bool {
        self.state.backend == "Gl" || self.state.xr_gpu_supported()
    }
    pub fn xr_device(&self) -> Result<JsValue, JsValue> {
        self.state.xr_device()
    }
    pub fn xr_format(&self) -> String {
        self.state.xr_color_format()
    }
    pub fn xr_active(&mut self, active: bool) {
        if self.presenting == active {
            return;
        }
        self.presenting = active;
        self.play.recenter();
        self.gloves.hide(&mut self.state.scene);
        self.table.hide_cue(&mut self.state.scene);
        self.table.board.hands = false;
        self.table.mode(&mut self.state.scene, !active);
        self.table.help(&mut self.state.scene, active);
        self.peaks = [0.; 3];
    }
    pub fn xr_recenter(&mut self) {
        self.play.recenter();
    }
    pub fn xr_interrupt(&mut self) {
        self.play
            .interrupt(&mut self.state.scene, &mut self.table, &mut self.gloves);
    }
    /// Input layout: head, left/right grip, left/right aim. Zero matrices
    /// denote absent devices. Optional finger data contains two sets of
    /// 25 XYZ triplets in WebXR order. Missing joints are NaN.
    pub fn xr_step(&mut self, dt: f32, poses: &[f32], controls: &[f32]) -> Result<u32, JsValue> {
        if !self.presenting
            || !matches!(poses.len(), 80 | 230)
            || controls.len() != 10
            || !dt.is_finite()
        {
            return Err("Invalid XR input".into());
        }
        let at = |i: usize| matrix(&poses[16 * i..16 * (i + 1)]);
        let head = at(0).ok_or("Missing headset pose")?;
        let dt = dt.clamp(0., 0.1);
        self.state.advance_xr(dt, 1.);
        self.peaks = self.play.step(
            &mut self.state.scene,
            &mut self.table,
            &mut self.gloves,
            dt,
            head,
            [at(1), at(2)],
            [at(3), at(4)],
            controls,
            &poses[80..],
        );
        let g = &self.play.game;
        Ok((g.shots & 65535) | ((g.score & 65535) << 16))
    }
    pub fn xr_eye(
        &mut self,
        proj: &[f32],
        eye: &[f32],
        _idx: usize,
        width: u32,
        height: u32,
        attachment: JsValue,
    ) -> Result<(), JsValue> {
        if !self.presenting {
            return Err("VR není aktivní".into());
        }
        let world = (self.play.reference() * matrix(eye).ok_or("Invalid eye")?).to_cols_array();
        if self.state.backend == "Gl" {
            let (view, pos) =
                webgpu_wasm::render_math::xr_view(proj, &world).ok_or("Invalid projection")?;
            // The opaque Quest XR framebuffer belongs to a second context.
            // Render a normal canvas surface and let the browser transfer it.
            self.state.resize(width, height);
            self.state.render_xr_eye(view, pos)
        } else {
            let (view, pos) = webgpu_wasm::render_math::xr_gpu_view(proj, &world)
                .ok_or("Invalid GPU projection")?;
            self.state.render_xr_gpu_image(view, pos, &attachment)
        }
    }
    pub fn xr_present_gpu(&mut self, frames: js_sys::Array) -> Result<(), JsValue> {
        self.state.present_xr_gpu_frame(&frames)
    }
    pub fn xr_finish(&self) {
        self.state.finish_xr_frame();
    }
}
