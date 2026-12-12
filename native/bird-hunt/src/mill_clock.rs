use glam::{Quat, Vec3};
use webgpu_wasm::{cutting::CutMesh, scene::SceneManager};

const CENTER: Vec3 = Vec3::new(-1.40, 3.87, -19.74);
const HIDDEN: Vec3 = Vec3::new(0., -1000., 0.);
const INK: [f32; 3] = [1., 0.93, 0.72];
const AMBER: [f32; 3] = [1., 0.56, 0.14];
const MINT: [f32; 3] = [0.22, 1., 0.84];

fn box_mesh(scene: &mut SceneManager, color: Vec3) -> Result<u32, String> {
    let p = [-0.5, 0.5];
    let vertices = vec![
        Vec3::new(p[0], p[0], p[0]),
        Vec3::new(p[1], p[0], p[0]),
        Vec3::new(p[1], p[1], p[0]),
        Vec3::new(p[0], p[1], p[0]),
        Vec3::new(p[0], p[0], p[1]),
        Vec3::new(p[1], p[0], p[1]),
        Vec3::new(p[1], p[1], p[1]),
        Vec3::new(p[0], p[1], p[1]),
    ];
    let indices = [
        0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 4, 7, 0, 7, 3, 1, 2, 6, 1, 6, 5, 3, 7, 6, 3, 6, 2,
        0, 1, 5, 0, 5, 4,
    ];
    scene.add_triangle_mesh(CutMesh::new(vertices, &indices, color)?)
}

fn text(
    scene: &mut SceneManager,
    font: u32,
    value: &str,
    position: Vec3,
    size: f32,
    width: f32,
    color: [f32; 3],
) -> Result<u32, String> {
    let style = serde_json::json!({"size":size,"maxWidth":width,"align":"center","color":color,"sideIntensity":0.72});
    let id = scene.add_font3d_text(font, value, &style.to_string())?;
    scene.set_object_transform(id, position, Vec3::ZERO, Vec3::new(1., 1., 0.12));
    Ok(id)
}

pub(crate) struct MillClock {
    digits: [u32; 3],
    cue: u32,
    board: u32,
    starter: u32,
    previous_value: String,
    previous_cue: i32,
}

impl MillClock {
    pub(crate) fn new(scene: &mut SceneManager, font: u32) -> Result<Self, String> {
        let body = box_mesh(scene, Vec3::new(0.10, 0.12, 0.105))?;
        scene.set_object_transform(body, CENTER, Vec3::ZERO, Vec3::new(1.73, 0.63, 0.11));
        let face = box_mesh(scene, Vec3::new(0.025, 0.045, 0.038))?;
        scene.set_object_transform(
            face,
            CENTER + Vec3::new(0., 0., 0.08),
            Vec3::ZERO,
            Vec3::new(1.63, 0.53, 0.03),
        );
        let mut digits = [0; 3];
        for (i, x) in [-0.52, 0.12, 0.55].into_iter().enumerate() {
            let drum = box_mesh(scene, Vec3::new(0.075, 0.105, 0.094))?;
            scene.set_object_transform(
                drum,
                CENTER + Vec3::new(x, 0., 0.101),
                Vec3::ZERO,
                Vec3::new(0.405, 0.46, 0.011),
            );
            digits[i] = text(
                scene,
                font,
                "0",
                CENTER + Vec3::new(x, -0.178, 0.108),
                0.38,
                0.34,
                INK,
            )?;
        }
        let cue = text(
            scene,
            font,
            "",
            CENTER + Vec3::new(0., -0.178, 0.108),
            0.38,
            0.34,
            MINT,
        )?;
        scene.set_object_position(cue, HIDDEN);

        // The starter panel sits on the player's initial sightline, mirroring the web cue.
        let yaw = 0.085_f32;
        let origin = Vec3::new(-yaw.sin() * 1.65, 1.505, -yaw.cos() * 1.65);
        let board = box_mesh(scene, Vec3::new(0.63, 0.40, 0.18))?;
        scene.set_object_transform(board, origin, Vec3::Y * yaw, Vec3::new(0.88, 0.31, 0.025));
        scene.set_object_position(board, HIDDEN);
        let starter = text(
            scene,
            font,
            "GET READY",
            origin + Vec3::new(0., 0.04, 0.018),
            0.12,
            0.53,
            INK,
        )?;
        scene.set_object_transform(
            starter,
            origin + Quat::from_rotation_y(yaw) * Vec3::new(0., 0.04, 0.018),
            Vec3::Y * yaw,
            Vec3::new(1., 1., 0.12),
        );
        Ok(Self {
            digits,
            cue,
            board,
            starter,
            previous_value: String::new(),
            previous_cue: -2,
        })
    }

    pub(crate) fn update(
        &mut self,
        scene: &mut SceneManager,
        seconds: f32,
        cue: i32,
    ) -> Result<(), String> {
        let left = seconds.max(0.).ceil() as u32;
        let running = cue < 0;
        let value = if running && seconds > 0. {
            format!("{}{}", left / 60, format_args!("{:02}", left % 60))
        } else {
            String::new()
        };
        if value != self.previous_value {
            for (i, id) in self.digits.iter().enumerate() {
                scene.update_font3d_text(
                    *id,
                    &value
                        .chars()
                        .nth(i)
                        .map(|c| c.to_string())
                        .unwrap_or_default(),
                    &serde_json::json!({"color":if left<=10 { AMBER } else { INK }}).to_string(),
                )?;
            }
            self.previous_value = value;
        }
        if cue != self.previous_cue {
            let label = match cue {
                4 => "GET READY",
                1..=3 => return self.update_cue(scene, cue),
                0 => "GO",
                _ => "",
            };
            scene.update_font3d_text(self.starter, label, "{}")?;
            scene.set_object_position(
                self.starter,
                if cue >= 0 {
                    Vec3::new(-0.140, 1.545, -1.62)
                } else {
                    HIDDEN
                },
            );
            scene.set_object_position(
                self.board,
                if cue >= 0 {
                    Vec3::new(-yaw_offset(), 1.505, -1.65)
                } else {
                    HIDDEN
                },
            );
            scene.update_font3d_text(
                self.cue,
                if cue == 0 { "GO" } else { "" },
                &serde_json::json!({"color":if cue==0 {[0.57,1.,0.26]} else {MINT}}).to_string(),
            )?;
            scene.set_object_position(
                self.cue,
                if cue >= 0 {
                    CENTER + Vec3::new(0., -0.178, 0.108)
                } else {
                    HIDDEN
                },
            );
            self.previous_cue = cue;
        }
        Ok(())
    }

    fn update_cue(&mut self, scene: &mut SceneManager, cue: i32) -> Result<(), String> {
        let value = cue.to_string();
        scene.update_font3d_text(self.starter, &value, "{}")?;
        scene.set_object_position(self.starter, Vec3::new(-0.140, 1.545, -1.62));
        scene.set_object_position(self.board, Vec3::new(-0.140, 1.505, -1.64));
        scene.update_font3d_text(
            self.cue,
            &value,
            &serde_json::json!({"color":MINT}).to_string(),
        )?;
        scene.set_object_position(self.cue, CENTER + Vec3::new(0., -0.178, 0.108));
        self.previous_cue = cue;
        Ok(())
    }
}

fn yaw_offset() -> f32 {
    0.085_f32.sin() * 1.65
}
