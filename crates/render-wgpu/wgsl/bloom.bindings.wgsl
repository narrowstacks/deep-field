// Resources of the bloom passes (bright pass, downsample, blur) and imageFragment, the composite
// that tone maps after them. Their own module, so these bindings don't meet the frame's.

@group(0) @binding(10) var<uniform> F: FrameParams;
@group(0) @binding(18) var<storage, read> blueNoise64: array<u32>;
@group(0) @binding(19) var linearClamp: sampler;
@group(0) @binding(30) var hdr: texture_2d<f32>;
@group(0) @binding(31) var dst: texture_storage_2d<rgba16float, write>;
@group(0) @binding(32) var src: texture_2d<f32>;
@group(0) @binding(33) var glow: texture_2d<f32>;
@group(0) @binding(34) var<uniform> B: vec4<f32>;      // blur direction xy, sigma
