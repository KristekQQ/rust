use crate::gltf_model::NodeTrs;
use glam::{Quat, Vec3};

// Two bone IK, with an explicit pole to keep the knee/elbow bending on the
// anatomical side. Clamp impossible targets instead of stretching the mesh.
fn solve(a: Vec3, b: Vec3, goal: Vec3, pole: Vec3) -> (Quat, Quat) {
    let (u, v) = (a.length(), b.length());
    if u.min(v) < 1e-4 {
        return (Quat::IDENTITY, Quat::IDENTITY);
    }
    let dir = goal.try_normalize().unwrap_or(Vec3::NEG_Y);
    let d = goal.length().clamp((u - v).abs() + 1e-5, u + v - 1e-5);
    let along = (u * u - v * v + d * d) / (2. * d);
    let bend = (pole - dir * dir.dot(pole))
        .try_normalize()
        .unwrap_or_else(|| dir.any_orthonormal_vector());
    let middle = dir * along + bend * (u * u - along * along).max(0.).sqrt();
    let upper = Quat::from_rotation_arc(a / u, middle.normalize());
    let lower = Quat::from_rotation_arc(b / v, (dir * d - middle).normalize());
    (upper, upper.inverse() * lower)
}

pub(crate) fn limb(j: &mut [NodeTrs], base: usize, target: Vec3, pole: Vec3, end: Quat) {
    let (a, b) = solve(
        j[base + 1].translation,
        j[base + 2].translation,
        target - j[base].translation,
        pole,
    );
    j[base].rotation = a;
    j[base + 1].rotation = b;
    j[base + 2].rotation = (a * b).inverse() * end;
}
