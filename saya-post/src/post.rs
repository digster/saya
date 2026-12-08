//! The frame's post-processing before the output pass (wgpu renderer plan, checkpoint 10):
//! ambient occlusion in creases (GTAO), bloom round what glows, the beauty they make with the
//! scene's light, temporal anti-aliasing (TRAA) over it, and while a piece is inspected, depth of
//! field. Ported from three r186's own passes, as the lab runs them, so the tiers' settings keep
//! their meaning.
//!
//! [`Post`] holds the pipelines; a [`PostFrame`] holds the targets for one size of drawing (made
//! again when it resizes), with its bind groups. [`Post::run`] records the passes into an encoder
//! after the scene, and [`PostFrame::output`] is what the output pass then tone maps. Depth of
//! field's targets are made only while something's in focus ([`PostFrame::focus`]), as the lab's
//! are only while it inspects.
//!
//! What a pass reads from the scene: its light (an `Rgba16Float` texture whose alpha is the glow
//! mask: how much each pixel glows) and its depth (`Depth32Float`, 0 near, 1 far).

use std::cell::Cell;

use bytemuck::Zeroable;

use crate::{HDR_FORMAT, shaders};

/// Ambient occlusion's settings: how far it reaches (view units), at what share of the drawing's
/// size per axis, how many samples a pixel, how dark (a power), and how thick a surface is taken to
/// be behind what's seen (view units).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Occlusion {
    pub radius: f32,
    pub resolution: f32,
    pub samples: u32,
    pub scale: f32,
    pub thickness: f32,
}

/// Bloom's settings: the luminance it starts at, its strength, and its spread (0 to 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bloom {
    pub threshold: f32,
    pub strength: f32,
    pub radius: f32,
}

/// Depth of field's settings: how far off the focus plane a surface is wholly out of focus (view
/// units: three's `focalLength`), and how wide the blur then is at full focus, in pixels across a
/// disc's radius (three's `bokehScale`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DepthOfField {
    pub focus_range: f32,
    pub bokeh: f32,
}

/// Which passes run, and how.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PostSettings {
    pub occlusion: Option<Occlusion>,
    pub bloom: Option<Bloom>,
    /// Temporal anti-aliasing: the scene drawn a sub-pixel off each frame ([`jitter`]) and
    /// blended with the frames before.
    pub traa: bool,
    /// Depth of field, run only while something is in focus ([`PostFrame::focus`]).
    pub depth_of_field: Option<DepthOfField>,
}

/// What depth of field focuses on this frame: the camera's straight distance to it (view units),
/// and how far focused (0 to 1: inspect mode's amount, which widens the blur as the camera
/// arrives).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Focus {
    pub distance: f32,
    pub amount: f32,
}

/// The camera as the scene was drawn this frame (column-major, WebGPU's clip space: depth 0
/// near, 1 far): its projection and the projection's inverse, and the view-projection's inverse,
/// all with the frame's jitter; and the view-projection without it. `history` is false when last
/// frame's can't be used (a capture, which is drawn without jitter and alone).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PostCamera {
    pub projection: [[f32; 4]; 4],
    pub inverse_projection: [[f32; 4]; 4],
    pub inverse_view_projection: [[f32; 4]; 4],
    pub view_projection: [[f32; 4]; 4],
    pub history: bool,
}

/// `projection` (column-major) drawn `jitter` pixels off (x right, y down) on a drawing of
/// `size`: what's drawn moves that far left and up (three's `setViewOffset`, as TRAA jitters the
/// camera). Graphics library plan, checkpoint 2: moved here from Rubirium's renderer.
pub fn jittered(
    mut projection: [[f32; 4]; 4],
    jitter: [f32; 2],
    size: (u32, u32),
) -> [[f32; 4]; 4] {
    projection[2][0] += 2.0 * jitter[0] / size.0.max(1) as f32;
    projection[2][1] -= 2.0 * jitter[1] / size.1.max(1) as f32;
    projection
}

/// TRAA's jitter sequence (three's `computeHaltonOffsets(32)`): Halton 2, 3 from 1.
pub const JITTER_FRAMES: u32 = 32;

/// The Halton sequence's `index`th value in `base`.
pub fn halton(mut index: u32, base: u32) -> f32 {
    let mut fraction = 1.0;
    let mut result = 0.0;
    while index > 0 {
        fraction /= base as f32;
        result += fraction * (index % base) as f32;
        index /= base;
    }
    result
}

/// Frame `frame`'s sub-pixel offset in pixels (x right, y down): Halton 2, 3 less a half (three's
/// `setViewOffset` with it, so what's drawn moves that far left and up).
pub fn jitter(frame: u32) -> [f32; 2] {
    let k = frame % JITTER_FRAMES + 1;
    [halton(k, 2) - 0.5, halton(k, 3) - 0.5]
}

/// Bloom's mips (three's `_nMips`).
pub const BLOOM_MIPS: usize = 5;
/// Each mip's Gaussian reach in texels (three's `kernelSizeArray`).
const BLOOM_KERNELS: [usize; BLOOM_MIPS] = [6, 10, 14, 18, 22];
/// Each mip's weight before the radius mixes it (three's `bloomFactors`).
const BLOOM_FACTORS: [f32; BLOOM_MIPS] = [1.0, 0.8, 0.6, 0.4, 0.2];
/// The bright pass's soft edge above its threshold (three's `smoothWidth`).
const BLOOM_SMOOTH_WIDTH: f32 = 0.01;
/// The most merged taps a blur has (the widest kernel's, 22 / 2).
const MAX_TAPS: usize = 11;

/// One mip's Gaussian as three's `BloomNode` builds it: the centre's weight and, for bilinear
/// fetches, each pair of adjacent weights merged (offset in texels, weight). Not normalised.
pub fn bloom_kernel(radius: usize) -> (f32, Vec<(f32, f32)>) {
    let sigma = radius as f64 / 3.0;
    let c = |i: usize| {
        if i >= radius {
            0.0
        } else {
            0.39894 * (-0.5 * (i * i) as f64 / (sigma * sigma)).exp() / sigma
        }
    };
    let taps = (1..radius)
        .step_by(2)
        .map(|i| {
            let (a, b) = (c(i), c(i + 1));
            let w = a + b;
            ((i as f64 * a + (i + 1) as f64 * b) / w, w)
        })
        .map(|(offset, weight)| (offset as f32, weight as f32))
        .collect();
    (c(0) as f32, taps)
}

/// Each mip's weight in the composite (three's `lerpBloomFactor`): its factor mixed toward its
/// mirror by `radius`.
pub fn bloom_weights(radius: f32) -> [f32; BLOOM_MIPS] {
    BLOOM_FACTORS.map(|f| f + (1.2 - 2.0 * f) * radius)
}

/// The near field's softening in depth of field: three's `gaussianBlur(coc, 1, 2)`, whose kernel
/// reaches 3 + 2·2 taps each way (counting the centre).
const DOF_SOFTEN_TAPS: usize = 7;
/// Vogel's spiral's points, split into the 16-tap disc (every fifth) and the 64-tap one.
const DOF_DISC_POINTS: usize = 80;

/// A Gaussian `kernel` taps each way (the centre one of them) as three's `GaussianBlurNode`
/// weighs it: σ a third of the kernel, normalised over both sides.
pub fn gaussian_weights(kernel: usize) -> Vec<f32> {
    let sigma = kernel as f64 / 3.0;
    let raw: Vec<f64> = (0..kernel)
        .map(|i| (-0.5 * (i * i) as f64 / (sigma * sigma)).exp())
        .collect();
    let sum = raw[0] + 2.0 * raw[1..].iter().sum::<f64>();
    raw.iter().map(|w| (w / sum) as f32).collect()
}

/// Depth of field's two discs of taps (three's `_generateKernels`, Vogel's method): 80 points
/// spiralling out at the golden angle to radius 1; every fifth makes the 16-tap disc, the rest
/// the 64-tap one.
pub fn vogel_discs() -> (Vec<[f32; 2]>, Vec<[f32; 2]>) {
    const GOLDEN_ANGLE: f64 = 2.399_963_23;
    let (mut sixteen, mut sixty_four) = (Vec::with_capacity(16), Vec::with_capacity(64));
    for i in 0..DOF_DISC_POINTS {
        let theta = i as f64 * GOLDEN_ANGLE;
        let r = (i as f64).sqrt() / (DOF_DISC_POINTS as f64).sqrt();
        let point = [(r * theta.cos()) as f32, (r * theta.sin()) as f32];
        if i % 5 == 0 {
            sixteen.push(point);
        } else {
            sixty_four.push(point);
        }
    }
    (sixteen, sixty_four)
}

/// GTAO's directions and steps for `samples` (three's `GTAONode`): 3 directions under 30
/// samples, else 5, and as many steps as make up the samples.
pub fn gtao_directions(samples: u32) -> (u32, u32) {
    let directions = if samples < 30 { 3 } else { 5 };
    (directions, samples.max(1).div_ceil(directions))
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct GtaoUniform {
    projection: [[f32; 4]; 4],
    inverse_projection: [[f32; 4]; 4],
    params: [f32; 4],
    size: [f32; 4],
    steps: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct TraaUniform {
    current_inverse: [[f32; 4]; 4],
    previous_inverse: [[f32; 4]; 4],
    current: [[f32; 4]; 4],
    previous: [[f32; 4]; 4],
    size: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct BlurUniform {
    step: [f32; 4],
    texel: [f32; 4],
    taps: [[f32; 4]; MAX_TAPS],
}

/// Depth of field's numbers. Its WGSL twin is `Dof` in shaders/dof.wesl. The kernels after
/// `size` are written once, when the targets are made.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct DofUniform {
    inverse_projection: [[f32; 4]; 4],
    params: [f32; 4],
    size: [f32; 4],
    gauss: [[f32; 4]; 2],
    points64: [[f32; 4]; 32],
    points16: [[f32; 4]; 8],
}

/// The bytes of [`DofUniform`] written each frame: the projection, the focus and the sizes.
const DOF_FRAME_BYTES: usize = 64 + 16 + 16;

/// A colour target the passes draw into and read back.
struct Target {
    label: &'static str,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
}

impl Target {
    fn new(
        device: &wgpu::Device,
        label: &'static str,
        size: (u32, u32),
        format: wgpu::TextureFormat,
    ) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: size.0.max(1),
                height: size.1.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            label,
            texture,
            view,
        }
    }

    /// Its texture, labelled, for a census.
    fn labelled(&self) -> (&'static str, wgpu::Texture) {
        (self.label, self.texture.clone())
    }
}

/// A full-screen pass's pipeline and its bind group layout.
struct Stage {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
}

/// The post-processing's pipelines and samplers.
pub struct Post {
    gtao: Stage,
    bright: Stage,
    blur: Stage,
    composite: Stage,
    beauty: Stage,
    traa: Stage,
    dof: DofStages,
    linear: wgpu::Sampler,
    nearest: wgpu::Sampler,
    /// Stand-ins when a pass is off: no occlusion (white), no bloom (black).
    white: Target,
    black: Target,
}

/// Depth of field's pipelines, one a step (three's materials).
struct DofStages {
    coc: Stage,
    soften_across: Stage,
    soften_down: Stage,
    blur64_near: Stage,
    blur64_far: Stage,
    blur16: Stage,
    composite: Stage,
}

/// The targets and bind groups for one size of drawing.
pub struct PostFrame {
    size: (u32, u32),
    settings: PostSettings,
    gtao: Option<GtaoFrame>,
    bloom: Option<BloomFrame>,
    beauty: Target,
    beauty_group: wgpu::BindGroup,
    traa: Option<TraaFrame>,
    /// The scene's depth, which depth of field reads when it's made.
    depth: wgpu::TextureView,
    /// Depth of field's targets while something's in focus, and the focus.
    dof: Option<DofFrame>,
    focus: Option<Focus>,
    /// Every texture it made, labelled (for a census, and to free on drop), depth of field's
    /// apart.
    textures: Vec<(&'static str, wgpu::Texture)>,
}

/// Depth of field's targets and bind groups (three's `DepthOfFieldNode`'s, with the lab's trim of
/// the near blur to half size and one channel).
struct DofFrame {
    uniform: wgpu::Buffer,
    /// Full size: each pixel's circle of confusion, near field in r, far in g.
    coc: Target,
    /// Half size: the near circles softened across, then down.
    across: Target,
    softened: Target,
    /// Half size: the 64-tap blur (each field's in turn), then each field's 16-tap max.
    blur64: Target,
    near: Target,
    far: Target,
    /// Full size: the fields over the sharp frame.
    composite: Target,
    coc_group: wgpu::BindGroup,
    across_group: wgpu::BindGroup,
    down_group: wgpu::BindGroup,
    blur16_group: wgpu::BindGroup,
    /// For each frame it may blur (TRAA's two histories, or the beauty): its 64-tap blurs' groups,
    /// near and far, and its composite's.
    inputs: Vec<[wgpu::BindGroup; 3]>,
}

impl DofFrame {
    fn textures(&self) -> [&Target; 7] {
        [
            &self.coc,
            &self.across,
            &self.softened,
            &self.blur64,
            &self.near,
            &self.far,
            &self.composite,
        ]
    }
}

impl Drop for DofFrame {
    /// Frees its targets at once (as [`PostFrame`]'s drop does): inspect mode comes and goes.
    fn drop(&mut self) {
        for target in self.textures() {
            target.texture.destroy();
        }
    }
}

/// A frame's unjittered view-projection and jittered inverse, as TRAA keeps them.
type Cameras = ([[f32; 4]; 4], [[f32; 4]; 4]);

/// TRAA's state: two histories drawn into in turn (each frame reads one and writes the other),
/// last frame's depth, and last frame's cameras.
struct TraaFrame {
    histories: [Target; 2],
    /// Group `i` reads history `i` and is drawn into the other.
    groups: [wgpu::BindGroup; 2],
    uniform: wgpu::Buffer,
    depth: wgpu::Texture,
    previous_depth: wgpu::Texture,
    /// The history last drawn into, and whether there's one yet.
    latest: Cell<usize>,
    has_history: Cell<bool>,
    /// Last frame's unjittered view-projection and jittered inverse.
    previous: Cell<Option<Cameras>>,
}

struct GtaoFrame {
    target: Target,
    uniform: wgpu::Buffer,
    group: wgpu::BindGroup,
    directions: u32,
    steps: u32,
}

struct BloomFrame {
    bright: Target,
    bright_group: wgpu::BindGroup,
    /// Each mip's two targets: across, then down. The composite is drawn into the first mip's
    /// across target (three's), which nothing reads by then.
    mips: Vec<(Target, Target)>,
    blur_groups: Vec<(wgpu::BindGroup, wgpu::BindGroup)>,
    composite_group: wgpu::BindGroup,
}

/// A bind group layout entry for a fragment-stage texture of `sample_type`.
fn texture_entry(binding: u32, sample_type: wgpu::TextureSampleType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn sampler_entry(binding: u32, kind: wgpu::SamplerBindingType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(kind),
        count: None,
    }
}

fn uniform_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

const FILTERABLE: wgpu::TextureSampleType = wgpu::TextureSampleType::Float { filterable: true };
const UNFILTERABLE: wgpu::TextureSampleType = wgpu::TextureSampleType::Float { filterable: false };

/// A full-screen pass: `module`'s `vs` and `fs`, drawing into `format`.
fn stage(
    device: &wgpu::Device,
    label: &str,
    module: &wgpu::ShaderModule,
    fs: &str,
    entries: &[wgpu::BindGroupLayoutEntry],
    format: wgpu::TextureFormat,
) -> Stage {
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries,
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs"),
            buffers: &[],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(fs),
            targets: &[Some(format.into())],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    });
    Stage { pipeline, layout }
}

/// What stamps a pass's start and end for the frame's GPU time (`saya_gfx::timer`), or `None`.
pub type Stamp<'t> = dyn Fn() -> Option<wgpu::RenderPassTimestampWrites<'t>> + 't;

/// Records one full-screen draw of `stage` into `target`, cleared to `clear` first, its pass
/// stamped by `stamp`.
fn draw(
    encoder: &mut wgpu::CommandEncoder,
    label: &str,
    stage: &Stage,
    group: &wgpu::BindGroup,
    target: &wgpu::TextureView,
    clear: wgpu::Color,
    stamp: &Stamp<'_>,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(clear),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: stamp(),
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_pipeline(&stage.pipeline);
    pass.set_bind_group(0, group, &[]);
    pass.draw(0..3, 0..1);
}

/// A bind group entry for a texture view.
fn view_entry(binding: u32, view: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::TextureView(view),
    }
}

/// A size halved, rounded down, never under a pixel.
fn half(size: (u32, u32)) -> (u32, u32) {
    ((size.0 / 2).max(1), (size.1 / 2).max(1))
}

/// A size halved, rounded to the nearest (depth of field's, `Math.round`), never under a pixel.
fn half_rounded(size: (u32, u32)) -> (u32, u32) {
    (size.0.div_ceil(2).max(1), size.1.div_ceil(2).max(1))
}

impl Post {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let module = |label: &str, source: &str| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            })
        };
        let gtao_module = module("occlusion", shaders::GTAO);
        let bloom_module = module("bloom", shaders::BLOOM);
        let beauty_module = module("beauty", shaders::BEAUTY);
        let traa_module = module("traa", shaders::TRAA);
        let dof_module = module("depth of field", shaders::DOF);
        let nonfiltering = wgpu::SamplerBindingType::NonFiltering;
        let filtering = wgpu::SamplerBindingType::Filtering;
        let gtao = stage(
            device,
            "occlusion",
            &gtao_module,
            "fs",
            &[
                uniform_entry(0),
                texture_entry(1, wgpu::TextureSampleType::Depth),
                sampler_entry(2, nonfiltering),
            ],
            wgpu::TextureFormat::R8Unorm,
        );
        let bright = stage(
            device,
            "bloom bright",
            &bloom_module,
            "fs_bright",
            &[
                texture_entry(0, FILTERABLE),
                sampler_entry(1, filtering),
                texture_entry(2, FILTERABLE),
                uniform_entry(3),
            ],
            HDR_FORMAT,
        );
        let blur = stage(
            device,
            "bloom blur",
            &bloom_module,
            "fs_blur",
            &[
                texture_entry(0, FILTERABLE),
                sampler_entry(1, filtering),
                uniform_entry(4),
            ],
            HDR_FORMAT,
        );
        let composite = stage(
            device,
            "bloom composite",
            &bloom_module,
            "fs_composite",
            &[
                sampler_entry(1, filtering),
                texture_entry(5, FILTERABLE),
                texture_entry(6, FILTERABLE),
                texture_entry(7, FILTERABLE),
                texture_entry(8, FILTERABLE),
                texture_entry(9, FILTERABLE),
                uniform_entry(10),
            ],
            HDR_FORMAT,
        );
        let beauty = stage(
            device,
            "beauty",
            &beauty_module,
            "fs",
            &[
                texture_entry(0, UNFILTERABLE),
                texture_entry(1, FILTERABLE),
                texture_entry(2, FILTERABLE),
                sampler_entry(3, filtering),
                uniform_entry(4),
            ],
            HDR_FORMAT,
        );
        let traa = stage(
            device,
            "traa",
            &traa_module,
            "fs",
            &[
                uniform_entry(0),
                texture_entry(1, UNFILTERABLE),
                texture_entry(2, FILTERABLE),
                texture_entry(3, wgpu::TextureSampleType::Depth),
                texture_entry(4, wgpu::TextureSampleType::Depth),
                sampler_entry(5, filtering),
                sampler_entry(6, nonfiltering),
            ],
            HDR_FORMAT,
        );
        // Depth of field: each step's own bindings of the module's (dof.wesl).
        let dof_stage = |label: &str, fs: &str, bindings: &[u32], format: wgpu::TextureFormat| {
            let entries: Vec<_> = bindings
                .iter()
                .map(|&binding| match binding {
                    0 => uniform_entry(0),
                    1 => texture_entry(1, wgpu::TextureSampleType::Depth),
                    6 => sampler_entry(6, filtering),
                    b => texture_entry(b, FILTERABLE),
                })
                .collect();
            stage(device, label, &dof_module, fs, &entries, format)
        };
        let dof = DofStages {
            coc: dof_stage("dof coc", "fs_coc", &[0, 1], wgpu::TextureFormat::Rg16Float),
            soften_across: dof_stage(
                "dof soften across",
                "fs_soften_across",
                &[0, 3, 6],
                wgpu::TextureFormat::R16Float,
            ),
            soften_down: dof_stage(
                "dof soften down",
                "fs_soften_down",
                &[0, 3, 6],
                wgpu::TextureFormat::R16Float,
            ),
            blur64_near: dof_stage(
                "dof blur64 near",
                "fs_blur64_near",
                &[0, 2, 3, 6],
                HDR_FORMAT,
            ),
            blur64_far: dof_stage("dof blur64 far", "fs_blur64_far", &[0, 2, 3, 6], HDR_FORMAT),
            blur16: dof_stage("dof blur16", "fs_blur16", &[0, 2, 6], HDR_FORMAT),
            composite: dof_stage(
                "dof composite",
                "fs_composite",
                &[0, 2, 4, 5, 6],
                HDR_FORMAT,
            ),
        };
        let sampler = |label: &str, filter: wgpu::FilterMode| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some(label),
                mag_filter: filter,
                min_filter: filter,
                ..wgpu::SamplerDescriptor::default()
            })
        };
        let solid = |label: &'static str, value: f32| {
            let target = Target::new(device, label, (1, 1), HDR_FORMAT);
            let mut encoder = device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(label) });
            let value = f64::from(value);
            encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(label),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: value,
                            g: value,
                            b: value,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            queue.submit([encoder.finish()]);
            target
        };
        Self {
            gtao,
            bright,
            blur,
            composite,
            beauty,
            traa,
            dof,
            linear: sampler("post, linear", wgpu::FilterMode::Linear),
            nearest: sampler("post, nearest", wgpu::FilterMode::Nearest),
            white: solid("no occlusion", 1.0),
            black: solid("no bloom", 0.0),
        }
    }

    /// Its own textures (the stand-ins for a pass that's off), labelled, for a census.
    pub fn textures(&self) -> [(&'static str, &wgpu::Texture); 2] {
        [
            (self.white.label, &self.white.texture),
            (self.black.label, &self.black.texture),
        ]
    }

    /// The pipelines it built.
    pub fn pipeline_count(&self) -> usize {
        6 + 7
    }

    /// The targets for a drawing of `size` whose scene is `scene` (its light) and `depth_texture`
    /// (its depth, which TRAA copies each frame), with `settings`' passes.
    pub fn frame(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &wgpu::TextureView,
        depth_texture: &wgpu::Texture,
        size: (u32, u32),
        settings: PostSettings,
    ) -> PostFrame {
        let size = (size.0.max(1), size.1.max(1));
        let depth_view = depth_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let depth = &depth_view;
        let mut textures = Vec::new();
        let uniform = |label: &str, bytes: &[u8]| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: bytes.len() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(&buffer, 0, bytes);
            buffer
        };
        let group =
            |label: &str, layout: &wgpu::BindGroupLayout, entries: &[wgpu::BindGroupEntry<'_>]| {
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some(label),
                    layout,
                    entries,
                })
            };
        // Occlusion, at its share of the size (three rounds it).
        let gtao = settings.occlusion.map(|o| {
            let ao_size = (
                ((size.0 as f32 * o.resolution).round() as u32).max(1),
                ((size.1 as f32 * o.resolution).round() as u32).max(1),
            );
            let target = Target::new(device, "occlusion", ao_size, wgpu::TextureFormat::R8Unorm);
            textures.push(target.labelled());
            let (directions, steps) = gtao_directions(o.samples);
            let uniform = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("occlusion"),
                size: std::mem::size_of::<GtaoUniform>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let group = group(
                "occlusion",
                &self.gtao.layout,
                &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: uniform.as_entire_binding(),
                    },
                    view_entry(1, depth),
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.nearest),
                    },
                ],
            );
            GtaoFrame {
                target,
                uniform,
                group,
                directions,
                steps,
            }
        });
        let occlusion_view = gtao.as_ref().map_or(&self.white.view, |g| &g.target.view);

        // Bloom: the bright pass and five mips, from half the size down.
        let bloom = settings.bloom.map(|b| {
            let first = half(size);
            let bright = Target::new(device, "bloom bright", first, HDR_FORMAT);
            textures.push(bright.labelled());
            let bright_uniform = uniform(
                "bloom bright",
                bytemuck::bytes_of(&[
                    b.threshold,
                    BLOOM_SMOOTH_WIDTH,
                    first.0 as f32,
                    first.1 as f32,
                ]),
            );
            let bright_group = group(
                "bloom bright",
                &self.bright.layout,
                &[
                    view_entry(0, scene),
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.linear),
                    },
                    view_entry(2, occlusion_view),
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: bright_uniform.as_entire_binding(),
                    },
                ],
            );
            let mut mips = Vec::with_capacity(BLOOM_MIPS);
            let mut mip_size = first;
            for _ in 0..BLOOM_MIPS {
                let across = Target::new(device, "bloom across", mip_size, HDR_FORMAT);
                let down = Target::new(device, "bloom down", mip_size, HDR_FORMAT);
                textures.push(across.labelled());
                textures.push(down.labelled());
                mips.push((across, down, mip_size));
                mip_size = half(mip_size);
            }
            let mut blur_groups = Vec::with_capacity(BLOOM_MIPS);
            for (i, (across, _, mip_size)) in mips.iter().enumerate() {
                let (centre, taps) = bloom_kernel(BLOOM_KERNELS[i]);
                let texel = [1.0 / mip_size.0 as f32, 1.0 / mip_size.1 as f32];
                let blur_uniform = |step: [f32; 2]| {
                    let mut u = BlurUniform {
                        step: [step[0], step[1], 0.0, 0.0],
                        texel: [texel[0], texel[1], centre, taps.len() as f32],
                        taps: [[0.0; 4]; MAX_TAPS],
                    };
                    for (slot, (offset, weight)) in u.taps.iter_mut().zip(&taps) {
                        *slot = [*offset, *weight, 0.0, 0.0];
                    }
                    uniform("bloom blur", bytemuck::bytes_of(&u))
                };
                let source = if i == 0 {
                    &bright.view
                } else {
                    &mips[i - 1].1.view
                };
                let blur_group = |source: &wgpu::TextureView, buffer: &wgpu::Buffer| {
                    group(
                        "bloom blur",
                        &self.blur.layout,
                        &[
                            view_entry(0, source),
                            wgpu::BindGroupEntry {
                                binding: 1,
                                resource: wgpu::BindingResource::Sampler(&self.linear),
                            },
                            wgpu::BindGroupEntry {
                                binding: 4,
                                resource: buffer.as_entire_binding(),
                            },
                        ],
                    )
                };
                let across_group = blur_group(source, &blur_uniform([texel[0], 0.0]));
                let down_group = blur_group(&across.view, &blur_uniform([0.0, texel[1]]));
                blur_groups.push((across_group, down_group));
            }
            let weights = bloom_weights(b.radius);
            let composite_uniform = uniform(
                "bloom composite",
                bytemuck::bytes_of(&[
                    b.strength,
                    0.0,
                    first.0 as f32,
                    first.1 as f32,
                    weights[0],
                    weights[1],
                    weights[2],
                    weights[3],
                    weights[4],
                    0.0,
                    0.0,
                    0.0,
                ]),
            );
            let mut entries = vec![wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&self.linear),
            }];
            for (i, (_, down, _)) in mips.iter().enumerate() {
                entries.push(view_entry(5 + i as u32, &down.view));
            }
            entries.push(wgpu::BindGroupEntry {
                binding: 10,
                resource: composite_uniform.as_entire_binding(),
            });
            let composite_group = group("bloom composite", &self.composite.layout, &entries);
            BloomFrame {
                bright,
                bright_group,
                mips: mips.into_iter().map(|(a, d, _)| (a, d)).collect(),
                blur_groups,
                composite_group,
            }
        });
        let bloom_view = bloom
            .as_ref()
            .map_or(&self.black.view, |b| &b.mips[0].0.view);

        let beauty = Target::new(device, "beauty", size, HDR_FORMAT);
        textures.push(beauty.labelled());
        let beauty_uniform = uniform(
            "beauty",
            bytemuck::bytes_of(&[size.0 as f32, size.1 as f32, 0.0, 0.0]),
        );
        let beauty_group = group(
            "beauty",
            &self.beauty.layout,
            &[
                view_entry(0, scene),
                view_entry(1, occlusion_view),
                view_entry(2, bloom_view),
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&self.linear),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: beauty_uniform.as_entire_binding(),
                },
            ],
        );
        let traa = settings.traa.then(|| {
            let histories = [
                Target::new(device, "traa history", size, HDR_FORMAT),
                Target::new(device, "traa history", size, HDR_FORMAT),
            ];
            let previous_depth = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("traa previous depth"),
                size: depth_texture.size(),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: depth_texture.format(),
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let previous_view = previous_depth.create_view(&wgpu::TextureViewDescriptor::default());
            textures.extend(histories.iter().map(Target::labelled));
            textures.push(("traa previous depth", previous_depth.clone()));
            let uniform = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("traa"),
                size: std::mem::size_of::<TraaUniform>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let traa_group = |history: &wgpu::TextureView| {
                group(
                    "traa",
                    &self.traa.layout,
                    &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: uniform.as_entire_binding(),
                        },
                        view_entry(1, &beauty.view),
                        view_entry(2, history),
                        view_entry(3, depth),
                        view_entry(4, &previous_view),
                        wgpu::BindGroupEntry {
                            binding: 5,
                            resource: wgpu::BindingResource::Sampler(&self.linear),
                        },
                        wgpu::BindGroupEntry {
                            binding: 6,
                            resource: wgpu::BindingResource::Sampler(&self.nearest),
                        },
                    ],
                )
            };
            let groups = [
                traa_group(&histories[0].view),
                traa_group(&histories[1].view),
            ];
            TraaFrame {
                histories,
                groups,
                uniform,
                depth: depth_texture.clone(),
                previous_depth,
                latest: Cell::new(0),
                has_history: Cell::new(false),
                previous: Cell::new(None),
            }
        });
        PostFrame {
            size,
            settings,
            gtao,
            bloom,
            beauty,
            beauty_group,
            traa,
            depth: depth_view.clone(),
            dof: None,
            focus: None,
            textures,
        }
    }

    /// Depth of field's targets for `frame`, and the bind groups that read whichever of its
    /// frames depth of field will blur.
    fn dof_frame(&self, device: &wgpu::Device, queue: &wgpu::Queue, frame: &PostFrame) -> DofFrame {
        let size = frame.size;
        let halved = half_rounded(size);
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("depth of field"),
            size: std::mem::size_of::<DofUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        // The kernels, once.
        let mut constant = DofUniform::zeroed();
        for (i, w) in gaussian_weights(DOF_SOFTEN_TAPS).into_iter().enumerate() {
            constant.gauss[i / 4][i % 4] = w;
        }
        let (sixteen, sixty_four) = vogel_discs();
        for (k, p) in sixty_four.iter().enumerate() {
            constant.points64[k / 2][(k % 2) * 2..(k % 2) * 2 + 2].copy_from_slice(p);
        }
        for (k, p) in sixteen.iter().enumerate() {
            constant.points16[k / 2][(k % 2) * 2..(k % 2) * 2 + 2].copy_from_slice(p);
        }
        queue.write_buffer(&uniform, 0, bytemuck::bytes_of(&constant));

        let coc = Target::new(device, "dof coc", size, wgpu::TextureFormat::Rg16Float);
        let across = Target::new(device, "dof soften", halved, wgpu::TextureFormat::R16Float);
        let softened = Target::new(device, "dof soften", halved, wgpu::TextureFormat::R16Float);
        let blur64 = Target::new(device, "dof blur64", halved, HDR_FORMAT);
        let near = Target::new(device, "dof near", halved, HDR_FORMAT);
        let far = Target::new(device, "dof far", halved, HDR_FORMAT);
        let composite = Target::new(device, "dof composite", size, HDR_FORMAT);

        let uniform_binding = wgpu::BindGroupEntry {
            binding: 0,
            resource: uniform.as_entire_binding(),
        };
        let linear = wgpu::BindGroupEntry {
            binding: 6,
            resource: wgpu::BindingResource::Sampler(&self.linear),
        };
        let group = |label: &str, stage: &Stage, entries: &[wgpu::BindGroupEntry<'_>]| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: &stage.layout,
                entries,
            })
        };
        let stages = &self.dof;
        let coc_group = group(
            "dof coc",
            &stages.coc,
            &[uniform_binding.clone(), view_entry(1, &frame.depth)],
        );
        let across_group = group(
            "dof soften across",
            &stages.soften_across,
            &[
                uniform_binding.clone(),
                view_entry(3, &coc.view),
                linear.clone(),
            ],
        );
        let down_group = group(
            "dof soften down",
            &stages.soften_down,
            &[
                uniform_binding.clone(),
                view_entry(3, &across.view),
                linear.clone(),
            ],
        );
        let blur16_group = group(
            "dof blur16",
            &stages.blur16,
            &[
                uniform_binding.clone(),
                view_entry(2, &blur64.view),
                linear.clone(),
            ],
        );
        // What it blurs: TRAA's latest (either history), or the beauty without TRAA.
        let sources: Vec<&wgpu::TextureView> = match &frame.traa {
            Some(traa) => traa.histories.iter().map(|h| &h.view).collect(),
            None => vec![&frame.beauty.view],
        };
        let inputs = sources
            .into_iter()
            .map(|source| {
                [
                    group(
                        "dof blur64 near",
                        &stages.blur64_near,
                        &[
                            uniform_binding.clone(),
                            view_entry(2, source),
                            view_entry(3, &softened.view),
                            linear.clone(),
                        ],
                    ),
                    group(
                        "dof blur64 far",
                        &stages.blur64_far,
                        &[
                            uniform_binding.clone(),
                            view_entry(2, source),
                            view_entry(3, &coc.view),
                            linear.clone(),
                        ],
                    ),
                    group(
                        "dof composite",
                        &stages.composite,
                        &[
                            uniform_binding.clone(),
                            view_entry(2, source),
                            view_entry(4, &near.view),
                            view_entry(5, &far.view),
                            linear.clone(),
                        ],
                    ),
                ]
            })
            .collect();
        DofFrame {
            uniform,
            coc,
            across,
            softened,
            blur64,
            near,
            far,
            composite,
            coc_group,
            across_group,
            down_group,
            blur16_group,
            inputs,
        }
    }

    /// Records the passes for `frame` after the scene: the occlusion, the bloom, the beauty,
    /// TRAA and depth of field, each pass stamped by `stamp`. Returns the draws recorded (each a
    /// single triangle).
    pub fn run(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        queue: &wgpu::Queue,
        frame: &PostFrame,
        camera: &PostCamera,
        stamp: &Stamp<'_>,
    ) -> u32 {
        let mut draws = 0;
        if let (Some(gtao), Some(o)) = (&frame.gtao, frame.settings.occlusion) {
            let ao_size = (gtao.target.texture.width(), gtao.target.texture.height());
            queue.write_buffer(
                &gtao.uniform,
                0,
                bytemuck::bytes_of(&GtaoUniform {
                    projection: camera.projection,
                    inverse_projection: camera.inverse_projection,
                    params: [o.radius, o.thickness, o.scale, gtao.directions as f32],
                    size: [
                        ao_size.0 as f32,
                        ao_size.1 as f32,
                        frame.size.0 as f32,
                        frame.size.1 as f32,
                    ],
                    steps: [gtao.steps as f32, 0.0, 0.0, 0.0],
                }),
            );
            draw(
                encoder,
                "occlusion",
                &self.gtao,
                &gtao.group,
                &gtao.target.view,
                wgpu::Color::WHITE,
                stamp,
            );
            draws += 1;
        }
        if let Some(bloom) = &frame.bloom {
            let clear = wgpu::Color::TRANSPARENT;
            draw(
                encoder,
                "bloom bright",
                &self.bright,
                &bloom.bright_group,
                &bloom.bright.view,
                clear,
                stamp,
            );
            for ((across, down), (across_group, down_group)) in
                bloom.mips.iter().zip(&bloom.blur_groups)
            {
                draw(
                    encoder,
                    "bloom across",
                    &self.blur,
                    across_group,
                    &across.view,
                    clear,
                    stamp,
                );
                draw(
                    encoder,
                    "bloom down",
                    &self.blur,
                    down_group,
                    &down.view,
                    clear,
                    stamp,
                );
            }
            draw(
                encoder,
                "bloom composite",
                &self.composite,
                &bloom.composite_group,
                &bloom.mips[0].0.view,
                clear,
                stamp,
            );
            draws += 2 + 2 * bloom.mips.len() as u32;
        }
        draw(
            encoder,
            "beauty",
            &self.beauty,
            &frame.beauty_group,
            &frame.beauty.view,
            wgpu::Color::TRANSPARENT,
            stamp,
        );
        draws += 1;
        if let Some(traa) = &frame.traa {
            // Last frame's history is read; the other is drawn into and becomes the latest.
            let read = traa.latest.get();
            let write = 1 - read;
            let current = (camera.view_projection, camera.inverse_view_projection);
            let previous = traa.previous.get().unwrap_or(current);
            let history = camera.history && traa.has_history.get();
            queue.write_buffer(
                &traa.uniform,
                0,
                bytemuck::bytes_of(&TraaUniform {
                    current_inverse: camera.inverse_view_projection,
                    previous_inverse: previous.1,
                    current: camera.view_projection,
                    previous: previous.0,
                    size: [
                        frame.size.0 as f32,
                        frame.size.1 as f32,
                        if history { 1.0 } else { 0.0 },
                        0.0,
                    ],
                }),
            );
            draw(
                encoder,
                "traa",
                &self.traa,
                &traa.groups[read],
                &traa.histories[write].view,
                wgpu::Color::TRANSPARENT,
                stamp,
            );
            // This frame's depth, for the next.
            encoder.copy_texture_to_texture(
                traa.depth.as_image_copy(),
                traa.previous_depth.as_image_copy(),
                traa.depth.size(),
            );
            traa.latest.set(write);
            traa.has_history.set(true);
            traa.previous.set(Some(current));
            draws += 1;
        }
        if let (Some(dof), Some(focus), Some(settings)) =
            (&frame.dof, frame.focus, frame.settings.depth_of_field)
        {
            draws += self.run_dof(encoder, queue, frame, dof, camera, focus, settings, stamp);
        }
        draws
    }

    /// Records depth of field over the frame so far (three's order: the circles, the near ones
    /// softened, each field's 64-tap blur and 16-tap max, the composite). Returns its draws.
    #[allow(clippy::too_many_arguments)]
    fn run_dof(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        queue: &wgpu::Queue,
        frame: &PostFrame,
        dof: &DofFrame,
        camera: &PostCamera,
        focus: Focus,
        settings: DepthOfField,
        stamp: &Stamp<'_>,
    ) -> u32 {
        let halved = (dof.blur64.texture.width(), dof.blur64.texture.height());
        let mut numbers = DofUniform::zeroed();
        numbers.inverse_projection = camera.inverse_projection;
        numbers.params = [
            focus.distance,
            settings.focus_range,
            settings.bokeh * focus.amount,
            0.0,
        ];
        numbers.size = [
            frame.size.0 as f32,
            frame.size.1 as f32,
            halved.0 as f32,
            halved.1 as f32,
        ];
        queue.write_buffer(
            &dof.uniform,
            0,
            &bytemuck::bytes_of(&numbers)[..DOF_FRAME_BYTES],
        );
        let input = &dof.inputs[frame.traa.as_ref().map_or(0, |t| t.latest.get())];
        let clear = wgpu::Color::TRANSPARENT;
        let stages = &self.dof;
        let steps: [(&str, &Stage, &wgpu::BindGroup, &Target); 8] = [
            ("dof coc", &stages.coc, &dof.coc_group, &dof.coc),
            (
                "dof soften across",
                &stages.soften_across,
                &dof.across_group,
                &dof.across,
            ),
            (
                "dof soften down",
                &stages.soften_down,
                &dof.down_group,
                &dof.softened,
            ),
            (
                "dof blur64 near",
                &stages.blur64_near,
                &input[0],
                &dof.blur64,
            ),
            (
                "dof blur16 near",
                &stages.blur16,
                &dof.blur16_group,
                &dof.near,
            ),
            ("dof blur64 far", &stages.blur64_far, &input[1], &dof.blur64),
            (
                "dof blur16 far",
                &stages.blur16,
                &dof.blur16_group,
                &dof.far,
            ),
            (
                "dof composite",
                &stages.composite,
                &input[2],
                &dof.composite,
            ),
        ];
        for (label, stage, group, target) in steps {
            draw(encoder, label, stage, group, &target.view, clear, stamp);
        }
        steps.len() as u32
    }
}

impl PostFrame {
    /// What the output pass tone maps: depth of field's composite while something's in focus,
    /// else TRAA's latest, or the beauty without it.
    pub fn output(&self) -> &wgpu::TextureView {
        if let Some(dof) = &self.dof {
            return &dof.composite.view;
        }
        match &self.traa {
            Some(traa) => &traa.histories[traa.latest.get()].view,
            None => &self.beauty.view,
        }
    }

    /// Focuses depth of field on `focus` from the next run, or stops it (`None`). Its targets are
    /// made when focusing begins and freed when it ends; with no depth of field in the settings,
    /// nothing is.
    pub fn focus(
        &mut self,
        post: &Post,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        focus: Option<Focus>,
    ) {
        let focusing = focus.is_some() && self.settings.depth_of_field.is_some();
        if focusing && self.dof.is_none() {
            self.dof = Some(post.dof_frame(device, queue, self));
        } else if !focusing {
            self.dof = None;
        }
        self.focus = focus.filter(|_| focusing);
    }

    /// Whether depth of field runs (something's in focus and the settings have it).
    pub fn focusing(&self) -> bool {
        self.dof.is_some()
    }

    /// The size it was made for.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Every texture it holds, labelled, for a census: depth of field's while it's made.
    pub fn textures(&self) -> Vec<(&'static str, &wgpu::Texture)> {
        let mut all: Vec<_> = self.textures.iter().map(|(l, t)| (*l, t)).collect();
        if let Some(dof) = &self.dof {
            all.extend(dof.textures().map(|t| (t.label, &t.texture)));
        }
        all
    }
}

impl Drop for PostFrame {
    /// Frees its textures at once: in a browser a dropped texture otherwise lives until the
    /// page's garbage collector takes it.
    fn drop(&mut self) {
        for (_, texture) in &self.textures {
            texture.destroy();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bloom_kernels_are_threes_merged_pairs() {
        // The survey's table, from three r186's own formulas.
        let (centre, taps) = bloom_kernel(6);
        assert!((centre - 0.199_47).abs() < 1e-6);
        let expected = [
            (1.407_333_4, 0.297_016_33),
            (3.294_215, 0.091_753_76),
            (5.0, 0.008_764_1),
        ];
        assert_eq!(taps.len(), 3);
        for ((o, w), (eo, ew)) in taps.iter().zip(expected) {
            assert!((o - eo).abs() < 1e-5 && (w - ew).abs() < 1e-6, "{o} {w}");
        }
        // The widest has eleven taps, the last at 21 texels; its sum misses a little of 1.
        let (centre, taps) = bloom_kernel(22);
        assert_eq!(taps.len(), 11);
        assert!((taps[10].0 - 21.0).abs() < 1e-5);
        let total = centre + 2.0 * taps.iter().map(|t| t.1).sum::<f32>();
        assert!((total - 0.996_65).abs() < 1e-4, "{total}");
    }

    #[test]
    fn at_half_a_radius_every_mip_weighs_the_same() {
        assert!(bloom_weights(0.5).iter().all(|w| (w - 0.6).abs() < 1e-6));
        assert_eq!(bloom_weights(0.0), BLOOM_FACTORS);
    }

    #[test]
    fn the_jitter_is_halton_two_three_less_a_half() {
        // The survey's table of three's offsets.
        let first = jitter(0);
        assert!(first[0] == 0.0 && (first[1] + 1.0 / 6.0).abs() < 1e-6);
        let second = jitter(1);
        assert!((second[0] + 0.25).abs() < 1e-6 && (second[1] - 1.0 / 6.0).abs() < 1e-6);
        let last = jitter(31);
        assert!((last[0] + 0.484_375).abs() < 1e-6 && (last[1] - 0.290_123).abs() < 1e-5);
        // It repeats every 32 frames.
        assert_eq!(jitter(32), jitter(0));
    }

    #[test]
    fn depth_of_fields_kernels_are_threes() {
        // The survey's weights for three's gaussianBlur(…, 1, 2): seven taps a side, summing to 1.
        let weights = gaussian_weights(DOF_SOFTEN_TAPS);
        let expected = [
            0.171_834_22,
            0.156_756_46,
            0.119_007_11,
            0.075_188_59,
            0.039_533_26,
            0.017_298_36,
            0.006_299_11,
        ];
        for (w, e) in weights.iter().zip(expected) {
            assert!((w - e).abs() < 1e-7, "{w} {e}");
        }
        assert!((weights[0] + 2.0 * weights[1..].iter().sum::<f32>() - 1.0).abs() < 1e-6);
        // Vogel's discs: 16 and 64 points, the 16's from the centre out as three lists them.
        let (sixteen, sixty_four) = vogel_discs();
        assert_eq!((sixteen.len(), sixty_four.len()), (16, 64));
        assert_eq!(sixteen[0], [0.0, 0.0]);
        for (p, e) in sixteen.iter().zip([
            [0.0, 0.0],
            [0.210_94, -0.134_18],
            [0.149_85, -0.320_23],
            [-0.055_65, -0.429_42],
        ]) {
            assert!(
                (p[0] - e[0]).abs() < 1e-5 && (p[1] - e[1]).abs() < 1e-5,
                "{p:?}"
            );
        }
        let widest = sixty_four
            .iter()
            .map(|p| p[0].hypot(p[1]))
            .fold(0.0, f32::max);
        assert!((widest - 0.993_73).abs() < 1e-5, "{widest}");
    }

    #[test]
    fn depth_of_field_halves_round_as_threes() {
        assert_eq!(half_rounded((1919, 1081)), (960, 541));
        assert_eq!(half_rounded((1, 1)), (1, 1));
    }

    #[test]
    fn sixteen_samples_are_three_directions_of_six_steps() {
        assert_eq!(gtao_directions(16), (3, 6));
        assert_eq!(gtao_directions(32), (5, 7));
    }
}
