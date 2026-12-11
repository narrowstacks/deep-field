// Resources of the labels (planet names) blended over a finished frame: a module of its own,
// with a blending pipeline.

@group(0) @binding(0) var<storage, read> labels: array<vec4<f32>>;
@group(0) @binding(1) var<uniform> info: vec4<f32>;
