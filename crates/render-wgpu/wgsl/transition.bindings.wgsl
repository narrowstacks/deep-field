// Resources of the schedule's transitions, which mix two finished frames. T[0] = progress
// (eased, 0..1), seed, style, -; T[1] = levels and dither of the outgoing and incoming looks.
// Only `blueNoise64` of the dither patterns' resources is reached from here (through ditherAt).

@group(0) @binding(18) var<storage, read> blueNoise64: array<u32>;
@group(0) @binding(19) var mirrored: sampler;
@group(0) @binding(0) var fromTex: texture_2d<f32>;
@group(0) @binding(1) var toTex: texture_2d<f32>;
@group(0) @binding(2) var<uniform> T: array<vec4<f32>, 2>;
