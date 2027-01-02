//! Quest input, stereo timing and visibility for the shared blade effect.
use super::{RimContent, SceneManager, HIDDEN};
use std::time::Instant;
use webgpu_wasm::render::{blade_glow::BladeGlow as Energy, target::RenderView};
pub(crate) struct BladeGlow {
    energy: Energy,
    start: Instant,
    phase: f32,
}
impl BladeGlow {
    pub(crate) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        scene: &SceneManager,
        ids: [u32; 2],
    ) -> Result<Self, String> {
        Ok(Self {
            energy: Energy::new(device, queue, format, scene, ids)?,
            start: Instant::now(),
            phase: 0.,
        })
    }
    pub(crate) fn draw(
        &mut self,
        queue: &wgpu::Queue,
        view: RenderView,
        slot: u32,
        scene: &SceneManager,
        content: &RimContent,
    ) -> Option<&wgpu::RenderBundle> {
        let head = content.player.head()?.matrix.w_axis.truncate();
        if slot != 2 {
            self.phase = self.start.elapsed().as_secs_f32();
        }
        self.energy.draw(
            queue,
            view,
            slot,
            scene,
            content.game.blade_skills(),
            self.phase,
            head,
            |id| {
                content
                    .player
                    .controllers
                    .iter()
                    .position(|c| c.object_id() == Some(id))
                    .is_some_and(|i| content.player.hand(i).is_some())
                    && scene
                        .objects()
                        .get(&id)
                        .is_some_and(|o| o.transform.position != HIDDEN)
            },
        )
    }
}
