// Resources of Aurora from Orbit's auroraLUT kernel, its own module: it writes the table of the
// curtains that the frame module's auroraFragment then samples.

@group(0) @binding(0) var<uniform> F: FrameParams;
@group(0) @binding(1) var<uniform> S: SceneParams;
@group(0) @binding(2) var dst: texture_storage_2d<rgba16float, write>;
