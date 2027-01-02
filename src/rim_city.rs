//! Destructible districts. One authored instance owns its walls, roof and
//! chimney hulls. The launch piers and perimeter have no district binding.
use super::{demolition::CollapseFx, Player, SceneManager, Setup, World};
use glam::{Vec2, Vec3, Vec3Swizzles};

struct Block {
    id: u32,
    placement: [f32; 3],
    hulls: Vec<usize>,
}

pub(super) struct City {
    first: Vec2,
    pitch: Vec2,
    half: Vec2,
    size: Vec2,
    blocks: Vec<Option<Block>>,
    pub(super) destroyed: u32,
    fx: CollapseFx,
}

impl City {
    fn index(&self, cell: Vec2) -> Option<usize> {
        (cell.cmpge(Vec2::ZERO).all() && cell.cmplt(self.size).all())
            .then_some((cell.x + cell.y * self.size.x) as usize)
    }

    fn cell(&self, at: Vec2) -> Vec2 {
        ((at - self.first) / self.pitch).round()
    }

    pub(super) fn load(
        setup: &Setup,
        world: &World,
        scene: &mut SceneManager,
    ) -> Result<Box<Self>, String> {
        // Street dimensions have already passed Streets::new validation.
        let [dx, dz, cols, rows, road] = setup.street_grid.ok_or("Missing city street grid")?;
        let pitch = Vec2::new(dx, dz);
        let size = Vec2::new(cols, rows);
        let mut city = Box::new(Self {
            first: (Vec2::ONE - size) * pitch * 0.5,
            pitch,
            half: pitch * 0.5 - Vec2::splat(road),
            size,
            blocks: (0..(cols * rows) as usize).map(|_| None).collect(),
            destroyed: 0,
            fx: CollapseFx::new(),
        });
        for &(id, placement @ [x, sy, z]) in &setup.city_blocks {
            let at = Vec2::new(x, z);
            if !at.is_finite() || !sy.is_finite() || sy <= 0. {
                return Err("Invalid city block placement".into());
            }
            let cell = city.cell(at);
            let i = city.index(cell).ok_or("City block outside street grid")?;
            if city.blocks[i].is_some() || at.distance(city.first + city.pitch * cell) > 0.01 {
                return Err("Misaligned or duplicate city block".into());
            }
            city.blocks[i] = Some(Block {
                id,
                placement,
                hulls: Vec::new(),
            });
        }
        // O(hulls) at load. Only geometry contained within a bound parcel is
        // destructible. In particular, never retire the common street floor.
        for (i, b) in world.static_bounds().enumerate() {
            let lo = Vec2::new(b.min_x, b.min_z);
            let hi = Vec2::new(b.max_x, b.max_z);
            let cell = city.cell((lo + hi) * 0.5);
            let Some(slot) = city.index(cell) else {
                continue;
            };
            let Some(block) = &mut city.blocks[slot] else {
                continue;
            };
            let center = city.first + city.pitch * cell;
            if b.min_y >= -0.01 && (hi - center).max(center - lo).cmple(city.half + 0.01).all() {
                block.hulls.push(i);
            }
        }
        if city.blocks.iter().flatten().any(|b| b.hulls.is_empty()) {
            return Err("Missing city building collision hulls".into());
        }
        city.fx.reset(scene, &setup.city_blocks);
        Ok(city)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn advance(
        &mut self,
        scene: &mut SceneManager,
        world: &mut World,
        player: &mut Player,
        at: Vec3,
        velocity: Vec3,
        scale: f32,
        dt: f32,
    ) {
        self.fx.tick(scene, dt);
        if velocity.length_squared() < 0.001 || dt <= 0. {
            return;
        }
        let forward = velocity.normalize();
        // Broad shoulders reach the facade before the feet cross it.
        let point = (at + forward * (0.50 * scale)).xz();
        let radius = scale * 1.36;
        let here = self.cell(point);
        for z in -1..=1 {
            for x in -1..=1 {
                let Some(slot) = self.index(here + Vec2::new(x as f32, z as f32)) else {
                    continue;
                };
                let Some(block) = &self.blocks[slot] else {
                    continue;
                };
                let [cx, _, cz] = block.placement;
                let gap = (point - Vec2::new(cx, cz)).abs() - self.half;
                if gap.max(Vec2::ZERO).length_squared() > radius * radius {
                    continue;
                }
                let block = self.blocks[slot].take().unwrap();
                // Detach only lines on these particular walls. The other
                // wrist may still be attached to the warden or another roof.
                for hand in 0..2 {
                    if player
                        .scenery_tip(hand)
                        .is_some_and(|tip| world.point_on_hulls(tip, &block.hulls))
                    {
                        player.release_hook(hand, None);
                    }
                }
                world.disable_hulls(&block.hulls);
                self.destroyed += 1;
                self.fx.strike(scene, block.id, block.placement, forward);
            }
        }
    }

    pub(super) fn clear(&mut self, scene: &mut SceneManager) {
        self.fx.clear(scene);
    }
}
