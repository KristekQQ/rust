// Node-local coordinates keep the cells fixed while a limb turns or falls.
fn piece_front(v: Output) -> f32 {
    return dissolve_field(v.piece * material.transform.w) - material.transform.z;
}
fn surface(v: Output, front: bool) -> vec4<f32> {
    let edge = piece_front(v);
    if (edge <= 0.0) { discard; }
    let base = intact_surface(v, front);
    let rim = 1.0 - smoothstep(0.0, 0.075, edge);
    return vec4<f32>(base.rgb + dissolve_radiance(v.color.rgb, rim), base.a);
}
