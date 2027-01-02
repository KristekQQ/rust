// Local, anchored contractions in one shared 7 s atlas. Outer gloss stays still.
    let t = material.transform.z * (1.0 / 7.0);
    let b = o.color.b;
    let dir = (255.0 * o.color.rg - vec2<f32>(128.0)) * (1.0 / 127.0);
    let drift = sin(6.283185307 * (t + b));
    let clock = fract(3.0 * t + b + 0.091 * drift);
    let squeeze = smoothstep(0.0,0.051,clock) * (1.0 - smoothstep(0.051,0.172,clock));
    let recoil = smoothstep(0.11,0.178,clock) * (1.0 - smoothstep(0.178,0.26,clock));
    let flex = sin(6.283185307 * (2.0 * t - b) + 0.47 * drift);
    let stir = 0.0026 * flex + 0.0108 * squeeze - 0.0038 * recoil;
    let twist = 0.0022 * drift + 0.0058 * squeeze - 0.0023 * recoil;
    let shift = (dir * stir + vec2<f32>(-dir.y,dir.x) * twist) * vec2<f32>(0.685, 1.0);
    o.uv4 = v.uv4 + shift;
    let pressure = dot(dir,dir);
    let light = 1.0 + pressure * (0.092 * flex + 0.24 * squeeze - 0.06);
    let impulse = -material.transform.w - 1.0;
    let amber = vec3<f32>(light,light - 0.08 * squeeze * pressure,light - 0.17 * squeeze * pressure);
    o.color = vec4<f32>(amber + vec3<f32>(0.31, 0.85, 0.6) * impulse, o.color.a);
