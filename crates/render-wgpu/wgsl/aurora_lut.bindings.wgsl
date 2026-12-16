// Resources of the scenes' table kernels, their own module: Aurora from Orbit's auroraLUT writes
// the table of the curtains that auroraFragment then samples, and earthFromMoonTerrain writes
// the Moon's ground once for earthFromMoonFragment.

@group(0) @binding(0) var<uniform> F: FrameParams;
@group(0) @binding(1) var<uniform> S: SceneParams;
@group(0) @binding(2) var dst: texture_storage_2d<rgba16float, write>;
