struct Output {
    @builtin(position) clip: vec4f,
    @location(0) color: vec4f,
}

@vertex
fn vs(@location(0) clip: vec4f, @location(1) color: vec4f) -> Output {
    return Output(clip, color);
}

@fragment
fn fs(input: Output) -> @location(0) vec4f {
    return input.color;
}
