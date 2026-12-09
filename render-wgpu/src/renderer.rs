//! The GPU side, after Rendering/Renderer.swift: pipelines, the one-time ray bake, per-frame
//! encoding, bloom, and the nearest-neighbor present pass.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::num::NonZeroU64;
use std::rc::Rc;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Instant;

use wgpu::util::DeviceExt;

use crate::config::{BakeKey, SceneKind, WallpaperConfig};
use crate::events::EventSchedule;
use crate::gpu_types::*;
use crate::recovery::GpuHealth;
use crate::render_recipe::recipe_for;
use crate::scene_params::needs_shells;
use crate::shader;

/// Bake texture slots, matching the shaders' binding numbers. Which ones a scene uses is its
/// render recipe's (core/src/render_recipe.rs).
pub use crate::render_recipe::BakeSlot as Slot;

pub const SLOTS: [Slot; 10] = Slot::ALL;

/// The format each slot is baked in. The recipe's formats are the Mac's, which keep some lookups
/// in 16-bit normalized formats and vary a slot's format by scene, but a WGSL storage texture's
/// format is fixed in the shader, so the bake writes one wide format per slot. A pass after the
/// bake copies each into the Mac's format where the GPU can write it (`Renderer::read_format`),
/// so frames read half the bytes or less and the wide textures are let go.
fn slot_format(s: Slot) -> wgpu::TextureFormat {
    use wgpu::TextureFormat as T;
    match s {
        Slot::Sky => T::Rgba16Float,
        Slot::Dir => T::Rg32Float,
        Slot::StarId => T::R32Uint,
        _ => T::Rgba32Float,
    }
}

/// The Mac's format for a slot, which the bake's wide texture is packed into once baked.
fn recipe_format(f: crate::render_recipe::BakeFormat) -> wgpu::TextureFormat {
    use crate::render_recipe::BakeFormat as B;
    use wgpu::TextureFormat as T;
    match f {
        B::Rgba32Float => T::Rgba32Float,
        B::Rgba16Float => T::Rgba16Float,
        B::Rgba16Unorm => T::Rgba16Unorm,
        B::Rgba16Snorm => T::Rgba16Snorm,
        B::Rg16Snorm => T::Rg16Snorm,
        B::R32Float => T::R32Float,
        B::R16Uint => T::R16Uint,
    }
}

/// The WGSL storage format of a format the pack pass writes.
fn wgsl_storage_format(f: wgpu::TextureFormat) -> Option<&'static str> {
    use wgpu::TextureFormat as T;
    Some(match f {
        T::Rgba32Float => "rgba32float",
        T::Rgba16Float => "rgba16float",
        T::Rgba16Unorm => "rgba16unorm",
        T::Rgba16Snorm => "rgba16snorm",
        T::Rg16Snorm => "rg16snorm",
        T::R32Float => "r32float",
        T::R16Uint => "r16uint",
        _ => return None,
    })
}

/// The pack pass: a lookup baked in its wide format, copied into the narrower one it's read in.
fn pack_source(f: wgpu::TextureFormat) -> String {
    let src = if f == wgpu::TextureFormat::R16Uint { "u32" } else { "f32" };
    format!("@group(0) @binding(0) var src: texture_2d<{src}>;\n\
             @group(0) @binding(1) var dst: texture_storage_2d<{fmt}, write>;\n\
             @compute @workgroup_size(8, 8)\n\
             fn pack(@builtin(global_invocation_id) id: vec3<u32>) {{\n\
                 if (any(id.xy >= textureDimensions(src))) {{ return; }}\n\
                 let v = textureLoad(src, id.xy, 0);\n\
                 textureStore(dst, id.xy, v);\n\
             }}\n", fmt = wgsl_storage_format(f).expect("a pack format"))
}

fn compute_pipeline(device: &wgpu::Device, module: &wgpu::ShaderModule, layout: &wgpu::BindGroupLayout, entry: &str) -> wgpu::ComputePipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(layout)], immediate_size: 0 });
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(entry),
        layout: Some(&layout),
        module,
        entry_point: Some(entry),
        compilation_options: Default::default(),
        cache: None,
    })
}

/// The frame textures (scene output before the upscale) are always this format.
pub const CELL_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const HDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// Static per-pixel lookups from a bake.
pub struct Baked {
    /// One per Slot; None where the scene doesn't use the slot (a placeholder is bound).
    textures: Vec<Option<wgpu::Texture>>,
    /// a view of each slot's texture or its placeholder, made once for every frame's bind group
    views: Vec<wgpu::TextureView>,
    /// new for every bake, so a frame's kept bind group knows when its lookups changed
    id: u64,
    pub key: BakeKey,
    /// The core's bake: the camera the rays were traced from, which frames drawn from this bake
    /// reuse, and whether planet orbit-shell crossings were recorded (lensed scenes with planets).
    pub core: crate::frame::Bake,
    pub width: u32,
    pub height: u32,
}

impl Baked {
    /// Whether this bake still serves `c`, or it needs a new one.
    pub fn matches(&self, c: &WallpaperConfig) -> bool {
        self.key == c.bake_key() && self.core.shells == needs_shells(c)
    }
}

static NEXT_BAKE: AtomicU64 = AtomicU64::new(1);

struct BloomTargets {
    /// the scene's linear light, drawn through `hdr_view`
    _hdr: wgpu::Texture,
    hdr_view: wgpu::TextureView,
    /// Ping-pong pairs for the blur: quarter size, then each level half the one before.
    levels: Vec<(wgpu::Texture, wgpu::Texture)>,
    level_views: Vec<(wgpu::TextureView, wgpu::TextureView)>,
}

/// A storage buffer kept between frames: grown when a frame needs more, and bound at the size
/// the frame wrote, so the shader sees exactly the items it was given.
struct Storage {
    buf: wgpu::Buffer,
    bound: u64,
}

impl Storage {
    /// What a bind group made from it depends on: the size bound, and the buffer's size, which
    /// only grows, so a new buffer always differs.
    fn key(&self) -> (u64, u64) {
        (self.bound, self.buf.size())
    }
}

/// What a frame's bind group was made from, besides the frame's own buffers.
struct FrameGroupKey {
    bake: u64,
    scene: SceneKind,
    /// the live and past layers, held so a texture can't be freed and another made at its address
    maps: Vec<Option<Rc<wgpu::Texture>>>,
    /// whether the night, day and sky maps were there (read in the background, they arrive late)
    earth: [bool; 3],
    /// the planets', stars', lights' and sky planets' buffers (`Storage::key`)
    storage: [(u64, u64); 4],
}

impl FrameGroupKey {
    fn same(&self, other: &FrameGroupKey) -> bool {
        self.bake == other.bake && self.scene == other.scene && self.storage == other.storage && self.earth == other.earth
            && self.maps.len() == other.maps.len()
            && self.maps.iter().zip(&other.maps).all(|(a, b)| match (a, b) {
                (Some(a), Some(b)) => Rc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            })
    }
}

/// The bloom passes' bind groups for one set of bloom targets: a down group per level, and a
/// pair of blur groups and a composite group for each level the blur can end on.
struct BloomGroups {
    targets: Rc<BloomTargets>,
    bright: wgpu::BindGroup,
    down: Vec<wgpu::BindGroup>,
    blur: Vec<[wgpu::BindGroup; 2]>,
    image: Vec<wgpu::BindGroup>,
}

/// One frame's buffers and bind groups, kept between frames: the buffers are written with
/// `queue.write_buffer` and the bind groups made again only when a texture they bind changes (a
/// bake, a resize, a Live Earth map swap). Writes land at the next submit, so two frames encoded
/// into one submit (a transition's) each need their own.
pub struct FrameResources {
    frame: wgpu::Buffer,
    events: wgpu::Buffer,
    palette: wgpu::Buffer,
    galaxy: wgpu::Buffer,
    scene: wgpu::Buffer,
    planets: Storage,
    stars: Storage,
    lights: Storage,
    sky_planets: Storage,
    /// the frame parameters the bloom composite reads, with the glow's scale
    image_frame: wgpu::Buffer,
    /// the horizontal and the vertical blur's parameters
    blur: [wgpu::Buffer; 2],
    labels: Storage,
    label_info: wgpu::Buffer,
    frame_group: Option<(FrameGroupKey, wgpu::BindGroup)>,
    aurora_group: Option<wgpu::BindGroup>,
    bloom: Option<BloomGroups>,
    label_group: Option<((u64, u64), wgpu::BindGroup)>,
}

/// A transition's bind group, for as long as its two frames' targets last.
pub struct TransitionPass {
    params: wgpu::Buffer,
    group: wgpu::BindGroup,
}

/// The present pass's bind group, for as long as its cells last.
pub struct PresentPass {
    scale: wgpu::Buffer,
    group: wgpu::BindGroup,
    cells: (u32, u32),
}

pub struct Renderer {
    pub device: Arc<wgpu::Device>,
    pub queue: wgpu::Queue,
    pub adapter_info: wgpu::AdapterInfo,
    /// The Direct3D 12 shader compiler, for Copy Diagnostics (None off Direct3D 12).
    pub dx12_compiler: Option<ShaderCompiler>,
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    start: Instant,
    /// The device's errors and loss, logged rather than panicking (wgpu's default).
    health: Arc<GpuHealth>,

    bake_layout: wgpu::BindGroupLayout,
    sky_layout: wgpu::BindGroupLayout,
    frame_layout: wgpu::BindGroupLayout,
    bright_layout: wgpu::BindGroupLayout,
    down_layout: wgpu::BindGroupLayout,
    blur_layout: wgpu::BindGroupLayout,
    image_layout: wgpu::BindGroupLayout,
    present_layout: wgpu::BindGroupLayout,

    /// By kernel name: the listed scenes' made at the start, the others on first use.
    bake_pipelines: RefCell<HashMap<&'static str, wgpu::ComputePipeline>>,
    /// The pack pass for each narrow format, made the first time a bake needs it.
    pack_pipelines: RefCell<HashMap<wgpu::TextureFormat, (wgpu::ComputePipeline, wgpu::BindGroupLayout)>>,
    bake_module: wgpu::ShaderModule,
    sky_pipeline: wgpu::ComputePipeline,
    bloom_bright: wgpu::ComputePipeline,
    bloom_down: wgpu::ComputePipeline,
    bloom_blur: wgpu::ComputePipeline,
    image_pipeline: wgpu::RenderPipeline,

    frames: Arc<FrameCompiler>,
    present_module: wgpu::ShaderModule,
    present_pipeline_layout: wgpu::PipelineLayout,
    present_pipelines: RefCell<HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>>,

    /// Bound in place of the textures a scene doesn't use, one per slot format.
    placeholders: Vec<wgpu::Texture>,
    /// Bound in place of the Earth maps a scene doesn't use (a filterable 1x1).
    map_placeholder: wgpu::Texture,
    blue_noise: wgpu::Buffer,
    linear_clamp: wgpu::Sampler,
    mip_repeat: wgpu::Sampler,
    bloom_targets: RefCell<HashMap<(u32, u32), Rc<BloomTargets>>>,
    /// The last frame's readback buffer, used again while the size stays: the Customize preview
    /// reads one up to 30 times a second. Only one, so an export's large buffer doesn't stay.
    readback: RefCell<Option<wgpu::Buffer>>,

    /// Fills the aurora's per-frame table of its curtains along the oval (`auroraLUT`).
    aurora_lut_layout: wgpu::BindGroupLayout,
    aurora_lut_pipeline: wgpu::ComputePipeline,
    /// The aurora's table, shared by every view: frames are encoded one after another, and each
    /// fills it before its own scene pass reads it.
    aurora_lut: wgpu::Texture,
    /// Text over finished frames (`labelFragment`), blended onto CELL_FORMAT targets.
    label_layout: wgpu::BindGroupLayout,
    label_pipeline: wgpu::RenderPipeline,
    /// The schedule's transitions between two finished frames (`transitionFragment`).
    transition_layout: wgpu::BindGroupLayout,
    transition_pipeline: wgpu::RenderPipeline,
    /// Linear and mirrored, as the transitions sample a moved frame (Metal's mirrored_repeat).
    mirrored: wgpu::Sampler,
    /// The Earth maps and live layers, loaded on first use.
    pub earth: EarthState,
}

/// Aurora from Orbit's and Live Earth's maps (each set loaded the first time a scene asks), the
/// live cloud and aurora feeds, and the past clouds.
#[derive(Default)]
pub struct EarthState {
    night: crate::earth_maps::Loaded<crate::earth_maps::NightTextures>,
    day: crate::earth_maps::Loaded<crate::earth_maps::DayTextures>,
    sky: crate::earth_maps::Loaded<crate::earth_maps::SkyTextures>,
    pub feeds: crate::live_earth_feeds::LiveEarthFeeds,
    pub history: crate::historical_clouds::HistoricalClouds,
    /// Live Earth's Earth seconds per scene second in this renderer's frames (`--earth-timelapse`,
    /// `render` videos); 0 for real time.
    pub time_lapse: Cell<f64>,
}

/// The aurora table's size: 8192 texels round the pole, about six per cell of the finest ray
/// noise, and two rows. Half floats (Metal uses 32-bit floats where it can filter them; half
/// keeps the edge wiggle to about 3e-5 rad, far under a curtain sheet's width).
const AURORA_LUT_WIDTH: u32 = 8192;

fn tex_entry(binding: u32, vis: wgpu::ShaderStages, sample: wgpu::TextureSampleType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: vis,
        ty: wgpu::BindingType::Texture {
            sample_type: sample,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn storage_tex_entry(binding: u32, format: wgpu::TextureFormat) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::StorageTexture {
            access: wgpu::StorageTextureAccess::WriteOnly,
            format,
            view_dimension: wgpu::TextureViewDimension::D2,
        },
        count: None,
    }
}

fn buffer_entry(binding: u32, vis: wgpu::ShaderStages, storage: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: vis,
        ty: wgpu::BindingType::Buffer {
            ty: if storage {
                wgpu::BufferBindingType::Storage { read_only: true }
            } else {
                wgpu::BufferBindingType::Uniform
            },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn sampler_entry(binding: u32, vis: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: vis,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}

const UNFILTERABLE: wgpu::TextureSampleType = wgpu::TextureSampleType::Float { filterable: false };
const FILTERABLE: wgpu::TextureSampleType = wgpu::TextureSampleType::Float { filterable: true };

/// What a renderer is for, which decides the GPU it asks for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Purpose {
    /// The wallpaper and the Customize preview: always on, so the low-power GPU (the integrated
    /// one on a laptop with two) keeps the discrete GPU asleep and the battery lasting.
    Live,
    /// Snapshots, renders and the benchmark: short jobs, where the fast GPU is the point.
    Command,
}

/// The `DEEPFIELD_GPU` value (`high` or `low`, any case) as a preference, or `None` if unknown.
pub fn parse_gpu_override(value: &str) -> Option<wgpu::PowerPreference> {
    match value.trim().to_ascii_lowercase().as_str() {
        "high" => Some(wgpu::PowerPreference::HighPerformance),
        "low" => Some(wgpu::PowerPreference::LowPower),
        _ => None,
    }
}

/// The preference for `purpose`, unless `over` (a parsed `DEEPFIELD_GPU`) says otherwise.
pub fn power_preference(purpose: Purpose, over: Option<wgpu::PowerPreference>) -> wgpu::PowerPreference {
    over.unwrap_or(match purpose {
        Purpose::Live => wgpu::PowerPreference::LowPower,
        Purpose::Command => wgpu::PowerPreference::HighPerformance,
    })
}

/// `power_preference` with `DEEPFIELD_GPU` read from the environment; an unknown value is logged
/// and ignored.
fn preference_from_env(purpose: Purpose) -> wgpu::PowerPreference {
    let over = std::env::var("DEEPFIELD_GPU").ok().and_then(|v| {
        let parsed = parse_gpu_override(&v);
        if parsed.is_none() {
            deepfield_core::log_warn!("DEEPFIELD_GPU={v:?} is not 'high' or 'low'; ignoring it");
        }
        parsed
    });
    power_preference(purpose, over)
}

/// The compiler a Direct3D 12 renderer turns its shaders into DXIL or DXBC with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ShaderCompiler {
    Dxc,
    Fxc,
}

/// An adapter one instance offered: what it is, and the Direct3D 12 compiler that instance
/// uses (None off Direct3D 12).
#[derive(Debug)]
pub struct Offer<A> {
    pub adapter: A,
    pub device_type: wgpu::DeviceType,
    pub compiler: Option<ShaderCompiler>,
}

impl<A> Offer<A> {
    /// Drawing on the CPU: WARP, lavapipe or another software rasterizer.
    pub fn software(&self) -> bool {
        self.device_type == wgpu::DeviceType::Cpu
    }
}

/// The adapter to draw with. With DXC loaded, wgpu's Direct3D 12 backend hides every GPU without
/// Shader Model 6, which can leave only WARP, the software rasterizer Windows always lists; FXC
/// drives those GPUs. So a software adapter under DXC asks `fxc` for an FXC instance's pick and
/// takes it when that is a real GPU, and keeps the first otherwise (still software).
pub fn choose_adapter<A>(first: Offer<A>, fxc: impl FnOnce() -> Option<Offer<A>>) -> Offer<A> {
    if !first.software() || first.compiler != Some(ShaderCompiler::Dxc) {
        return first;
    }
    match fxc() {
        Some(o) if !o.software() => o,
        _ => first,
    }
}

/// A surface maker for `Renderer::for_surface`, called again on the FXC instance when that one
/// is tried.
type MakeSurface<'a> = &'a dyn Fn(&wgpu::Instance) -> Result<wgpu::Surface<'static>, String>;

/// An instance, the adapter it picked and the surface made from it, before the device is opened.
struct Picked {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    surface: Option<wgpu::Surface<'static>>,
}

impl Renderer {
    /// Picks a GPU for `purpose` and compiles every pipeline, for offscreen work and for
    /// hosts whose every adapter presents to every window (Direct3D 12 and HWNDs). Shader errors
    /// are reported through naga, so they name the WGSL file and line.
    pub fn new(purpose: Purpose) -> Result<Renderer, String> {
        Self::open(purpose, None).map(|(r, _)| r)
    }

    /// A renderer on an adapter that can present to the surface `make` creates from its instance
    /// (on Vulkan not every adapter reaches the compositor), and that surface, for a
    /// `view::View`. Further surfaces come from `instance` and are checked by `View::new`.
    pub fn for_surface(purpose: Purpose,
                       make: impl Fn(&wgpu::Instance) -> Result<wgpu::Surface<'static>, String>)
                       -> Result<(Renderer, wgpu::Surface<'static>), String> {
        let (r, surface) = Self::open(purpose, Some(&make))?;
        Ok((r, surface.ok_or("no surface was made")?))
    }

    /// Drawing on the CPU (no GPU it can use), which ray-marches every scene slowly.
    pub fn software(&self) -> bool {
        self.adapter_info.device_type == wgpu::DeviceType::Cpu
    }

    fn open(purpose: Purpose, make: Option<MakeSurface<'_>>)
            -> Result<(Renderer, Option<wgpu::Surface<'static>>), String> {
        let preference = preference_from_env(purpose);
        let first = Self::pick(Self::instance(dx12_compiler()), make, preference)?;
        let chosen = choose_adapter(first, || {
            deepfield_core::log_warn!("Direct3D 12 with DXC offered only a software adapter; trying FXC");
            trace("FXC (DXC offered only software)");
            match Self::pick(Self::instance(wgpu::Dx12Compiler::Fxc), make, preference) {
                Ok(o) => Some(o),
                Err(e) => {
                    deepfield_core::log_warn!("FXC found no adapter either ({e})");
                    None
                }
            }
        });
        let compiler = chosen.compiler;
        let Picked { instance, adapter, surface } = chosen.adapter;
        let r = Self::with_adapter(instance, adapter, compiler, preference, purpose)?;
        Ok((r, surface))
    }

    /// The adapter `instance` picks for `preference` (one that can present to the surface `make`
    /// creates, if given).
    fn pick((instance, compiler): (wgpu::Instance, Option<ShaderCompiler>), make: Option<MakeSurface<'_>>,
            preference: wgpu::PowerPreference) -> Result<Offer<Picked>, String> {
        let surface = make.map(|m| m(&instance)).transpose()?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: preference,
            compatible_surface: surface.as_ref(),
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .map_err(|_| if surface.is_some() { "no GPU adapter can present to the display" } else { "no GPU adapter found" })?;
        let info = adapter.get_info();
        Ok(Offer {
            device_type: info.device_type,
            compiler: compiler.filter(|_| info.backend == wgpu::Backend::Dx12),
            adapter: Picked { instance, adapter, surface },
        })
    }

    /// An instance on the platform's backends, with Direct3D 12 compiling through `compiler`, and
    /// the compiler it ended up with (None when Direct3D 12 isn't one of the backends).
    fn instance(compiler: wgpu::Dx12Compiler) -> (wgpu::Instance, Option<ShaderCompiler>) {
        // Direct3D 12 on Windows; elsewhere (dev renders on a Mac, Linux CI) the platform's own
        // API: Metal, or Vulkan with lavapipe standing in for a GPU
        let backends = wgpu::Backends::from_env()
            .unwrap_or(if cfg!(windows) { wgpu::Backends::DX12 } else { wgpu::Backends::PRIMARY });
        let make = |compiler: wgpu::Dx12Compiler| {
            wgpu::Instance::new(wgpu::InstanceDescriptor {
                backends,
                backend_options: wgpu::BackendOptions {
                    dx12: wgpu::Dx12BackendOptions { shader_compiler: compiler, ..Default::default() },
                    ..Default::default()
                },
                ..wgpu::InstanceDescriptor::new_without_display_handle()
            })
        };
        let dx12 = backends.contains(wgpu::Backends::DX12);
        let dxc = matches!(compiler, wgpu::Dx12Compiler::DynamicDxc { .. });
        let instance = make(compiler);
        // a DXC that fails to load drops the whole DX12 backend, and then nothing draws; FXC
        // ships with Windows, so it always has a compiler
        if dxc && dx12 && pollster::block_on(instance.enumerate_adapters(wgpu::Backends::DX12)).is_empty() {
            deepfield_core::log_warn!("Direct3D 12 found no adapter with DXC; trying FXC");
            trace("FXC (DXC failed to load)");
            return (make(wgpu::Dx12Compiler::Fxc), Some(ShaderCompiler::Fxc));
        }
        let used = if dxc { ShaderCompiler::Dxc } else { ShaderCompiler::Fxc };
        (instance, dx12.then_some(used))
    }

    fn with_adapter(instance: wgpu::Instance, adapter: wgpu::Adapter, dx12_compiler: Option<ShaderCompiler>,
                    preference: wgpu::PowerPreference, purpose: Purpose) -> Result<Renderer, String> {
        let adapter_info = adapter.get_info();
        trace(&format!("adapter {} {:?} {:?}", adapter_info.name, adapter_info.backend, dx12_compiler));
        // the adapter's own name is logged by the host ("rendering on ..."); info only for the
        // long-running renderers, so a render or snapshot prints nothing extra
        let line = format!("{preference:?} power asked for {purpose:?}, got a {:?} adapter ({})",
                           adapter_info.device_type, adapter_info.name);
        if purpose != Purpose::Live {
            deepfield_core::log_debug!("{line}");
        } else if adapter_info.device_type == wgpu::DeviceType::Cpu {
            deepfield_core::log_warn!("{line}: no usable GPU, so every frame is drawn in software on the CPU");
        } else {
            deepfield_core::log_debug!("{line}");
        }
        // the bake writes eight storage textures in one dispatch, over WebGPU's default of four
        let mut limits = wgpu::Limits::default();
        let supported = adapter.limits();
        limits.max_storage_textures_per_shader_stage = supported.max_storage_textures_per_shader_stage.min(16);
        if limits.max_storage_textures_per_shader_stage < 8 {
            return Err(format!("{} supports only {} storage textures per stage (8 needed)",
                               adapter_info.name, limits.max_storage_textures_per_shader_stage));
        }
        limits.max_texture_dimension_2d = supported.max_texture_dimension_2d;
        // the frame pass reads the ten bake lookups and fourteen Earth maps, over the default 16
        limits.max_sampled_textures_per_shader_stage = supported.max_sampled_textures_per_shader_stage.min(32);
        if limits.max_sampled_textures_per_shader_stage < 24 {
            return Err(format!("{} supports only {} sampled textures per stage (24 needed)",
                               adapter_info.name, limits.max_sampled_textures_per_shader_stage));
        }
        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("deepfield"),
                // GPU timestamps for --benchmark, where the GPU has them
                // and the 16-bit formats the Mac keeps some lookups in, which the pack pass writes
                required_features: adapter.features() & (wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS
                    | wgpu::Features::TEXTURE_FORMAT_16BIT_NORM | wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES),
                required_limits: limits,
                memory_hints: wgpu::MemoryHints::Performance,
                ..Default::default()
            },
        ))
        .map_err(|e| format!("could not open the GPU: {e}"))?;
        // before any pipeline is made, so a failing one is reported, not a panic
        let health = GpuHealth::watch(&device);
        let device = Arc::new(device);

        // wgpu parses and validates each module (so it isn't done here first as well, twice over
        // the frame module's ~6000 lines); on an error, naga's own report names the WGSL file and
        // line. WGSL text rather than naga's IR: given IR, wgpu 23 panicked on a validation error.
        let module = |label: &'static str, parts: &[shader::Part]| -> Result<wgpu::ShaderModule, String> {
            let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
            let desc = wgpu::ShaderModuleDescriptor { label: Some(label), source: wgpu::ShaderSource::Wgsl(shader::join(parts).into()) };
            // SAFETY: the shaders are ours, translated from the Metal the Mac runs natively with
            // no checks, so every index stays in range and every loop ends there too (see
            // `runtime_checks`).
            let m = unsafe { device.create_shader_module_trusted(desc, runtime_checks()) };
            match pollster::block_on(scope.pop()) {
                None => Ok(m),
                Some(e) => {
                    let report = shader::validate(label, parts).err().unwrap_or_else(|| e.to_string());
                    Err(format!("shader module {label} failed to compile:\n{report}"))
                }
            }
        };
        trace("device");
        let bake_module = module("bake", shader::BAKE)?;
        trace("bake module");
        let frame_module = module("frame", shader::FRAME)?;
        let bloom_module = module("bloom", shader::BLOOM)?;
        let present_module = module("present", shader::PRESENT)?;
        let aurora_lut_module = module("auroraLUT", shader::AURORA_LUT)?;
        let label_module = module("labels", shader::LABELS)?;
        let transition_module = module("transition", shader::TRANSITION)?;
        trace("modules");

        let cs = wgpu::ShaderStages::COMPUTE;
        let fs = wgpu::ShaderStages::FRAGMENT;
        let layout = |label: &str, entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(label), entries })
        };

        let mut bake_entries: Vec<_> = [Slot::HitA, Slot::HitB, Slot::Shell0P, Slot::Shell0D, Slot::Shell1P, Slot::Shell1D, Slot::Dir, Slot::Info]
            .iter()
            .map(|s| storage_tex_entry(*s as u32, slot_format(*s)))
            .collect();
        bake_entries.push(buffer_entry(10, cs, false));
        bake_entries.push(buffer_entry(11, cs, false));
        let bake_layout = layout("bake", &bake_entries);
        let sky_layout = layout("sky", &[
            buffer_entry(10, cs, false),
            tex_entry(20, cs, UNFILTERABLE),
            tex_entry(21, cs, UNFILTERABLE),
            storage_tex_entry(22, slot_format(Slot::Sky)),
            storage_tex_entry(23, slot_format(Slot::StarId)),
        ]);
        let mut frame_entries: Vec<_> = SLOTS
            .iter()
            .map(|s| tex_entry(*s as u32, fs, if *s == Slot::StarId { wgpu::TextureSampleType::Uint } else { UNFILTERABLE }))
            .collect();
        for (b, storage) in [(10, false), (11, true), (12, false), (13, false), (14, true), (15, true), (16, false), (17, false), (18, true)] {
            frame_entries.push(buffer_entry(b, fs, storage));
        }
        frame_entries.push(sampler_entry(19, fs));
        // the Earth maps (20 to 32) and the aurora's table (33), the real planets, their sampler
        for b in 20..=33 {
            frame_entries.push(tex_entry(b, fs, FILTERABLE));
        }
        frame_entries.push(buffer_entry(34, fs, true));
        frame_entries.push(sampler_entry(35, fs));
        let frame_layout = layout("frame", &frame_entries);
        let aurora_lut_layout = layout("auroraLUT", &[
            buffer_entry(0, cs, false), buffer_entry(1, cs, false), storage_tex_entry(2, wgpu::TextureFormat::Rgba16Float),
        ]);
        let label_layout = layout("labels", &[buffer_entry(0, fs, true), buffer_entry(1, fs, false)]);
        let bright_layout = layout("bloomBright", &[buffer_entry(10, cs, false), tex_entry(30, cs, UNFILTERABLE), storage_tex_entry(31, HDR_FORMAT)]);
        let down_layout = layout("bloomDown", &[sampler_entry(19, cs), tex_entry(32, cs, FILTERABLE), storage_tex_entry(31, HDR_FORMAT)]);
        let blur_layout = layout("bloomBlur", &[sampler_entry(19, cs), tex_entry(32, cs, FILTERABLE), storage_tex_entry(31, HDR_FORMAT), buffer_entry(34, cs, false)]);
        let image_layout = layout("image", &[
            buffer_entry(10, fs, false), buffer_entry(18, fs, true), sampler_entry(19, fs),
            tex_entry(30, fs, UNFILTERABLE), tex_entry(33, fs, FILTERABLE),
        ]);
        let present_layout = layout("present", &[tex_entry(0, fs, UNFILTERABLE), buffer_entry(1, fs, false)]);
        let transition_layout = layout("transition", &[
            tex_entry(0, fs, FILTERABLE), tex_entry(1, fs, FILTERABLE), buffer_entry(2, fs, false),
            buffer_entry(18, fs, true), sampler_entry(19, fs),
        ]);

        let pipeline_layout = |l: &wgpu::BindGroupLayout| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(l)], immediate_size: 0 })
        };
        let compute = |m: &wgpu::ShaderModule, l: &wgpu::BindGroupLayout, entry: &str| compute_pipeline(&device, m, l, entry);
        // the parked scenes' kernels are made on first use, so they don't slow every start
        let mut bake_pipelines = HashMap::new();
        for s in SceneKind::listed() {
            let entry = s.bake_entry();
            bake_pipelines.entry(entry).or_insert_with(|| compute(&bake_module, &bake_layout, entry));
        }
        trace("bake pipelines");
        let sky_pipeline = compute(&bake_module, &sky_layout, "skyPass");
        let bloom_bright = compute(&bloom_module, &bright_layout, "bloomBright");
        let bloom_down = compute(&bloom_module, &down_layout, "bloomDown");
        let bloom_blur = compute(&bloom_module, &blur_layout, "bloomBlur");
        let image_pipeline = Self::render_pipeline(&device, &bloom_module, &pipeline_layout(&image_layout), "imageFragment", CELL_FORMAT);
        let aurora_lut_pipeline = compute(&aurora_lut_module, &aurora_lut_layout, "auroraLUT");
        let transition_pipeline = Self::render_pipeline(&device, &transition_module, &pipeline_layout(&transition_layout),
                                                        "transitionFragment", CELL_FORMAT);
        // labels: solid letters and a soft shadow blended over the finished frame, its alpha kept
        let label_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("labelFragment"),
            layout: Some(&pipeline_layout(&label_layout)),
            vertex: wgpu::VertexState {
                module: &label_module,
                entry_point: Some("fullscreenVertex"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &label_module,
                entry_point: Some("labelFragment"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: CELL_FORMAT,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::SrcAlpha,
                            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::Zero,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let small = |label: &str, w: u32, h: u32, format: wgpu::TextureFormat, usage: wgpu::TextureUsages| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let map_placeholder = small("map placeholder", 1, 1, wgpu::TextureFormat::Rgba8Unorm, wgpu::TextureUsages::TEXTURE_BINDING);
        let aurora_lut = small("auroraLUT", AURORA_LUT_WIDTH, 2, wgpu::TextureFormat::Rgba16Float,
                               wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING);

        let placeholders = SLOTS
            .iter()
            .map(|s| {
                device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("placeholder"),
                    size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: slot_format(*s),
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
                    view_formats: &[],
                })
            })
            .collect();
        let noise: Vec<u32> = crate::blue_noise::BLUE_NOISE_64.iter().map(|&v| v as u32).collect();
        let blue_noise = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("blueNoise64"),
            contents: bytemuck::cast_slice(&noise),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let linear_clamp = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("linearClamp"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let mirrored = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("mirrored"),
            address_mode_u: wgpu::AddressMode::MirrorRepeat,
            address_mode_v: wgpu::AddressMode::MirrorRepeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        // the Earth maps' sampler: linear with linear mips, wrapping east-west, clamped at the poles
        let mip_repeat = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("mipRepeat"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });

        Ok(Renderer {
            map_placeholder,
            mip_repeat,
            aurora_lut_layout,
            aurora_lut_pipeline,
            aurora_lut,
            label_layout,
            label_pipeline,
            transition_layout,
            transition_pipeline,
            mirrored,
            earth: EarthState::default(),
            frames: Arc::new(FrameCompiler { device: device.clone(), module: frame_module, layout: pipeline_layout(&frame_layout), pipelines: Compiled::default(), cancelled: Default::default() }),
            present_pipeline_layout: pipeline_layout(&present_layout),
            device,
            queue,
            adapter_info,
            dx12_compiler,
            instance,
            adapter,
            start: Instant::now(),
            health,
            bake_layout,
            sky_layout,
            frame_layout,
            bright_layout,
            down_layout,
            blur_layout,
            image_layout,
            present_layout,
            bake_pipelines: RefCell::new(bake_pipelines),
            pack_pipelines: RefCell::new(HashMap::new()),
            bake_module,
            sky_pipeline,
            bloom_bright,
            bloom_down,
            bloom_blur,
            image_pipeline,
            present_module,
            present_pipelines: RefCell::new(HashMap::new()),
            placeholders,
            blue_noise,
            linear_clamp,
            bloom_targets: RefCell::new(HashMap::new()),
            readback: RefCell::new(None),
        })
    }

    /// Seconds since the renderer started (f64, so long orbital periods stay precise).
    pub fn elapsed(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    /// The instant `elapsed` counts from.
    pub fn clock_start(&self) -> Instant {
        self.start
    }

    /// Continues another renderer's clock, so a renderer made again after a lost device carries
    /// the scenes (and Show Me's events, timed on this clock) on where they were.
    pub fn set_clock_start(&mut self, start: Instant) {
        self.start = start;
    }

    /// The GPU device was lost (driver update or reset, adapter removed): nothing drawn with this
    /// renderer shows any more, and some wgpu calls on it panic. Make a new one.
    pub fn is_lost(&self) -> bool {
        self.health.is_lost()
    }

    /// Fails with the first error the GPU reported, for a one-off render whose output is wrong
    /// after any error.
    pub fn check(&self) -> Result<(), String> {
        match self.health.first_error() {
            Some(e) => Err(format!("the GPU reported an error: {e}")),
            None if self.is_lost() => Err("the GPU device was lost".into()),
            None => Ok(()),
        }
    }

    /// How many errors the GPU has reported, so a caller can tell whether its work added any.
    pub fn error_count(&self) -> u32 {
        self.health.error_count()
    }

    /// Fails, before any texture is made, when a frame of `w` x `h` (the shaded size: the output
    /// over the pixel size) is past this GPU's texture limit. The command line allows 16384 a
    /// side, and older GPUs stop at 8192, where making the textures would be a validation error.
    pub fn check_size(&self, w: u32, h: u32) -> Result<(), String> {
        size_fits(w, h, self.device.limits().max_texture_dimension_2d, &self.adapter_info.name)
    }

    fn render_pipeline(device: &wgpu::Device, module: &wgpu::ShaderModule, layout: &wgpu::PipelineLayout,
                       fragment: &str, format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(fragment),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module,
                entry_point: Some("fullscreenVertex"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: Some(fragment),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        })
    }

    /// The scene's pipeline, or None when making it failed or panicked (here or on a warm-up
    /// thread). That is recorded as a GPU error, so `check` fails a one-off render.
    fn frame_pipeline(&self, scene: SceneKind, format: wgpu::TextureFormat) -> Option<Arc<wgpu::RenderPipeline>> {
        self.frames.get((scene.fragment_entry(), format)).map_err(|e| self.health.error(e)).ok()
    }

    /// Makes `c`'s scene pipeline now, if it isn't made yet, and fails if it can't be. The live
    /// wallpaper asks before each frame, so it keeps the last frame and makes a new renderer
    /// (with an empty pipeline cache) rather than present a black one; a one-off render draws
    /// black and fails its `check` instead.
    pub fn scene_pipeline(&self, c: &WallpaperConfig) -> Result<(), String> {
        self.frames.get((c.scene.fragment_entry(), Self::scene_format(c))).map(|_| ())
    }

    /// The format a config's scene pass draws to: linear float light when bloom follows.
    pub fn scene_format(c: &WallpaperConfig) -> wgpu::TextureFormat {
        if c.bloom + c.scene.extra_bloom() > 0.0 { HDR_FORMAT } else { CELL_FORMAT }
    }

    /// Both formats a scene pass can draw to, `c`'s first: a host warms both, so turning bloom on
    /// or off doesn't compile on the render thread.
    pub fn scene_formats(c: &WallpaperConfig) -> [wgpu::TextureFormat; 2] {
        let f = Self::scene_format(c);
        [f, if f == HDR_FORMAT { CELL_FORMAT } else { HDR_FORMAT }]
    }

    /// Compiles every listed scene's pipeline in each format on `threads` background threads, so
    /// switching scenes or drawing a gallery doesn't wait about half a second per scene for
    /// shader translation. `first` in the first format is compiled alone before the rest start,
    /// so the first frame's pipeline doesn't share the CPU with the others (on Metal, wgpu also
    /// holds a device lock through each compile); the later formats come last. Returns at once; a scene asked for meanwhile waits only for its
    /// own.
    pub fn warm(&self, first: SceneKind, formats: &[wgpu::TextureFormat], threads: usize) {
        let mut scenes = SceneKind::listed();
        scenes.sort_by_key(|s| *s != first);
        let mut keys: Vec<(&'static str, wgpu::TextureFormat)> = Vec::new();
        for f in formats {
            for s in &scenes {
                let k = (s.fragment_entry(), *f);
                if !keys.contains(&k) {
                    keys.push(k);
                }
            }
        }
        let frames = self.frames.clone();
        let threads = threads.max(1);
        // shader translation recurses deeply, past a default thread stack (here and in the pool)
        let _ = std::thread::Builder::new().name("shader warmup".into()).stack_size(64 << 20).spawn(move || {
            if let Some(k) = keys.first() {
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| frames.get(*k)));
            }
            let next = std::sync::atomic::AtomicUsize::new(1);
            std::thread::scope(|s| {
                for _ in 0..threads {
                    let _ = std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(s, || loop {
                        // a renderer dropped (one made again after a lost device) stops its warm-up
                        if frames.cancelled.load(std::sync::atomic::Ordering::Relaxed) {
                            break;
                        }
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(k) = keys.get(i) else { break };
                        // one pipeline that panics (its waiters get the error) doesn't stop the rest
                        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| frames.get(*k)));
                    });
                }
            });
            trace("shaders warm");
        });
    }

    /// Trace every pixel's light ray once, then the sky pass. Reruns only when the size or a
    /// bake-affecting setting changes; textures of `old` are reused where the size matches.
    pub fn bake(&self, w: u32, h: u32, c: &WallpaperConfig, old: Option<Baked>) -> Baked {
        let recipe = recipe_for(c);
        let mut old_textures = old.map(|b| (b.width, b.height, b.textures));
        let make = |format: wgpu::TextureFormat| self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("bake"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
        });
        // Each used slot's texture as the frames read it, in the Mac's format where this GPU can
        // write that (reused from the last bake when it has the same size and format), and the
        // wide one the bake kernels write, which is a separate texture, dropped once packed, only
        // where the two differ.
        let mut textures: Vec<Option<wgpu::Texture>> = Vec::new();
        let mut wide: Vec<Option<wgpu::Texture>> = Vec::new();
        for (i, s) in SLOTS.iter().enumerate() {
            let Some(f) = recipe.slots[i] else {
                textures.push(None);
                wide.push(None);
                continue;
            };
            let format = self.read_format(*s, recipe_format(f));
            let reuse = match &mut old_textures {
                Some((ow, oh, t)) if *ow == w && *oh == h && t[i].as_ref().is_some_and(|t| t.format() == format) => t[i].take(),
                _ => None,
            };
            textures.push(Some(reuse.unwrap_or_else(|| make(format))));
            wide.push((format != slot_format(*s)).then(|| make(slot_format(*s))));
        }
        let core = crate::frame::bake(c, w, h);
        let (p, tde) = (core.params, core.scene);
        let pbuf = self.uniform(bytemuck::bytes_of(&p));
        crate::uniform_tap::record("bake", &[p]);
        crate::uniform_tap::record("bakeScene", &[tde]);
        let tbuf = self.uniform(bytemuck::bytes_of(&tde));
        let views: Vec<wgpu::TextureView> = (0..SLOTS.len())
            .map(|i| textures[i].as_ref().unwrap_or(&self.placeholders[i]).create_view(&Default::default()))
            .collect();
        // what the bake and sky passes write: the wide texture where the slot is packed after
        let bake_views: Vec<wgpu::TextureView> = (0..SLOTS.len())
            .map(|i| match &wide[i] {
                Some(t) => t.create_view(&Default::default()),
                None => views[i].clone(),
            })
            .collect();

        let mut entries: Vec<wgpu::BindGroupEntry> = [Slot::HitA, Slot::HitB, Slot::Shell0P, Slot::Shell0D, Slot::Shell1P, Slot::Shell1D, Slot::Dir, Slot::Info]
            .iter()
            .map(|s| wgpu::BindGroupEntry { binding: *s as u32, resource: wgpu::BindingResource::TextureView(&bake_views[*s as usize]) })
            .collect();
        entries.push(wgpu::BindGroupEntry { binding: 10, resource: pbuf.as_entire_binding() });
        entries.push(wgpu::BindGroupEntry { binding: 11, resource: tbuf.as_entire_binding() });
        let bake_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("bake"), layout: &self.bake_layout, entries: &entries });
        let sky_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sky"),
            layout: &self.sky_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 10, resource: pbuf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 20, resource: wgpu::BindingResource::TextureView(&bake_views[Slot::Dir as usize]) },
                wgpu::BindGroupEntry { binding: 21, resource: wgpu::BindingResource::TextureView(&bake_views[Slot::Info as usize]) },
                wgpu::BindGroupEntry { binding: 22, resource: wgpu::BindingResource::TextureView(&bake_views[Slot::Sky as usize]) },
                wgpu::BindGroupEntry { binding: 23, resource: wgpu::BindingResource::TextureView(&bake_views[Slot::StarId as usize]) },
            ],
        });
        let pipeline = self.bake_pipelines.borrow_mut().entry(recipe.bake)
            .or_insert_with(|| compute_pipeline(&self.device, &self.bake_module, &self.bake_layout, recipe.bake))
            .clone();
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("bake"), timestamp_writes: None });
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &bake_group, &[]);
            pass.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
        }
        {
            // a second pass, so it sees the finished ray bake: sky lookups, filtered by how much
            // lensing squeezes the sky into each pixel
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("sky"), timestamp_writes: None });
            pass.set_pipeline(&self.sky_pipeline);
            pass.set_bind_group(0, &sky_group, &[]);
            pass.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
        }
        for (i, src) in bake_views.iter().enumerate() {
            if let (Some(_), Some(dst)) = (&wide[i], &textures[i]) {
                self.encode_pack(&mut enc, src, &views[i], dst.format(), w, h);
            }
        }
        self.queue.submit([enc.finish()]);
        let id = NEXT_BAKE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Baked { textures, views, id, key: c.bake_key(), core, width: w, height: h }
    }

    /// The format a slot is read in: the Mac's (`want`), where this device can write it from a
    /// compute shader, which takes the 16-bit normalized ones' optional feature; else the wide one
    /// the bake writes. `DEEPFIELD_WIDE_BAKE=1` keeps every slot wide.
    fn read_format(&self, s: Slot, want: wgpu::TextureFormat) -> wgpu::TextureFormat {
        let wide = slot_format(s);
        if want == wide || wgsl_storage_format(want).is_none() || std::env::var_os("DEEPFIELD_WIDE_BAKE").is_some_and(|v| v == "1") {
            return wide;
        }
        let features = self.device.features();
        let usages = if features.contains(wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES) {
            self.adapter.get_texture_format_features(want).allowed_usages
        } else {
            want.guaranteed_format_features(features).allowed_usages
        };
        if features.contains(want.required_features()) && usages.contains(wgpu::TextureUsages::STORAGE_BINDING) { want } else { wide }
    }

    /// Copies a baked lookup from its wide texture (`src`) into `dst`, in `format`.
    fn encode_pack(&self, enc: &mut wgpu::CommandEncoder, src: &wgpu::TextureView, dst: &wgpu::TextureView,
                   format: wgpu::TextureFormat, w: u32, h: u32) {
        let mut pipelines = self.pack_pipelines.borrow_mut();
        let (pipeline, layout) = pipelines.entry(format).or_insert_with(|| {
            let sample = if format == wgpu::TextureFormat::R16Uint { wgpu::TextureSampleType::Uint } else { UNFILTERABLE };
            let layout = self.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("pack"),
                entries: &[tex_entry(0, wgpu::ShaderStages::COMPUTE, sample), storage_tex_entry(1, format)],
            });
            let module = self.device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("pack"),
                source: wgpu::ShaderSource::Wgsl(pack_source(format).into()),
            });
            (compute_pipeline(&self.device, &module, &layout, "pack"), layout)
        });
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("pack"),
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(src) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(dst) },
            ],
        });
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("pack"), timestamp_writes: None });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
    }

    fn uniform(&self, bytes: &[u8]) -> wgpu::Buffer {
        self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytes, usage: wgpu::BufferUsages::UNIFORM })
    }

    /// An empty uniform buffer for a `T`, written each frame.
    fn uniform_for<T>(&self, label: &str) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: std::mem::size_of::<T>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    fn storage_buffer(&self, size: u64) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// Writes `items` (one default item when there are none: a binding needs one), growing the
    /// buffer when they don't fit.
    fn write_storage<T: bytemuck::Pod + Default>(&self, s: &mut Storage, items: &[T]) {
        let one = [T::default()];
        let bytes: &[u8] = bytemuck::cast_slice(if items.is_empty() { &one } else { items });
        let len = bytes.len() as u64;
        if len > s.buf.size() {
            s.buf = self.storage_buffer(len.next_power_of_two());
        }
        self.queue.write_buffer(&s.buf, 0, bytes);
        s.bound = len;
    }

    /// A storage buffer's binding at the size last written.
    fn bound(s: &Storage) -> wgpu::BindingResource<'_> {
        wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &s.buf, offset: 0, size: NonZeroU64::new(s.bound) })
    }

    /// Buffers for frames drawn over and over (a view's), one set per frame in a submit.
    pub fn frame_resources(&self) -> FrameResources {
        let storage = || Storage { buf: self.storage_buffer(256), bound: 0 };
        FrameResources {
            frame: self.uniform_for::<FrameParams>("frame"),
            events: self.uniform_for::<EventsGpu>("events"),
            palette: self.uniform_for::<PaletteGpu>("palette"),
            galaxy: self.uniform_for::<GalaxyGpu>("galaxy"),
            scene: self.uniform_for::<SceneParamsGpu>("scene"),
            planets: storage(),
            stars: storage(),
            lights: storage(),
            sky_planets: storage(),
            image_frame: self.uniform_for::<FrameParams>("image frame"),
            blur: [self.uniform_for::<V4>("blur"), self.uniform_for::<V4>("blur")],
            labels: storage(),
            label_info: self.uniform_for::<V4>("label info"),
            frame_group: None,
            aurora_group: None,
            bloom: None,
            label_group: None,
        }
    }

    pub fn make_target(&self, w: u32, h: u32, extra: wgpu::TextureUsages) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cells"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: CELL_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | extra,
            view_formats: &[],
        })
    }

    /// Encodes one frame of the scene into `target` (CELL_FORMAT, the shaded size). With bloom
    /// on, the scene renders its linear light to a float texture and the bloom passes and the
    /// final tone map and dither (imageFragment) follow; with it off the scene pass finishes the
    /// image itself. A one-off: frames drawn over and over keep a `FrameResources`.
    #[allow(clippy::too_many_arguments)]
    pub fn encode_frame(&self, enc: &mut wgpu::CommandEncoder, target: &wgpu::Texture, baked: &Baked, elapsed: f64,
                        c: &WallpaperConfig, events: &EventSchedule, demo: &HashMap<u64, f64>) {
        self.encode_frame_orbit(&mut self.frame_resources(), enc, target, baked, elapsed, 0.0, c, events, demo, None);
    }

    /// `encode_frame` at `wall_clock` (Unix seconds), for frames drawn together that must show
    /// Live Earth at the same moment (a transition's two looks).
    #[allow(clippy::too_many_arguments)]
    pub fn encode_frame_at(&self, enc: &mut wgpu::CommandEncoder, target: &wgpu::Texture, baked: &Baked, elapsed: f64,
                           wall_clock: f64, c: &WallpaperConfig, events: &EventSchedule, demo: &HashMap<u64, f64>) {
        self.encode(&mut self.frame_resources(), enc, target, baked, elapsed, 0.0, wall_clock, c, events, demo, None, false);
    }

    /// `encode_frame` for a look on screen, with its kept buffers, its shaders' clock counted
    /// from `clock_base` (`rebase_clock`), at `wall_clock` (Unix seconds, read once for everything
    /// drawn this pass). Frames follow each other, so an Earth scene's maps are read on a worker
    /// thread rather than stalling one (its stand-ins show for the first few).
    #[allow(clippy::too_many_arguments)]
    pub fn encode_frame_clocked(&self, res: &mut FrameResources, enc: &mut wgpu::CommandEncoder, target: &wgpu::Texture,
                                baked: &Baked, elapsed: f64, clock_base: f64, wall_clock: f64, c: &WallpaperConfig,
                                events: &EventSchedule, demo: &HashMap<u64, f64>) {
        self.encode(res, enc, target, baked, elapsed, clock_base, wall_clock, c, events, demo, None, true);
    }

    /// `encode_frame`, with planets and star orbits held at `orbit_time` if given (phone loops,
    /// which are too short for an orbit to read as motion and have to come round to the start).
    /// `res` must not be used for another frame before this one is submitted. Reads the clock for
    /// the frame (Live Earth's moment when it isn't frozen).
    #[allow(clippy::too_many_arguments)]
    pub fn encode_frame_orbit(&self, res: &mut FrameResources, enc: &mut wgpu::CommandEncoder, target: &wgpu::Texture,
                              baked: &Baked, elapsed: f64, clock_base: f64, c: &WallpaperConfig, events: &EventSchedule,
                              demo: &HashMap<u64, f64>, orbit_time: Option<f64>) {
        let now = crate::scenes::live_earth::now();
        self.encode(res, enc, target, baked, elapsed, clock_base, now, c, events, demo, orbit_time, false);
    }

    /// A frame, with the Earth maps read in the `background` (see `earth_maps::Loaded`).
    #[allow(clippy::too_many_arguments)]
    fn encode(&self, res: &mut FrameResources, enc: &mut wgpu::CommandEncoder, target: &wgpu::Texture, baked: &Baked,
              elapsed: f64, clock_base: f64, wall_clock: f64, c: &WallpaperConfig, events: &EventSchedule,
              demo: &HashMap<u64, f64>, orbit_time: Option<f64>, background: bool) {
        let (tw, th) = (target.width(), target.height());
        let bloom_amount = c.bloom + c.scene.extra_bloom();
        let bloom = bloom_amount > 0.0;
        let input = crate::frame::FrameInput {
            elapsed, clock_base, width: tw, height: th, events, demo, orbit_time, bloom_on: bloom, wall_clock,
            earth_time_lapse: self.earth.time_lapse.get(),
        };
        let crate::frame::Frame { camera: _, frame: mut f, palette, events: ev, galaxy, mut scene, planets, stars, lights,
                                  sky_planets, labels } = crate::frame::frame(c, &baked.core, &input);
        // the Earth maps and live layers the scene has (the flags in its parameters say which)
        let mut maps: Vec<Option<Rc<wgpu::Texture>>> = vec![None; 13];
        match c.scene {
            SceneKind::AuroraOrbit => {
                // the real Earth at night, if its maps are there (S.g.z tells the shader)
                let night = self.night_maps(background);
                scene.g[2] = if night.is_some() { 1.0 } else { 0.0 };
            }
            SceneKind::LiveEarth => maps = self.live_earth_maps(c, &input, &mut scene, background),
            _ => {}
        }

        {
            use crate::uniform_tap::record;
            record("planets", &planets);
            record("stars", &stars);
            record("lights", &lights);
            if c.scene == SceneKind::LiveEarth {
                record("skyPlanets", &sky_planets);
                record("labels", &labels);
            }
            record("frame", &[f]);
            record("events", &[ev]);
            record("palette", &[palette]);
            record("galaxy", &[galaxy]);
            record("scene", &[scene]);
        }
        let q = &self.queue;
        q.write_buffer(&res.frame, 0, bytemuck::bytes_of(&f));
        q.write_buffer(&res.events, 0, bytemuck::bytes_of(&ev));
        q.write_buffer(&res.palette, 0, bytemuck::bytes_of(&palette));
        q.write_buffer(&res.galaxy, 0, bytemuck::bytes_of(&galaxy));
        q.write_buffer(&res.scene, 0, bytemuck::bytes_of(&scene));
        self.write_storage(&mut res.planets, &planets);
        self.write_storage(&mut res.stars, &stars);
        self.write_storage(&mut res.lights, &lights);
        self.write_storage(&mut res.sky_planets, &sky_planets);
        let storage = [res.planets.key(), res.stars.key(), res.lights.key(), res.sky_planets.key()];
        let e = &self.earth;
        let earth = [e.night.ready().is_some(), e.day.ready().is_some(), e.sky.ready().is_some()];
        let key = FrameGroupKey { bake: baked.id, scene: c.scene, maps, storage, earth };
        if !res.frame_group.as_ref().is_some_and(|(k, _)| k.same(&key)) {
            let group = self.frame_group(res, baked, c, &key.maps);
            res.frame_group = Some((key, group));
        }
        if c.scene == SceneKind::AuroraOrbit {
            // the aurora's table pass goes first, so the scene pass reads this frame's table
            self.encode_aurora_lut(enc, res);
        }

        let bloom_targets = if bloom { Some(self.bloom_targets(tw, th)) } else { None };
        match &bloom_targets {
            Some(t) if !res.bloom.as_ref().is_some_and(|b| Rc::ptr_eq(&b.targets, t)) => {
                res.bloom = Some(self.bloom_groups(res, t.clone()));
            }
            Some(_) => {}
            // bloom turned off: let its targets go
            None => res.bloom = None,
        }
        let target_view;
        let scene_view = match &bloom_targets {
            Some(b) => &b.hdr_view,
            None => {
                target_view = target.create_view(&Default::default());
                &target_view
            }
        };
        {
            let pipeline = self.frame_pipeline(c.scene, if bloom_targets.is_some() { HDR_FORMAT } else { CELL_FORMAT });
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: scene_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            // without its pipeline the scene pass only clears, so the frame is black
            if let Some(pipeline) = pipeline {
                pass.set_pipeline(&pipeline);
                pass.set_bind_group(0, &res.frame_group.as_ref().unwrap().1, &[]);
                pass.draw(0..3, 0..1);
            }
        }
        if bloom_targets.is_some() {
            self.encode_bloom(enc, res, target, &mut f);
        }
        if !labels.is_empty() {
            self.encode_labels(enc, res, target, &labels);
        }
    }

    /// The scene pass's bind group: the bake's lookups, the frame's buffers, and bindings 20 to
    /// 33, the night maps (both Earth scenes), Live Earth's other maps and the aurora table.
    fn frame_group(&self, res: &FrameResources, baked: &Baked, c: &WallpaperConfig,
                   maps: &[Option<Rc<wgpu::Texture>>]) -> wgpu::BindGroup {
        let mut entries: Vec<wgpu::BindGroupEntry> = (0..SLOTS.len())
            .map(|i| wgpu::BindGroupEntry { binding: i as u32, resource: wgpu::BindingResource::TextureView(&baked.views[i]) })
            .collect();
        entries.push(wgpu::BindGroupEntry { binding: 10, resource: res.frame.as_entire_binding() });
        entries.push(wgpu::BindGroupEntry { binding: 11, resource: Self::bound(&res.planets) });
        entries.push(wgpu::BindGroupEntry { binding: 12, resource: res.events.as_entire_binding() });
        entries.push(wgpu::BindGroupEntry { binding: 13, resource: res.palette.as_entire_binding() });
        entries.push(wgpu::BindGroupEntry { binding: 14, resource: Self::bound(&res.stars) });
        entries.push(wgpu::BindGroupEntry { binding: 15, resource: Self::bound(&res.lights) });
        entries.push(wgpu::BindGroupEntry { binding: 16, resource: res.galaxy.as_entire_binding() });
        entries.push(wgpu::BindGroupEntry { binding: 17, resource: res.scene.as_entire_binding() });
        entries.push(wgpu::BindGroupEntry { binding: 18, resource: self.blue_noise.as_entire_binding() });
        entries.push(wgpu::BindGroupEntry { binding: 19, resource: wgpu::BindingResource::Sampler(&self.linear_clamp) });
        let night = if matches!(c.scene, SceneKind::AuroraOrbit | SceneKind::LiveEarth) { self.earth.night.ready() } else { None };
        let live = c.scene == SceneKind::LiveEarth;
        let day = if live { self.earth.day.ready() } else { None };
        let sky = if live { self.earth.sky.ready() } else { None };
        let map_views: Vec<wgpu::TextureView> = (0..14)
            .map(|i| {
                let tex: Option<&wgpu::Texture> = match i {
                    0 => night.map(|n| &n.lights),
                    1 => night.map(|n| &n.ground),
                    2 => day.map(|d| &d.january),
                    3 => day.map(|d| &d.july),
                    4 => day.map(|d| &d.water),
                    5 => day.map(|d| &d.moon),
                    8 => sky.map(|s| &s.stars),
                    9 => sky.map(|s| &s.milky_way),
                    13 => (c.scene == SceneKind::AuroraOrbit).then_some(&self.aurora_lut),
                    _ => maps[i].as_deref(),
                };
                tex.unwrap_or(&self.map_placeholder).create_view(&Default::default())
            })
            .collect();
        for (i, v) in map_views.iter().enumerate() {
            entries.push(wgpu::BindGroupEntry { binding: 20 + i as u32, resource: wgpu::BindingResource::TextureView(v) });
        }
        entries.push(wgpu::BindGroupEntry { binding: 34, resource: Self::bound(&res.sky_planets) });
        entries.push(wgpu::BindGroupEntry { binding: 35, resource: wgpu::BindingResource::Sampler(&self.mip_repeat) });
        self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("frame"), layout: &self.frame_layout, entries: &entries })
    }

    fn night_maps(&self, background: bool) -> Option<&crate::earth_maps::NightTextures> {
        self.earth.night.get(crate::earth_maps::Set::Night, &self.device, &self.queue, background)
    }

    /// Live Earth's maps for bindings 22 to 32 (index 2 to 12; the night maps are 0 and 1, see
    /// encode_frame) and the live layers that are on; the flags in S.h, S.j and S.p tell the
    /// shader which ones it got.
    fn live_earth_maps(&self, c: &WallpaperConfig, input: &crate::frame::FrameInput, s: &mut SceneParamsGpu, background: bool)
                       -> Vec<Option<Rc<wgpu::Texture>>> {
        use crate::live_earth_feeds::Feed;
        let (device, queue) = (&self.device, &self.queue);
        let night = self.night_maps(background);
        let day = self.earth.day.get(crate::earth_maps::Set::Day, device, queue, background);
        let feeds = &self.earth.feeds;
        let clouds = if c.earth_clouds { feeds.texture(Feed::Clouds, device, queue) } else { None };
        let aurora = if c.earth_aurora { feeds.texture(Feed::Aurora, device, queue) } else { None };
        s.h[0] = if clouds.is_some() { 1.0 } else { 0.0 };
        s.h[1] = if aurora.is_some() { 1.0 } else { 0.0 };
        s.h[2] = if night.is_none() || day.is_none() { 0.0 } else { 1.0 };
        let sky = self.earth.sky.get(crate::earth_maps::Set::Sky, device, queue, background);
        s.j[2] = if sky.is_some() { 1.0 } else { 0.0 };
        // the live and past layers; encode_frame takes the day and sky maps from self.earth
        let mut maps: Vec<Option<Rc<wgpu::Texture>>> = vec![None; 13];
        maps[6] = clouds;
        maps[7] = aurora;
        // A frozen moment in the past (and a time-lapse running from one) shows that day's real
        // clouds, moving between frames; anything else keeps the live map.
        let moment = if c.earth_clouds && c.earth_freeze_time {
            // the frame's own moment and clock, so the clouds match the sun and Moon
            let date = input.earth_date(c);
            let home = crate::astronomy::point(c.home_latitude, c.home_longitude);
            self.earth.history.moment(date, home, c.earth_distance, input.wall_clock, device, queue)
        } else {
            None
        };
        s.p = [if moment.is_some() { 1.0 } else { 0.0 }, moment.as_ref().map_or(0.0, |m| m.fraction), 0.0, 0.0];
        if let Some(m) = moment {
            maps[10] = Some(m.a);
            maps[11] = Some(m.b);
            maps[12] = Some(m.flow);
        }
        maps
    }

    /// Fills the aurora's per-frame table: everything about the curtains that depends only on
    /// the angle round the pole and on time.
    fn encode_aurora_lut(&self, enc: &mut wgpu::CommandEncoder, res: &mut FrameResources) {
        let group = res.aurora_group.get_or_insert_with(|| {
            let view = self.aurora_lut.create_view(&Default::default());
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("auroraLUT"),
                layout: &self.aurora_lut_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: res.frame.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: res.scene.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&view) },
                ],
            })
        });
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("auroraLUT"), timestamp_writes: None });
        pass.set_pipeline(&self.aurora_lut_pipeline);
        pass.set_bind_group(0, &*group, &[]);
        pass.dispatch_workgroups(AURORA_LUT_WIDTH.div_ceil(64), 1, 1);
    }

    /// Draws labels over the finished frame in `target`: solid letters and a soft shadow blended
    /// over it, after the tone map and dither, so the text stays clean. Each label is (left edge,
    /// vertical center, name, font pixel size), in target pixels.
    fn encode_labels(&self, enc: &mut wgpu::CommandEncoder, res: &mut FrameResources, target: &wgpu::Texture, labels: &[[f32; 4]]) {
        let info: V4 = [labels.len() as f32, 0.82, 0.55, 0.0];
        self.queue.write_buffer(&res.label_info, 0, bytemuck::bytes_of(&info));
        self.write_storage(&mut res.labels, labels);
        let key = res.labels.key();
        if res.label_group.as_ref().map(|(k, _)| *k) != Some(key) {
            res.label_group = Some((key, self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("labels"),
                layout: &self.label_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: Self::bound(&res.labels) },
                    wgpu::BindGroupEntry { binding: 1, resource: res.label_info.as_entire_binding() },
                ],
            })));
        }
        let view = target.create_view(&Default::default());
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("labels"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.label_pipeline);
        pass.set_bind_group(0, res.label_group.as_ref().map(|(_, g)| g), &[]);
        pass.draw(0..3, 0..1);
    }

    /// The transition's bind group for mixing `from` into `to`, kept while both last.
    pub fn transition_pass(&self, from: &wgpu::Texture, to: &wgpu::Texture) -> TransitionPass {
        let params = self.uniform_for::<[V4; 2]>("transition");
        let (fv, tv) = (from.create_view(&Default::default()), to.create_view(&Default::default()));
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("transition"),
            layout: &self.transition_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&fv) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&tv) },
                wgpu::BindGroupEntry { binding: 2, resource: params.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 18, resource: self.blue_noise.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 19, resource: wgpu::BindingResource::Sampler(&self.mirrored) },
            ],
        });
        TransitionPass { params, group }
    }

    /// Mixes two finished frames into `target` with a transition (`transitionFragment`):
    /// `progress` 0 shows `from`, 1 shows `to`. `seed` varies the pattern or direction, and the
    /// two configs give the levels and dither the mix is dithered back onto. A one-off; a view
    /// keeps a `TransitionPass` for the frames of its transition.
    #[allow(clippy::too_many_arguments)]
    pub fn encode_transition(&self, enc: &mut wgpu::CommandEncoder, target: &wgpu::Texture, from: &wgpu::Texture,
                             to: &wgpu::Texture, progress: f64, seed: f32, style: crate::transition::TransitionStyle,
                             from_config: &WallpaperConfig, to_config: &WallpaperConfig) {
        let pass = self.transition_pass(from, to);
        self.encode_transition_pass(enc, &pass, target, progress, seed, style, from_config, to_config);
    }

    /// `encode_transition` with the pass made by `transition_pass` for the two frames' targets.
    #[allow(clippy::too_many_arguments)]
    pub fn encode_transition_pass(&self, enc: &mut wgpu::CommandEncoder, t: &TransitionPass, target: &wgpu::Texture,
                                  progress: f64, seed: f32, style: crate::transition::TransitionStyle,
                                  from_config: &WallpaperConfig, to_config: &WallpaperConfig) {
        let params: [V4; 2] = [
            [progress.clamp(0.0, 1.0) as f32, seed, style.resolved().shader_index(), 0.0],
            [from_config.levels as f32, from_config.dither.shader_index(), to_config.levels as f32, to_config.dither.shader_index()],
        ];
        self.queue.write_buffer(&t.params, 0, bytemuck::cast_slice(&params));
        let view = target.create_view(&Default::default());
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("transition"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.transition_pipeline);
        pass.set_bind_group(0, &t.group, &[]);
        pass.draw(0..3, 0..1);
    }

    /// The bloom targets for a frame of `w` x `h`, made the first time that size is asked for.
    fn bloom_targets(&self, w: u32, h: u32) -> Rc<BloomTargets> {
        let mut targets = self.bloom_targets.borrow_mut();
        if let Some(t) = targets.get(&(w, h)) {
            return t.clone();
        }
        let make = |w: u32, h: u32, usage: wgpu::TextureUsages| {
            self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("bloom"),
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: HDR_FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | usage,
                view_formats: &[],
            })
        };
        let hdr = make(w, h, wgpu::TextureUsages::RENDER_ATTACHMENT);
        // enough levels for the widest radius on a 6K display (sigma ~100 quarter texels)
        let mut levels = Vec::new();
        let (mut lw, mut lh) = (w.div_ceil(4), h.div_ceil(4));
        lw = lw.max(1);
        lh = lh.max(1);
        while levels.len() < 7 {
            levels.push((make(lw, lh, wgpu::TextureUsages::STORAGE_BINDING), make(lw, lh, wgpu::TextureUsages::STORAGE_BINDING)));
            if lw.min(lh) < 8 {
                break;
            }
            lw = lw.div_ceil(2);
            lh = lh.div_ceil(2);
        }
        if targets.len() >= 6 {
            targets.clear(); // sizes come and go (previews, exports)
        }
        let view = |t: &wgpu::Texture| t.create_view(&Default::default());
        let level_views = levels.iter().map(|(a, b)| (view(a), view(b))).collect();
        let t = Rc::new(BloomTargets { hdr_view: view(&hdr), _hdr: hdr, levels, level_views });
        targets.insert((w, h), t.clone());
        t
    }

    /// The bloom passes' bind groups for `t`, with `res`'s buffers.
    fn bloom_groups(&self, res: &FrameResources, t: Rc<BloomTargets>) -> BloomGroups {
        let tex = |binding, view| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(view) };
        let clamp = wgpu::BindGroupEntry { binding: 19, resource: wgpu::BindingResource::Sampler(&self.linear_clamp) };
        let group = |label, layout, entries: &[wgpu::BindGroupEntry]| {
            self.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(label), layout, entries })
        };
        let v = &t.level_views;
        let bright = group("bloomBright", &self.bright_layout, &[
            wgpu::BindGroupEntry { binding: 10, resource: res.frame.as_entire_binding() },
            tex(30, &t.hdr_view),
            tex(31, &v[0].0),
        ]);
        let down = (0..v.len() - 1)
            .map(|k| group("bloomDown", &self.down_layout, &[clamp.clone(), tex(32, &v[k].0), tex(31, &v[k + 1].0)]))
            .collect();
        let blur = v.iter()
            .map(|(a, b)| {
                [(a, b, &res.blur[0]), (b, a, &res.blur[1])].map(|(src, dst, params)| {
                    group("bloomBlur", &self.blur_layout, &[
                        clamp.clone(), tex(32, src), tex(31, dst),
                        wgpu::BindGroupEntry { binding: 34, resource: params.as_entire_binding() },
                    ])
                })
            })
            .collect();
        let image = v.iter()
            .map(|(a, _)| group("image", &self.image_layout, &[
                wgpu::BindGroupEntry { binding: 10, resource: res.image_frame.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 18, resource: self.blue_noise.as_entire_binding() },
                clamp.clone(),
                tex(30, &t.hdr_view),
                tex(33, a),
            ]))
            .collect();
        BloomGroups { targets: t, bright, down, blur, image }
    }

    /// Bright pass into a quarter-size texture, halved until the glow's sigma is 3 texels or
    /// less, a horizontal and a vertical blur there, then the composite that adds the glow and
    /// tone maps, quantizes and dithers into `target`.
    fn encode_bloom(&self, enc: &mut wgpu::CommandEncoder, res: &FrameResources, target: &wgpu::Texture, f: &mut FrameParams) {
        let g = res.bloom.as_ref().expect("bloom groups made for this frame");
        let t = &g.targets;
        let dispatch = |enc: &mut wgpu::CommandEncoder, pipeline: &wgpu::ComputePipeline, group: &wgpu::BindGroup, out: &wgpu::Texture| {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("bloom"), timestamp_writes: None });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.dispatch_workgroups(out.width().div_ceil(8), out.height().div_ceil(8), 1);
        };
        dispatch(enc, &self.bloom_bright, &g.bright, &t.levels[0].0);
        // the radius is a fraction of the frame's shorter side, so the glow looks the same at any size
        let l0t = &t.levels[0].0;
        let mut sigma = f.bloom[3] * l0t.width().min(l0t.height()) as f32;
        let mut k = 0;
        while sigma > 3.0 && k + 1 < t.levels.len() {
            dispatch(enc, &self.bloom_down, &g.down[k], &t.levels[k + 1].0);
            k += 1;
            sigma /= 2.0;
        }
        // the 4x4 means already spread the light by about 0.4 texel squared at this level
        if k > 0 {
            sigma = (sigma * sigma - 0.4).max(0.25).sqrt();
        }
        let (a, b) = &t.levels[k];
        for (i, (dst, dir)) in [(b, [1.0f32, 0.0]), (a, [0.0, 1.0])].into_iter().enumerate() {
            let params: V4 = [dir[0], dir[1], sigma, 0.0];
            self.queue.write_buffer(&res.blur[i], 0, bytemuck::bytes_of(&params));
            dispatch(enc, &self.bloom_blur, &g.blur[k][i], dst);
        }

        f.bloom[2] = 0.0;
        f.bloom[3] = 1.0 / (4u32 << k) as f32; // frame pixels to glow texels, for imageFragment
        self.queue.write_buffer(&res.image_frame, 0, bytemuck::bytes_of(f));
        let target_view = target.create_view(&Default::default());
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("image"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.image_pipeline);
        pass.set_bind_group(0, &g.image[k], &[]);
        pass.draw(0..3, 0..1);
    }

    /// The present pass's bind group for `cells`, kept while they last.
    pub fn present_pass(&self, cells: &wgpu::Texture) -> PresentPass {
        let scale = self.uniform_for::<V4>("present");
        let cv = cells.create_view(&Default::default());
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("present"),
            layout: &self.present_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&cv) },
                wgpu::BindGroupEntry { binding: 1, resource: scale.as_entire_binding() },
            ],
        });
        PresentPass { scale, group, cells: (cells.width(), cells.height()) }
    }

    /// Scales a finished frame of cells (the ones `p` was made for) onto a screen-sized target
    /// with nearest-neighbor filtering. `cell` is screen pixels per cell; the frame is centered
    /// if it overhangs.
    pub fn encode_present(&self, enc: &mut wgpu::CommandEncoder, p: &PresentPass, target: &wgpu::TextureView,
                          format: wgpu::TextureFormat, screen: (u32, u32), cell: u32) {
        if !self.present_pipelines.borrow().contains_key(&format) {
            let p = Self::render_pipeline(&self.device, &self.present_module, &self.present_pipeline_layout, "presentFragment", format);
            self.present_pipelines.borrow_mut().insert(format, p);
        }
        let pipelines = self.present_pipelines.borrow();
        let ox = (p.cells.0 * cell).saturating_sub(screen.0) as f32 / 2.0 / cell as f32;
        let oy = (p.cells.1 * cell).saturating_sub(screen.1) as f32 / 2.0 / cell as f32;
        let scale: V4 = [cell as f32, cell as f32, ox, oy];
        self.queue.write_buffer(&p.scale, 0, bytemuck::bytes_of(&scale));
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("present"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&pipelines[&format]);
        pass.set_bind_group(0, &p.group, &[]);
        pass.draw(0..3, 0..1);
    }

    /// Reads a CELL_FORMAT texture back as tightly packed RGBA8 rows.
    pub fn read_rgba(&self, tex: &wgpu::Texture) -> Vec<u8> {
        let (w, h) = (tex.width(), tex.height());
        let row = w * 4;
        let padded = row.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let size = (padded * h) as u64;
        let mut kept = self.readback.borrow_mut();
        if kept.as_ref().is_none_or(|b| b.size() != size) {
            *kept = Some(self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("readback"),
                size,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            }));
        }
        let buf = kept.as_ref().unwrap();
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(padded), rows_per_image: None } },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        self.queue.submit([enc.finish()]);
        let slice = buf.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("waiting for the readback");
        let mut out = Vec::with_capacity((row * h) as usize);
        {
            let data = slice.get_mapped_range().expect("the readback is mapped");
            for y in 0..h as usize {
                out.extend_from_slice(&data[y * padded as usize..y * padded as usize + row as usize]);
            }
        }
        buf.unmap();
        out
    }
}

type FrameKey = (&'static str, wgpu::TextureFormat);

/// The scene pipelines, compiled on first use or ahead of it by `Renderer::warm`, shared with
/// the warm-up threads.
struct FrameCompiler {
    device: Arc<wgpu::Device>,
    module: wgpu::ShaderModule,
    layout: wgpu::PipelineLayout,
    pipelines: Compiled<FrameKey, wgpu::RenderPipeline>,
    /// set when the renderer is dropped, so its warm-up threads stop compiling for a device
    /// nothing will draw with
    cancelled: std::sync::atomic::AtomicBool,
}

impl Drop for Renderer {
    fn drop(&mut self) {
        self.frames.cancelled.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

impl FrameCompiler {
    fn get(&self, key: FrameKey) -> Result<Arc<wgpu::RenderPipeline>, String> {
        self.pipelines.get(key, || {
            captured(&self.device, || Renderer::render_pipeline(&self.device, &self.module, &self.layout, key.0, key.1))
        })
    }
}

/// Runs `make` with the GPU's validation, out-of-memory and internal errors caught instead of
/// sent to the uncaptured handler, and fails with the first. A `create_*` call that fails returns
/// an invalid object rather than an error, and drawing with one draws nothing; the HLSL compiler
/// rejecting a shader is an internal error. Error scopes are per thread in wgpu, so warm-up
/// threads compiling at once each see only their own.
fn captured<T>(device: &wgpu::Device, make: impl FnOnce() -> T) -> Result<T, String> {
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
    let made = make();
    // popped in reverse order of pushing, as wgpu requires
    let internal = pollster::block_on(internal.pop());
    let memory = pollster::block_on(memory.pop());
    let validation = pollster::block_on(validation.pop());
    match validation.or(memory).or(internal) {
        None => Ok(made),
        Some(e) => Err(e.to_string()),
    }
}

/// One key's state in `Compiled`.
enum Compile<P> {
    /// a thread is making it; the others wait
    Running,
    Done(Arc<P>),
    /// Making it failed or panicked. Kept, so a pipeline that can't be made isn't tried again
    /// every frame for half a second each; a new renderer starts over.
    Failed(String),
}

/// Things made once per key by whichever thread asks first, while the others asking for the same
/// key wait for it rather than make it twice.
struct Compiled<K, P> {
    state: Mutex<HashMap<K, Compile<P>>>,
    done: Condvar,
}

impl<K, P> Default for Compiled<K, P> {
    fn default() -> Self {
        Compiled { state: Mutex::new(HashMap::new()), done: Condvar::new() }
    }
}

impl<K: std::hash::Hash + Eq + Copy + std::fmt::Debug, P> Compiled<K, P> {
    /// `key`'s value, made with `compile` if no thread has. An error from `compile` is kept for
    /// the key and a panic in it unwinds to this caller; either way every thread waiting for the
    /// key, then or later, gets an error.
    fn get(&self, key: K, compile: impl FnOnce() -> Result<P, String>) -> Result<Arc<P>, String> {
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        loop {
            match state.get(&key) {
                Some(Compile::Done(p)) => return Ok(p.clone()),
                Some(Compile::Failed(e)) => return Err(e.clone()),
                // another thread is on it: wait rather than compile it twice
                Some(Compile::Running) => state = self.done.wait(state).unwrap_or_else(|p| p.into_inner()),
                None => break,
            }
        }
        state.insert(key, Compile::Running);
        drop(state);
        let mut pending = Pending { compiled: self, key, outcome: None };
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(compile)) {
            Ok(Ok(p)) => {
                let p = Arc::new(p);
                pending.outcome = Some(Ok(p.clone()));
                Ok(p)
            }
            Ok(Err(e)) => {
                let e = format!("making the {key:?} pipeline failed: {e}");
                pending.outcome = Some(Err(e.clone()));
                Err(e)
            }
            Err(payload) => {
                // the panic's own message, so the log says why
                let why = payload.downcast_ref::<&str>().copied()
                    .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
                    .unwrap_or("no message");
                pending.outcome = Some(Err(format!("making the {key:?} pipeline panicked: {why}")));
                drop(pending);
                std::panic::resume_unwind(payload)
            }
        }
    }
}

/// A compile in progress. Dropped when it finishes or unwinds, it records the outcome and wakes
/// the waiters, so a panic can't leave the key marked as running with threads waiting on it.
struct Pending<'a, K: std::hash::Hash + Eq + Copy + std::fmt::Debug, P> {
    compiled: &'a Compiled<K, P>,
    key: K,
    outcome: Option<Result<Arc<P>, String>>,
}

impl<K: std::hash::Hash + Eq + Copy + std::fmt::Debug, P> Drop for Pending<'_, K, P> {
    fn drop(&mut self) {
        let outcome = match self.outcome.take() {
            Some(Ok(p)) => Compile::Done(p),
            Some(Err(e)) => Compile::Failed(e),
            None => Compile::Failed(format!("making the {:?} pipeline failed", self.key)),
        };
        self.compiled.state.lock().unwrap_or_else(|p| p.into_inner()).insert(self.key, outcome);
        self.compiled.done.notify_all();
    }
}

/// The checks wgpu writes into the shaders. By default it clamps every array index and texture
/// load and counts down a 64-bit counter in every loop, which keeps loops from being unrolled
/// and costs the ray marches and noise octaves real GPU time. The Metal the shaders come from
/// runs on the Mac with none of that, so only the integer division guard (nearly free) stays.
/// `DEEPFIELD_SHADER_CHECKS=1` puts them all back, to rule them out when a frame looks wrong.
fn runtime_checks() -> wgpu::ShaderRuntimeChecks {
    checks_for(std::env::var_os("DEEPFIELD_SHADER_CHECKS").is_some_and(|v| v == "1"))
}

fn checks_for(all: bool) -> wgpu::ShaderRuntimeChecks {
    if all {
        return wgpu::ShaderRuntimeChecks::checked();
    }
    wgpu::ShaderRuntimeChecks { bounds_checks: false, force_loop_bounding: false, ..wgpu::ShaderRuntimeChecks::checked() }
}

/// DXC when dxcompiler.dll and dxil.dll are found together, beside the program or (while
/// developing) in the newest Windows SDK; without them wgpu uses FXC, which ships with Windows
/// but is far slower on big shaders. wgpu loads only dxcompiler.dll, by its path; dxcompiler.dll
/// loads dxil.dll (the signer) by name, which finds it when it sits beside the program.
fn dx12_compiler() -> wgpu::Dx12Compiler {
    // a dxcompiler.dll to load instead; CI points it at nothing to prove the FXC fallback
    if let Some(path) = std::env::var_os("DEEPFIELD_DXC_PATH") {
        trace(&format!("DXC from DEEPFIELD_DXC_PATH {}", path.to_string_lossy()));
        return wgpu::Dx12Compiler::DynamicDxc { dxc_path: path.to_string_lossy().into_owned() };
    }
    let mut dirs: Vec<std::path::PathBuf> =
        std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.to_path_buf())).into_iter().collect();
    if let Ok(versions) = std::fs::read_dir(r"C:\Program Files (x86)\Windows Kits\10\bin") {
        // newest first, by version number: as text, 10.0.9 would sort after 10.0.22621
        let mut v: Vec<(Vec<u32>, std::path::PathBuf)> = versions
            .filter_map(|e| e.ok())
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                let parts: Option<Vec<u32>> = name.split('.').map(|p| p.parse().ok()).collect();
                Some((parts?, e.path().join("x64")))
            })
            .collect();
        v.sort();
        dirs.extend(v.into_iter().rev().map(|(_, d)| d));
    }
    for d in dirs {
        if d.join("dxcompiler.dll").exists() && d.join("dxil.dll").exists() {
            trace(&format!("DXC from {}", d.display()));
            return wgpu::Dx12Compiler::DynamicDxc { dxc_path: d.join("dxcompiler.dll").to_string_lossy().into_owned() };
        }
    }
    trace("FXC (no dxcompiler.dll found)");
    wgpu::Dx12Compiler::Fxc
}

/// Startup progress: verbose logging's detail, and on stderr when DEEPFIELD_TRACE is set.
fn trace(what: &str) {
    if std::env::var_os("DEEPFIELD_TRACE").is_some() {
        eprintln!("deepfield: {what}");
    } else {
        deepfield_core::log_debug!("{what}");
    }
}

/// `Renderer::check_size` against a limit of `max` pixels a side on the GPU named `gpu`.
fn size_fits(w: u32, h: u32, max: u32, gpu: &str) -> Result<(), String> {
    if w == 0 || h == 0 {
        return Err(format!("can't render {w}x{h}: each side needs at least one pixel"));
    }
    if w > max || h > max {
        return Err(format!("{w}x{h} shaded pixels is past what {gpu} can render ({max} a side); \
                            use a smaller size or a larger pixel size"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::Duration;

    /// The translator's frame and bake modules hold exactly the functions the scenes' recipes
    /// name, so a scene added to the core without its shader in the list (or a function left in
    /// the list that no scene uses) fails here rather than on a Windows screen.
    #[test]
    fn the_translator_makes_what_the_recipes_name() {
        use crate::render_recipe::{bake_entries, fragment_entries};
        let module = |name: &str| msl2wgsl::MODULES.iter().find(|m| m.name == name).unwrap();
        let sorted = |mut v: Vec<&'static str>| {
            v.sort();
            v
        };
        let (frame, bake) = (module("frame"), module("bake"));
        let fragments = frame.entries.iter().copied().filter(|e| *e != "fullscreenVertex").collect();
        assert_eq!(sorted(fragments), sorted(fragment_entries()));
        let kernels = bake.entries.iter().copied().filter(|e| *e != "skyPass").collect();
        assert_eq!(sorted(kernels), sorted(bake_entries()));
        for k in bake_entries() {
            assert!(bake.kernels.iter().any(|(name, ..)| *name == k), "{k} has no workgroup size in the translator");
        }
    }

    #[test]
    fn live_renderers_ask_for_low_power_and_commands_for_high() {
        use wgpu::PowerPreference as P;
        assert_eq!(power_preference(Purpose::Live, None), P::LowPower);
        assert_eq!(power_preference(Purpose::Command, None), P::HighPerformance);
    }

    #[test]
    fn the_gpu_override_wins_for_every_purpose() {
        use wgpu::PowerPreference as P;
        for purpose in [Purpose::Live, Purpose::Command] {
            assert_eq!(power_preference(purpose, parse_gpu_override("high")), P::HighPerformance);
            assert_eq!(power_preference(purpose, parse_gpu_override("low")), P::LowPower);
        }
    }

    #[test]
    fn the_gpu_override_parses_case_and_space_and_ignores_the_unknown() {
        assert_eq!(parse_gpu_override(" High "), Some(wgpu::PowerPreference::HighPerformance));
        assert_eq!(parse_gpu_override("LOW"), Some(wgpu::PowerPreference::LowPower));
        assert_eq!(parse_gpu_override("fast"), None);
        assert_eq!(parse_gpu_override(""), None);
        // an unknown value leaves the purpose's own choice
        assert_eq!(power_preference(Purpose::Live, parse_gpu_override("fast")), wgpu::PowerPreference::LowPower);
    }

    #[test]
    fn every_pack_format_makes_valid_wgsl() {
        use crate::render_recipe::BakeFormat as B;
        for f in [B::Rgba32Float, B::Rgba16Float, B::Rgba16Unorm, B::Rgba16Snorm, B::Rg16Snorm, B::R32Float, B::R16Uint] {
            let src = pack_source(recipe_format(f));
            let module = naga::front::wgsl::parse_str(&src).unwrap_or_else(|e| panic!("{f:?}: {}", e.emit_to_string(&src)));
            naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
                .validate(&module)
                .unwrap_or_else(|e| panic!("{f:?}: {e:?}"));
        }
    }

    #[test]
    fn shaders_drop_only_the_index_and_loop_checks() {
        let c = checks_for(false);
        assert!(!c.bounds_checks && !c.force_loop_bounding);
        assert!(c.int_div_checks && c.ray_query_initialization_tracking);
        let all = checks_for(true);
        assert!(all.bounds_checks && all.force_loop_bounding && all.int_div_checks);
    }

    #[test]
    fn sizes_past_the_gpu_limit_are_refused() {
        assert!(size_fits(8192, 4096, 8192, "GPU").is_ok());
        assert!(size_fits(1, 1, 8192, "GPU").is_ok());
        let e = size_fits(8193, 100, 8192, "Old GPU").unwrap_err();
        assert!(e.contains("8193x100") && e.contains("Old GPU") && e.contains("8192"), "{e}");
        assert!(size_fits(100, 16384, 8192, "GPU").is_err());
        assert!(size_fits(16384, 16384, 16384, "GPU").is_ok());
        assert!(size_fits(0, 100, 8192, "GPU").is_err());
        assert!(size_fits(100, 0, 8192, "GPU").is_err());
    }

    #[test]
    fn a_compile_runs_once_for_every_thread_asking() {
        let c: Compiled<u32, u32> = Compiled::default();
        let runs = AtomicU32::new(0);
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| {
                    let p = c.get(7, || {
                        runs.fetch_add(1, Ordering::SeqCst);
                        std::thread::sleep(Duration::from_millis(50));
                        Ok(49)
                    });
                    assert_eq!(*p.unwrap(), 49);
                });
            }
        });
        assert_eq!(runs.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_panicking_compile_wakes_its_waiters_with_an_error() {
        let c: Compiled<u32, u32> = Compiled::default();
        let started = std::sync::Barrier::new(2);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::scope(|s| {
            let compiler = s.spawn(|| {
                c.get(1, || {
                    started.wait();
                    // long enough for the waiter to block on the key
                    std::thread::sleep(Duration::from_millis(100));
                    panic!("bad entry point");
                })
            });
            started.wait();
            let waiter = s.spawn(|| tx.send(c.get(1, || unreachable!("the key is being compiled"))).unwrap());
            // without the guard the waiter never returns
            let got = rx.recv_timeout(Duration::from_secs(10)).expect("the waiter was never woken");
            let e = got.unwrap_err();
            assert!(e.contains('1') && e.contains("bad entry point"), "{e}");
            assert!(compiler.join().is_err(), "the panic reaches the compiling thread");
            waiter.join().unwrap();
        });
        // later callers get the error at once instead of compiling it again
        assert!(c.get(1, || unreachable!("a failed key isn't compiled again")).is_err());
        // and other keys still compile
        assert_eq!(*c.get(2, || Ok(4)).unwrap(), 4);
    }

    fn offer(name: &'static str, device_type: wgpu::DeviceType, compiler: Option<ShaderCompiler>) -> Offer<&'static str> {
        Offer { adapter: name, device_type, compiler }
    }

    /// DXC hiding a GPU without Shader Model 6 leaves WARP; FXC's instance still has the GPU.
    #[test]
    fn software_under_dxc_takes_fxcs_gpu() {
        let c = choose_adapter(offer("WARP", wgpu::DeviceType::Cpu, Some(ShaderCompiler::Dxc)),
                               || Some(offer("HD 4600", wgpu::DeviceType::IntegratedGpu, Some(ShaderCompiler::Fxc))));
        assert_eq!(c.adapter, "HD 4600");
        assert_eq!(c.compiler, Some(ShaderCompiler::Fxc));
        assert!(!c.software());
    }

    /// With no GPU under either compiler, the DXC software adapter stays and is flagged.
    #[test]
    fn software_under_both_compilers_stays_software() {
        let c = choose_adapter(offer("WARP", wgpu::DeviceType::Cpu, Some(ShaderCompiler::Dxc)),
                               || Some(offer("WARP", wgpu::DeviceType::Cpu, Some(ShaderCompiler::Fxc))));
        assert_eq!(c.compiler, Some(ShaderCompiler::Dxc));
        assert!(c.software());
        let c = choose_adapter(offer("WARP", wgpu::DeviceType::Cpu, Some(ShaderCompiler::Dxc)), || None);
        assert!(c.software());
    }

    /// A GPU under DXC, software under FXC already, and lavapipe off Direct3D 12 never retry.
    #[test]
    fn only_software_under_dxc_retries() {
        let never = || -> Option<Offer<&'static str>> { panic!("FXC isn't tried") };
        assert_eq!(choose_adapter(offer("RTX", wgpu::DeviceType::DiscreteGpu, Some(ShaderCompiler::Dxc)), never).adapter, "RTX");
        assert!(choose_adapter(offer("WARP", wgpu::DeviceType::Cpu, Some(ShaderCompiler::Fxc)), never).software());
        assert!(choose_adapter(offer("lavapipe", wgpu::DeviceType::Cpu, None), never).software());
    }

    /// A pipeline the GPU reported an error for (wgpu then hands back an invalid one rather than
    /// panic) is a failure, not a pipeline that draws black.
    #[test]
    fn a_compile_that_reports_an_error_is_kept_as_failed() {
        let c: Compiled<u32, u32> = Compiled::default();
        let e = c.get(3, || Err("Internal error in FRAGMENT shader".into())).unwrap_err();
        assert!(e.contains('3') && e.contains("FRAGMENT"), "{e}");
        assert!(c.get(3, || unreachable!("a failed key isn't compiled again")).is_err());
        assert_eq!(*c.get(4, || Ok(16)).unwrap(), 16);
    }

    /// A pipeline the GPU can't make fails the scene pipeline check and isn't also counted as an
    /// uncaptured error; a one-off render that asks for it records the error, so `check` fails.
    #[test]
    #[ignore = "needs a GPU: cargo test -p deepfield-render --lib -- --ignored"]
    fn an_invalid_pipeline_is_reported_as_failed() {
        let r = Renderer::new(Purpose::Command).expect("a GPU");
        let errors = r.error_count();
        let key = ("noSuchFragment", CELL_FORMAT);
        let e = r.frames.get(key).unwrap_err();
        assert!(e.contains("noSuchFragment"), "{e}");
        assert!(r.frames.get(key).is_err(), "the failure is kept");
        assert_eq!(r.error_count(), errors, "a captured error isn't also an uncaptured one");
        // a real scene still compiles on the same renderer
        assert!(r.scene_pipeline(&WallpaperConfig::default()).is_ok());
        assert_eq!(r.error_count(), errors);
        assert!(r.check().is_ok());
    }
}
