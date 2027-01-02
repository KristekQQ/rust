// A small unlit receiver. Only its light footprint moves with the emitter.
// The wave phase lives on the world XZ plane, even while the source turns.
    let time = material.transform.z;
    let intensity = -material.transform.w - 1.0;
    let water = o.world.xz;
    let center = material.model[3].xz;
    let to_eye = scene.camera_pos.xz - center;
    let dir = to_eye * inverseSqrt(dot(to_eye, to_eye) + 1.0);
    let offset = water - center;
    let along = dot(offset, dir);
    let lateral = dot(offset, vec2<f32>(dir.y, -dir.x));
    let local = v.uv0 * 2.0 - vec2<f32>(1.0);
    let swell = sin(dot(water, vec2<f32>(2.9, 4.7)) - time * 2.1);
    let chop = sin(dot(water, vec2<f32>(-4.1, 2.3)) + time * 2.64 + 0.73 * swell);
    let flicker = sin(dot(water, vec2<f32>(1.2, -6.9)) + time * 3.42 + chop);
    let drift = vec2<f32>(0.018 * swell + 0.010 * chop, 0.011 * flicker + 0.006 * swell);
    o.uv0 = water * vec2<f32>(0.213, 0.204) + drift + time * vec2<f32>(0.009, -0.015);

    // Low viewing angles stretch the bright line toward the viewer. Keep
    // both the broad penumbra and its highlights inside the receiver.
    let radius = dot(local, local);
    let fade = 1.0 - smoothstep(0.42, 0.96, radius);
    let footprint = max(0.0, 1.0 - dot(local, local * vec2<f32>(2.65, 1.65)));
    let glint_x = lateral + 0.28 * chop + 0.16 * swell;
    let glint_y = along - 1.62 - 0.33 * swell;
    let glint = max(0.0, 1.0 - glint_x * glint_x * 0.235 - glint_y * glint_y * 0.092);
    let crest = 0.77 + 0.22 * chop + 0.19 * flicker;
    let energy = (0.78 * footprint + glint * glint * crest) * intensity * fade;
    o.color = vec4<f32>(1.0 + 0.90 * intensity, 0.86 + 0.73 * intensity, 0.85 + 0.52 * intensity,
                        min(1.0, energy) * o.color.a);
