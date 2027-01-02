//! Stereo overlay geometry for room calibration and head-following status.
use super::{CalibrationNotice, ControllerGuide, FloorGuide};
use glam::{Mat4, Vec2, Vec3};

#[cfg(feature = "thalassa-belfry")]
mod boss_hp;

const MAX_FLOOR_DISTANCE: f32 = 8.;
const MIN_FLOOR_DISTANCE: f32 = 0.05;
const RING_SEGMENTS: usize = 24;
const MAX_POINTS: usize = 5;
const WORLD_VERTICES: usize = (MAX_POINTS + 1) * (RING_SEGMENTS * 12 + 48) + 108 + 3 * 6;
// Up to four 24-character labels and four diagram digits, each with a background quad.
const PANEL_VERTICES: usize = 6 * (4 * (24 * 15 + 1) + 4 * (15 + 1) + 9);
const MAX_VERTICES: usize = WORLD_VERTICES + PANEL_VERTICES;
const STRIDE: u64 = 8 * 4;
type Color = [f32; 4];
const DARK: Color = [0.008, 0.013, 0.022, 1.];
const CYAN: Color = [0.015, 0.85, 1., 1.];
const AMBER: Color = [1., 0.48, 0.015, 1.];
const WHITE: Color = [1., 1., 1., 1.];
const GREEN: Color = [0.20, 1., 0.39, 1.];

pub(super) fn floor_target(aim: Mat4) -> Option<[f32; 3]> {
    let origin = aim.w_axis.truncate();
    let forward = -aim.z_axis.truncate();
    if !origin.is_finite() || !forward.is_finite() || origin.y <= 0. || forward.y >= -1e-4 {
        return None;
    }
    let distance = -origin.y / forward.y;
    if !(MIN_FLOOR_DISTANCE..=MAX_FLOOR_DISTANCE).contains(&distance) {
        return None;
    }
    let hit = origin + distance * forward;
    Some([hit.x, 0., hit.z])
}

struct Vertex {
    point: Vec3,
    color: Color,
}

pub(super) struct RoomMarkers {
    pipeline: wgpu::RenderPipeline,
    buffer: wgpu::Buffer,
    vertices: Vec<Vertex>,
    eye_bytes: Vec<u8>,
}

impl RoomMarkers {
    pub(super) fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("room_markers.wgsl"));
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Calibration room markers"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: STRIDE,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Calibration room marker vertices"),
            size: MAX_VERTICES as u64 * STRIDE * 2,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            pipeline,
            buffer,
            vertices: Vec::with_capacity(MAX_VERTICES),
            eye_bytes: Vec::with_capacity(MAX_VERTICES * STRIDE as usize),
        }
    }

    pub(super) fn prepare(
        &mut self,
        points: &[[f32; 3]],
        head: Vec3,
        aim: Option<Mat4>,
        target: Option<[f32; 3]>,
        tip: Option<[f32; 3]>,
    ) {
        self.vertices.clear();
        if let Some((front_left, front_right, center, forward)) = front_geometry(points) {
            // The front edge is drawn below in amber. Close the other three
            // sides so the taped perimeter is visible through passthrough.
            for i in 1..4 {
                let [ax, _, az] = points[i];
                let [bx, _, bz] = points[(i + 1) % 4];
                let a = Vec3::new(ax, front_left.y, az);
                let b = Vec3::new(bx, front_left.y, bz);
                let side = Vec3::Y.cross(b - a).normalize_or_zero();
                self.line(a, b, side * 0.008, CYAN);
            }
            let side = Vec3::Y.cross(forward);
            let end = center + forward * 0.23;
            let shoulder = end - forward * 0.085;
            for (width, color) in [(0.016, DARK), (0.008, AMBER)] {
                self.line(front_left, front_right, forward * width, color);
                self.line(center - forward * 0.12, end, side * width, color);
                for wing in [-1., 1.] {
                    let start = shoulder + side * (0.065 * wing);
                    let normal = Vec3::Y.cross(end - start).normalize();
                    self.line(start, end, normal * width, color);
                }
            }
        }
        for (index, point) in points.iter().take(MAX_POINTS).enumerate() {
            let center = Vec3::from_array(*point);
            if center.is_finite() {
                let (right, up) = if index < 4 {
                    (Vec3::X, Vec3::Z)
                } else {
                    (billboard_right(center, head), Vec3::Y)
                };
                self.ring(center, right, up, 0.065, AMBER);
                self.number(center + Vec3::Y * 0.145, head, index);
            }
        }
        if let Some(tip) = tip.map(Vec3::from_array).filter(|p| p.is_finite()) {
            let right = billboard_right(tip, head);
            self.ring(tip, right, Vec3::Y, 0.025, CYAN);
            self.cross(tip, right, Vec3::Y, 0.01, WHITE);
        }
        if let Some(aim) = aim.filter(|aim| aim.is_finite()) {
            let origin = aim.w_axis.truncate();
            let start = origin - aim.z_axis.truncate() * 0.035;
            let end = target.map_or(origin - aim.z_axis.truncate() * 3., Vec3::from_array);
            let view = head - (start + end) * 0.5;
            let normal = (end - start).cross(view).normalize_or_zero();
            self.line(start, end, normal * 0.004, DARK);
            self.line(start, end, normal * 0.002, CYAN);
        }
        if let Some(target) = target {
            let center = Vec3::from_array(target) + Vec3::Y * 0.004;
            self.ring(center, Vec3::X, Vec3::Z, 0.075, CYAN);
            self.cross(center, Vec3::X, Vec3::Z, 0.042, WHITE);
        }
        debug_assert!(self.vertices.len() <= MAX_VERTICES);
    }

    pub(super) fn clear(&mut self) {
        self.vertices.clear();
    }

    #[cfg(feature = "thalassa-belfry")]
    pub(super) fn prepare_boss_hp(
        &mut self,
        head: Mat4,
        health: (u32, u32),
        trail: f32,
        skills: webgpu_wasm::rim_game::duel::BladeSkills,
    ) {
        boss_hp::prepare(self, head, health, trail, skills);
    }

    pub(super) fn prepare_controller(&mut self, guide: ControllerGuide, head: Mat4) {
        self.clear();
        let eye = head.w_axis.truncate();
        let right = billboard_right(guide.target, eye);
        let color = if guide.ready { GREEN } else { AMBER };
        let disc = [color[0], color[1], color[2], 0.17];
        let rim = |step: usize| {
            let angle = step as f32 * std::f32::consts::TAU / RING_SEGMENTS as f32;
            let (sin, cos) = angle.sin_cos();
            guide.target + (right * cos + Vec3::Y * sin) * guide.radius
        };
        for step in 0..RING_SEGMENTS {
            self.vertices.extend(
                [guide.target, rim(step), rim(step + 1)].map(|point| Vertex { point, color: disc }),
            );
        }
        self.ring(guide.target, right, Vec3::Y, guide.radius, color);
        self.cross(guide.target, right, Vec3::Y, 0.012, color);
        if let Some(grip) = guide.grip {
            let grip_right = billboard_right(grip, eye);
            self.ring(grip, grip_right, Vec3::Y, 0.016, CYAN);
            self.cross(grip, grip_right, Vec3::Y, 0.006, WHITE);
        }
        let status = if guide.grip.is_none() {
            b"CHYBI PRAVY OVLADAC".as_slice()
        } else if guide.ready {
            b"STISKNI PRAVOU SPOUST".as_slice()
        } else if guide
            .grip
            .is_some_and(|grip| grip.distance_squared(guide.target) <= guide.radius.powi(2))
        {
            b"DRZ RUKU V KLIDU".as_slice()
        } else {
            b"DEJ KURZOR DO TERCE".as_slice()
        };
        let mut title = *b"RUKA 1/8";
        title[5] += guide.index as u8;
        title[7] = b'0' + guide.total as u8;
        let panel = Panel::new(head);
        self.panel_label(&title, panel, -0.07, 0.235, color);
        self.panel_label(guide.label, panel, -0.07, 0.183, WHITE);
        self.panel_label(status, panel, -0.07, 0.131, WHITE);
        debug_assert!(self.vertices.len() <= MAX_VERTICES);
    }

    pub(super) fn prepare_floor_panel(
        &mut self,
        guide: FloorGuide,
        head: Mat4,
        has_aim: bool,
        on_floor: bool,
    ) {
        let panel = Panel::new(head);
        let text_x = -0.153;
        let mut title = *b"PODLAHA 1/2";
        title[8] += guide.index as u8;
        title[10] = b'0' + guide.total as u8;
        self.panel_label(&title, panel, text_x, 0.235, AMBER);
        let labels: [&[u8]; 4] = [
            b"PREDNI LEVY ROH",
            b"PREDNI PRAVY ROH",
            b"ZADNI PRAVY ROH",
            b"ZADNI LEVY ROH",
        ];
        let mut label_index = guide.index;
        let points =
            guide
                .plan
                .unwrap_or([[-1., 0., -1.], [1., 0., -1.], [1., 0., 1.], [-1., 0., 1.]]);
        if guide.total == 2 && points[0][0] > points[1][0] {
            // Neon can store the front edge in either order.
            label_index = 1 - label_index;
        }
        if let Some(label) = labels.get(label_index) {
            self.panel_label(label, panel, text_x, 0.182, WHITE);
        }
        self.plan(panel, points, guide.index);
        let action = if !has_aim {
            b"CHYBI PRAVY OVLADAC".as_slice()
        } else if !on_floor {
            b"MIR NA PODLAHU".as_slice()
        } else {
            b"STISKNI PRAVOU SPOUST".as_slice()
        };
        self.panel_label(action, panel, text_x, 0.129, WHITE);
        if let Some(retry) = guide.retry {
            self.panel_label(retry, panel, text_x, 0.076, AMBER);
        }
        debug_assert!(self.vertices.len() <= MAX_VERTICES);
    }

    pub(super) fn prepare_notice(&mut self, notice: CalibrationNotice, head: Mat4) {
        let (title, action, color): (&[u8], &[u8], _) = match notice {
            CalibrationNotice::AlignFloor => (b"ZAROVNEJ ROHY 1/2", b"DRZ LEVOU SPOUST A B", AMBER),
            CalibrationNotice::FloorReady => (b"PODLAHA HOTOVA", b"CELEM K MOBILU A DRZ B", GREEN),
            CalibrationNotice::SharedFloorReady => {
                (b"KALIBRACE HOTOVA", b"B OPAKUJE KALIBRACI", GREEN)
            }
            CalibrationNotice::HandReady => (b"TERCE HOTOVE", b"OTEVRI OBSERVER", GREEN),
            CalibrationNotice::RoomUnavailable => {
                (b"PRUHLED NEDOSTUPNY", b"DRZ B A ZKUS ZNOVU", AMBER)
            }
        };
        let panel = Panel::new(head);
        self.panel_label(title, panel, 0., 0.235, color);
        self.panel_label(action, panel, 0., 0.182, WHITE);
        debug_assert!(self.vertices.len() <= MAX_VERTICES);
    }

    fn panel_label(&mut self, text: &[u8], panel: Panel, x: f32, y: f32, color: Color) {
        self.label(
            text,
            panel.at(Vec2::new(x, y)),
            panel.right,
            panel.up,
            0.0048,
            color,
        );
    }

    fn plan(&mut self, panel: Panel, corners: [[f32; 3]; 4], current: usize) {
        let Some(points) = diagram_points(corners) else {
            return;
        };
        let origin = Vec2::new(0.197, 0.180);
        let points = points.map(|p| p + origin);
        let pt = |x, y| panel.at(origin + Vec2::new(x, y));
        self.quad(
            [
                pt(-0.109, -0.094),
                pt(0.109, -0.094),
                pt(0.109, 0.094),
                pt(-0.109, 0.094),
            ],
            DARK,
        );
        for (i, &a) in points.iter().enumerate() {
            let b = points[(i + 1) % points.len()];
            let n = (b - a).perp().normalize_or_zero() * 0.0025;
            self.quad(
                [
                    panel.at(a - n),
                    panel.at(b - n),
                    panel.at(b + n),
                    panel.at(a + n),
                ],
                if i == 0 { AMBER } else { CYAN },
            );
        }
        // Draw the current corner last so it stays visible on narrow floor outlines.
        for index in (0..points.len())
            .filter(|&i| i != current)
            .chain(std::iter::once(current))
        {
            let marker = points[index];
            let color = if index == current { GREEN } else { WHITE };
            self.label(
                &[b'1' + index as u8],
                panel.at(marker),
                panel.right,
                panel.up,
                0.0042,
                color,
            );
        }
    }

    fn label(
        &mut self,
        text: &[u8],
        center: Vec3,
        right: Vec3,
        up: Vec3,
        pixel: f32,
        color: Color,
    ) {
        let panel = Panel { center, right, up };
        let half_width = label_width(text, pixel) * 0.5;
        self.rect(
            panel,
            Vec2::new(-half_width - pixel, -3.4 * pixel),
            Vec2::new(half_width + pixel, 3.4 * pixel),
            DARK,
        );
        self.label_text(text, panel, pixel, color);
    }

    fn label_text(&mut self, text: &[u8], panel: Panel, pixel: f32, color: Color) {
        debug_assert!(!text.is_empty() && text.len() <= 24);
        let half_width = label_width(text, pixel) * 0.5;
        for (index, &letter) in text.iter().enumerate() {
            for (row, bits) in glyph(letter).into_iter().enumerate() {
                for column in 0..3 {
                    if bits & (1 << (2 - column)) != 0 {
                        let min = Vec2::new(
                            (index * 4 + column) as f32 * pixel - half_width,
                            (1.5 - row as f32) * pixel,
                        );
                        self.rect(panel, min, min + Vec2::splat(pixel), color);
                    }
                }
            }
        }
    }

    fn rect(&mut self, panel: Panel, min: Vec2, max: Vec2, color: Color) {
        self.quad(
            [
                panel.at(min),
                panel.at(Vec2::new(max.x, min.y)),
                panel.at(max),
                panel.at(Vec2::new(min.x, max.y)),
            ],
            color,
        );
    }

    pub(super) fn encode(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        eye: usize,
        view: &wgpu::TextureView,
        view_projection: Mat4,
        clear: bool,
    ) {
        self.eye_bytes.clear();
        for vertex in &self.vertices {
            let clip = view_projection * vertex.point.extend(1.);
            let [r, g, b, a] = vertex.color;
            for value in clip.to_array().into_iter().chain([r * a, g * a, b * a, a]) {
                self.eye_bytes.extend_from_slice(&value.to_ne_bytes());
            }
        }
        let offset = eye as u64 * MAX_VERTICES as u64 * STRIDE;
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Calibration room markers"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: if clear {
                        wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
                    } else {
                        wgpu::LoadOp::Load
                    },
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        if !self.eye_bytes.is_empty() {
            queue.write_buffer(&self.buffer, offset, &self.eye_bytes);
            pass.set_pipeline(&self.pipeline);
            pass.set_vertex_buffer(
                0,
                self.buffer
                    .slice(offset..offset + self.eye_bytes.len() as u64),
            );
            pass.draw(0..self.vertices.len() as u32, 0..1);
        }
    }

    fn ring(&mut self, center: Vec3, right: Vec3, up: Vec3, radius: f32, color: Color) {
        for (inner, outer, tint) in [(0.77, 1.12, DARK), (0.87, 1., color)] {
            for step in 0..RING_SEGMENTS {
                let direction = |index| {
                    let angle = index as f32 * std::f32::consts::TAU / RING_SEGMENTS as f32;
                    let (sin, cos) = angle.sin_cos();
                    (right * cos + up * sin) * radius
                };
                let a = direction(step);
                let b = direction(step + 1);
                self.quad(
                    [
                        center + a * inner,
                        center + b * inner,
                        center + b * outer,
                        center + a * outer,
                    ],
                    tint,
                );
            }
        }
    }

    fn cross(&mut self, center: Vec3, right: Vec3, up: Vec3, radius: f32, color: Color) {
        self.line(
            center - right * radius,
            center + right * radius,
            up * 0.003,
            color,
        );
        self.line(
            center - up * radius,
            center + up * radius,
            right * 0.003,
            color,
        );
    }

    fn number(&mut self, center: Vec3, head: Vec3, index: usize) {
        const DIGITS: [u8; 5] = [0b000_0110, 0b101_1011, 0b100_1111, 0b110_0110, 0b110_1101];
        const SEGMENTS: [[f32; 4]; 7] = [
            [-1., 2., 1., 2.],
            [1., 2., 1., 0.],
            [1., 0., 1., -2.],
            [-1., -2., 1., -2.],
            [-1., 0., -1., -2.],
            [-1., 2., -1., 0.],
            [-1., 0., 1., 0.],
        ];
        let right = billboard_right(center, head);
        let point = |x, y| center + (right * x + Vec3::Y * y) * 0.018;
        self.quad(
            [
                point(-1.85, -2.65),
                point(1.85, -2.65),
                point(1.85, 2.65),
                point(-1.85, 2.65),
            ],
            DARK,
        );
        for (segment, [x0, y0, x1, y1]) in SEGMENTS.into_iter().enumerate() {
            if DIGITS[index] & (1 << segment) != 0 {
                let normal = (right * (y0 - y1) + Vec3::Y * (x1 - x0)).normalize() * 0.0035;
                self.line(point(x0, y0), point(x1, y1), normal, AMBER);
            }
        }
    }

    fn line(&mut self, a: Vec3, b: Vec3, half_width: Vec3, color: Color) {
        self.quad(
            [
                a - half_width,
                b - half_width,
                b + half_width,
                a + half_width,
            ],
            color,
        );
    }

    fn quad(&mut self, [a, b, c, d]: [Vec3; 4], color: Color) {
        self.vertices
            .extend([a, b, c, a, c, d].map(|point| Vertex { point, color }));
    }
}

#[derive(Clone, Copy)]
struct Panel {
    center: Vec3,
    right: Vec3,
    up: Vec3,
}

impl Panel {
    fn new(head: Mat4) -> Self {
        Self {
            center: head.transform_point3(Vec3::new(0., 0., -0.85)),
            right: head.x_axis.truncate(),
            up: head.y_axis.truncate(),
        }
    }

    fn at(self, point: Vec2) -> Vec3 {
        self.center + self.right * point.x + self.up * point.y
    }
}

fn label_width(text: &[u8], pixel: f32) -> f32 {
    (text.len() * 4 - 1) as f32 * pixel
}

fn diagram_points(corners: [[f32; 3]; 4]) -> Option<[Vec2; 4]> {
    let points = corners.map(|[x, _, z]| Vec2::new(x, -z));
    if points.iter().any(|point| !point.is_finite()) {
        return None;
    }
    let min = points.into_iter().reduce(Vec2::min)?;
    let max = points.into_iter().reduce(Vec2::max)?;
    let extent = max - min;
    if extent.min_element() <= 1e-4 {
        return None;
    }
    let scale = (0.155 / extent.x).min(0.126 / extent.y);
    let center = (min + max) * 0.5;
    Some(points.map(|p| (p - center) * scale))
}

fn glyph(letter: u8) -> [u8; 5] {
    match letter {
        b'0' => [7, 5, 5, 5, 7],
        b'1' => [2, 6, 2, 2, 7],
        b'2' => [6, 1, 2, 4, 7],
        b'3' => [6, 1, 2, 1, 6],
        b'4' => [5, 5, 7, 1, 1],
        b'5' => [7, 4, 6, 1, 6],
        b'6' => [3, 4, 7, 5, 7],
        b'7' => [7, 1, 2, 2, 2],
        b'8' => [7, 5, 7, 5, 7],
        b'9' => [7, 5, 7, 1, 6],
        b'/' => [1, 1, 2, 4, 4],
        b'A' => [2, 5, 7, 5, 5],
        b'B' => [6, 5, 6, 5, 6],
        b'C' => [7, 4, 4, 4, 7],
        b'D' => [6, 5, 5, 5, 6],
        b'E' => [7, 4, 6, 4, 7],
        b'G' => [7, 4, 5, 5, 7],
        b'H' => [5, 5, 7, 5, 5],
        b'I' => [7, 2, 2, 2, 7],
        b'J' => [1, 1, 1, 5, 7],
        b'K' => [5, 5, 6, 5, 5],
        b'L' => [4, 4, 4, 4, 7],
        b'M' => [5, 7, 7, 5, 5],
        b'N' => [5, 7, 7, 7, 5],
        b'O' => [7, 5, 5, 5, 7],
        b'P' => [6, 5, 6, 4, 4],
        b'R' => [6, 5, 6, 5, 5],
        b'S' => [7, 4, 7, 1, 7],
        b'T' => [7, 2, 2, 2, 2],
        b'U' => [5, 5, 5, 5, 7],
        b'V' => [5, 5, 5, 5, 2],
        b'Y' => [5, 5, 2, 2, 2],
        b'Z' => [7, 1, 2, 4, 7],
        _ => [0; 5],
    }
}

fn front_geometry(points: &[[f32; 3]]) -> Option<(Vec3, Vec3, Vec3, Vec3)> {
    let corners: &[[f32; 3]; 4] = points.get(..4)?.try_into().ok()?;
    if corners
        .iter()
        .flatten()
        .any(|coordinate| !coordinate.is_finite())
    {
        return None;
    }
    let [a, b, c, d] = corners.map(|[x, _, z]| Vec3::new(x, 0.006, z));
    let center = (a + b + c + d) * 0.25;
    let edge_normal = Vec3::Y.cross(b - a).try_normalize()?;
    let outward = ((a + b) * 0.5 - center).dot(edge_normal);
    if outward.abs() < 0.005 {
        return None;
    }
    Some((a, b, center, edge_normal * outward.signum()))
}

fn billboard_right(center: Vec3, head: Vec3) -> Vec3 {
    Vec3::Y
        .cross(head - center)
        .try_normalize()
        .unwrap_or(Vec3::X)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn front_indicator_uses_edge_1_2_regardless_of_winding() {
        let corners = [[-1., 0., -3.], [1., 0., -3.], [1., 0., -1.], [-1., 0., -1.]];
        let (_, _, center, forward) = front_geometry(&corners).unwrap();
        assert_eq!(center, Vec3::new(0., 0.006, -2.));
        assert_eq!(forward, -Vec3::Z);
        assert!(front_geometry(&corners[..3]).is_none());
        let reversed = [corners[1], corners[0], corners[3], corners[2]];
        assert_eq!(front_geometry(&reversed).unwrap().3, forward);
    }

    #[test]
    fn floor_target_uses_the_forward_plane_hit_with_bounded_distance() {
        let ray = |angle, y| {
            Mat4::from_rotation_translation(
                glam::Quat::from_rotation_x(angle),
                Vec3::new(1., y, -2.),
            )
        };
        let target = floor_target(ray(-std::f32::consts::FRAC_PI_4, 1.)).unwrap();
        assert!(Vec3::from_array(target).abs_diff_eq(Vec3::new(1., 0., -3.), 1e-5));
        assert!(floor_target(ray(0., 1.)).is_none());
        assert!(floor_target(ray(-0.02, 1.)).is_none());
        assert!(floor_target(ray(0.5, 1.)).is_none());
        assert!(floor_target(ray(-0.5, -1.)).is_none());
        assert!(floor_target(ray(-0.5, f32::NAN)).is_none());
    }

    #[test]
    fn realign_diagram_keeps_canonical_sides_scale_and_corner_order() {
        let corners = [
            [-1.5, 0., -2.],
            [1.5, 0., -2.],
            [1., 0., 0.6],
            [-0.8, 0., 1.],
        ];
        let diagram = diagram_points(corners).unwrap();
        let project = |[x, _, z]: [f32; 3]| Vec2::new(x, -z);
        let scale = (diagram[1] - diagram[0]).x / 3.;
        for (i, &point) in diagram.iter().enumerate() {
            let delta = project(corners[i]) - project(corners[0]);
            assert!((point - diagram[0]).abs_diff_eq(delta * scale, 1e-6));
            assert!(point.x.abs() <= 0.078 && point.y.abs() <= 0.064);
        }
        assert!(diagram[1].x > diagram[0].x);
        assert!(diagram[0].y > diagram[3].y);
        let reversed = [corners[1], corners[0], corners[3], corners[2]];
        assert_eq!(
            diagram_points(reversed).unwrap(),
            [diagram[1], diagram[0], diagram[3], diagram[2]]
        );
        assert!(diagram_points([[0.; 3]; 4]).is_none());
    }

    #[test]
    fn panel_is_fixed_in_eye_coordinates_even_when_looking_at_the_floor() {
        let point = Vec2::new(0.27, 0.18);
        let head = Mat4::from_translation(Vec3::new(2., 1.72, -3.))
            * Mat4::from_rotation_y(0.60)
            * Mat4::from_rotation_x(-1.3);
        let point_in_head = head.inverse().transform_point3(Panel::new(head).at(point));
        assert!(point_in_head.abs_diff_eq(Vec3::new(point.x, point.y, -0.85), 1e-6));
    }

    #[test]
    fn czech_calibration_labels_fit_and_have_all_glyphs() {
        let labels = [
            "PODLAHA 1/2",
            "PODLAHA 1/4",
            "RUKA 1/8",
            "PREDNI LEVY ROH",
            "PREDNI PRAVY ROH",
            "ZADNI PRAVY ROH",
            "ZADNI LEVY ROH",
            "CHYBI PRAVY OVLADAC",
            "MIR NA PODLAHU",
            "STISKNI PRAVOU SPOUST",
            "NESOUHLASI DELKA",
            "ZKONTROLUJ PORADI",
            "ROHY JSOU BLIZKO",
            "DEJ KURZOR DO TERCE",
            "DRZ RUKU V KLIDU",
            "ZAROVNEJ ROHY 1/2",
            "DRZ LEVOU SPOUST A B",
            "DRZ PRAVE B",
            "PODLAHA HOTOVA",
            "KALIBRACE HOTOVA",
            "B OPAKUJE KALIBRACI",
            "CELEM K MOBILU A DRZ B",
            "RUKA 6/8",
            "RUKA 7/8",
            "KONTROLA PRED SEBOU",
            "TERCE HOTOVE",
            "OTEVRI OBSERVER",
            "PRUHLED NEDOSTUPNY",
            "DRZ B A ZKUS ZNOVU",
        ];
        for label in labels {
            assert!(label.len() <= 24, "{label}");
            for letter in label.bytes().filter(|&b| b != b' ') {
                assert_ne!(glyph(letter), [0; 5], "{label}: {}", letter as char);
            }
        }
    }
}
