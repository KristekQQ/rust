// Signed distance to the two receding ink edges. This mask changes only
// the grade. Both halves and the colour opening use the same scene UV.
fn page_cut(uv: vec2f, aspect: f32, progress: f32, stroke: vec4f) -> f32 {
    let metric = vec2f(aspect,1.);
    let point = (uv - stroke.xy)*metric;
    let normal = vec2f(-stroke.w,stroke.z);
    let along = dot(point, stroke.zw);
    let across = dot(point, normal);
    let bounds = max(stroke.xy, vec2f(1.)-stroke.xy)*metric;
    let breadth = dot(bounds,abs(normal));
    // The projected slash has already reached the lens. Peel both edges
    // apart immediately along that line, without drawing a second swipe.
    let row = along*119.0 + select(71.,0.,across<0.);
    let grain = fract(floor(row)*0.618034+floor(row*0.25)*0.314159);
    let fibre = 1.-abs(2.*fract(row)-1.);
    let tooth = (0.0015+0.012*grain*grain*grain)*fibre;
    let shift = (breadth+0.018)*progress*progress*(1.34-0.34*progress);
    let gap = shift + min(progress*25.,1.)*(0.003+tooth);
    return abs(across)-gap;
}
