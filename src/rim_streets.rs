use glam::{Vec2, Vec3, Vec3Swizzles};

/// The lattice includes the perimeter roads. One inset rectangle fills each block.
pub(super) struct Streets {
    pitch: Vec2,
    cells: Vec2,
    half_size: Vec2,
    road: f32,
}

impl Streets {
    pub(super) fn new(
        [dx, dz, columns, rows, half_road]: [f32; 5],
        [left, back, right, front]: [f32; 4],
        scale: f32,
    ) -> Option<Self> {
        let pitch = Vec2::new(dx, dz);
        let cells = Vec2::new(columns, rows);
        let half_size = pitch * cells * 0.5;
        // Reserve the collar's furthest corner for every yaw, plus a small buffer.
        let road = half_road - 1.1_f32.hypot(1.17) * scale - 0.1;
        if !half_size.is_finite()
            || !road.is_finite()
            || !(1. ..=512.).contains(&columns)
            || !(1. ..=512.).contains(&rows)
            || cells != cells.floor()
            || road <= 0.05
            || half_road >= 0.5 * pitch.min_element()
            || left + scale > -half_size.x
            || back + scale > -half_size.y
            || right - scale < half_size.x
            || front - scale < half_size.y
        {
            return None;
        }
        Some(Self {
            pitch,
            cells,
            half_size,
            road,
        })
    }

    fn local(&self, point: Vec3) -> Vec2 {
        point.xz() + self.half_size
    }

    /// Keep a road target in place and project a block target to its closest road edge.
    fn project(&self, point: Vec2) -> Vec2 {
        let line = (point / self.pitch).round().clamp(Vec2::ZERO, self.cells) * self.pitch;
        let delta = point - line;
        if point.cmple(Vec2::ZERO).any()
            || point.cmpge(self.half_size * 2.).any()
            || delta.abs().min_element() <= self.road
        {
            return point;
        }
        if delta.x.abs() <= delta.y.abs() {
            Vec2::new(line.x + delta.x.signum() * self.road, point.y)
        } else {
            Vec2::new(point.x, line.y + delta.y.signum() * self.road)
        }
    }

    fn block(&self, point: Vec2) -> Vec2 {
        (point / self.pitch)
            .floor()
            .clamp(Vec2::ZERO, self.cells - Vec2::ONE)
    }

    fn corners(&self, point: Vec2) -> [Vec2; 4] {
        let cell = self.block(point);
        [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE].map(|d| (cell + d) * self.pitch)
    }

    fn clear(&self, a: Vec2, b: Vec2) -> bool {
        let first = self.block(a.min(b));
        let last = self.block(a.max(b));
        // Long, straight runs can skip their intermediate junctions. For
        // diagonal sight lines, use only a bounded neighborhood.
        let line = ((a + b) * 0.5 / self.pitch).round() * self.pitch;
        let gap = (a - line).abs().max((b - line).abs());
        if gap.min_element() <= self.road + 0.001 {
            return true;
        }
        if (last - first).max_element() > 2. {
            return false;
        }
        let inset = Vec2::splat(self.road + 0.001);
        for z in first.y as i32..=last.y as i32 {
            for x in first.x as i32..=last.x as i32 {
                let corner = Vec2::new(x as f32, z as f32) * self.pitch;
                if crosses_block(a, b, corner + inset, corner + self.pitch - inset) {
                    return false;
                }
            }
        }
        true
    }

    pub(super) fn can_move(&self, from: Vec3, to: Vec3) -> bool {
        self.clear(self.local(from), self.local(to))
    }

    pub(super) fn waypoint(&self, origin: Vec3, target: Vec3) -> Vec3 {
        let from = self.local(origin);
        let aim = self.local(target);
        let goal = self.project(aim);
        let next = if self.clear(from, goal) {
            // Let the warden settle at the building frontage for roof targets.
            // Keep space for a fight when there is a clear path to the player.
            if aim == goal {
                from + (goal - from) * (1. - 8. / (goal - from).length().max(8.))
            } else {
                goal
            }
        } else {
            self.turn(from, goal)
        };
        let next = next - self.half_size;
        Vec3::new(next.x, origin.y, next.y)
    }

    fn turn(&self, from: Vec2, goal: Vec2) -> Vec2 {
        // Every pair of junctions is connected by an axis-aligned shortest
        // path, so only the four local entrances at each end need consideration.
        let starts = self
            .corners(from)
            .map(|p| (p, from.distance(p), self.clear(from, p)));
        let ends = self
            .corners(goal)
            .map(|p| (p, goal.distance(p), self.clear(p, goal)));
        let mut best = f32::INFINITY;
        let mut route = [from; 4];
        for (start, first, can_enter) in starts {
            if !can_enter {
                continue;
            }
            for (end, last, can_leave) in ends {
                let delta = (end - start).abs();
                let distance = first + delta.x + delta.y + last;
                if can_leave && distance < best {
                    best = distance;
                    route = [start, Vec2::new(end.x, start.y), end, goal];
                }
            }
        }

        // Look a few metres past each corner for a smooth turn. The same
        // clearance test also guards the actual velocity-integrated movement.
        let mut point = from;
        let mut remaining = 8.;
        for waypoint in route {
            let distance = point.distance(waypoint);
            if distance > remaining {
                let lookahead = point.lerp(waypoint, remaining / distance);
                return if self.clear(from, lookahead) {
                    lookahead
                } else {
                    point
                };
            }
            if !self.clear(from, waypoint) {
                break;
            }
            point = waypoint;
            remaining -= distance;
        }
        point
    }
}

fn crosses_block(a: Vec2, b: Vec2, min: Vec2, max: Vec2) -> bool {
    let mut enter = 0_f32;
    let mut exit = 1_f32;
    for axis in 0..2 {
        let d = b[axis] - a[axis];
        if d == 0. {
            if a[axis] <= min[axis] || a[axis] >= max[axis] {
                return false;
            }
        } else {
            let near = (min[axis] - a[axis]) / d;
            let far = (max[axis] - a[axis]) / d;
            enter = enter.max(near.min(far));
            exit = exit.min(near.max(far));
        }
    }
    enter < exit
}

#[cfg(test)]
mod tests {
    use super::*;

    fn city() -> Streets {
        Streets::new([65., 61., 19., 20., 12.], [-633., -623., 633., 623.], 4.).unwrap()
    }

    #[test]
    fn rim_city_rejects_corner_cutting_and_checks_the_sweep() {
        let grid = city();
        let a = Vec3::new(0., 0., 0.);
        let b = Vec3::new(32.5, 0., 30.);
        assert!(grid.can_move(a, Vec3::new(32.5, 0., 0.)));
        assert!(grid.can_move(Vec3::new(32.5, 0., 0.), b));
        assert!(!grid.can_move(a, b));
        assert!(!grid.can_move(Vec3::new(10., 0., 0.), Vec3::new(32.5, 0., 25.)));
    }

    #[test]
    fn rim_city_follows_streets_and_reaches_the_closest_roof_frontage() {
        let grid = city();
        for aim in [
            Vec3::new(0., 9., 88.),
            Vec3::new(0., 5., 28.),
            Vec3::new(180., 0., -241.),
            Vec3::new(-590., 0., 560.),
        ] {
            let mut position = Vec3::new(0., 0., -5.);
            let mut velocity = Vec3::ZERO;
            let dt = 1. / 60.;
            for _ in 0..24000 {
                let waypoint = grid.waypoint(position, aim);
                let desired = (waypoint - position).clamp_length_max(6.8);
                velocity += (desired - velocity).clamp_length_max(14. * dt);
                let next = position + velocity * dt;
                if grid.can_move(position, next) {
                    position = next;
                } else {
                    velocity = Vec3::ZERO;
                }
            }
            let target = grid.local(aim);
            let final_point = grid.local(position);
            let distance = if grid.project(target) == target {
                final_point.distance(target) - 8.
            } else {
                final_point.distance(grid.project(target))
            };
            assert!(
                distance.abs() < 0.05,
                "{aim:?} from {position:?}: {distance}"
            );
        }
    }
}
