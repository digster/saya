//! saya's walk (the additions plan, checkpoint 2): its second example, a yard you walk through.
//! saya-example stays small and stays the template `saya new` copies; the walk is where each part
//! the plan adds is shown working, on every platform, under tests and stills of its own.
//!
//! So far it's the example's scene on a wider floor (the box, the boulder, far boulders as cards,
//! motes, the sky, the post-processing), walked with the keyboard (W, A, S and D by their place,
//! Shift to run, the arrows to turn), looked round with the mouse held (pointer lock) or dragged,
//! or steered with a gamepad; F asks for the whole screen, and V changes the view between the
//! walker's own eyes, a camera following them and a plan from above (saya-view's cameras, the
//! additions plan's checkpoint 3). Since checkpoint 7 the yard is a hundred metres across, its
//! sun's shadow three cascades round the camera, fog toward its edge, a lamp's spot light, three
//! thousand leaves falling (`src/leaves.rs`), and G draws every surface as facets. Every platform
//! runs this same code:
//!
//! - a desktop window (`src/main.rs`: `cargo run -p saya-walk`), with `--capture` and `--check`;
//! - a page in a browser with WebGPU (`src/web.rs` and `web/`: `saya serve saya-walk`);
//! - an iOS app, a Swift shell round a C interface (`src/ios.rs`, `ios/`), made as `saya new`
//!   makes one: a finger on the left half walks, one on the right looks, and an attached keyboard
//!   or pad steers as on a desktop.
//!
//! It's written once as saya-run's `App` (`src/app.rs`). The way it reads what a person holds
//! (`src/input.rs`) is its own, with no GPU, under its own tests; its cameras are saya-view's.

mod app;
mod cards;
pub mod figures;
pub mod input;
pub mod leaves;
pub mod look;
mod materials;
pub mod model;
pub mod models;
mod motes;
mod pictures;
pub mod readout;
pub mod scene;
mod sky;
pub mod things;

#[cfg(not(target_arch = "wasm32"))]
pub mod ios;
#[cfg(target_arch = "wasm32")]
mod web;

pub mod shaders {
    //! The walk's shaders as finished WGSL, joined by `build.rs` from `shaders/`.
    include!(concat!(env!("OUT_DIR"), "/shaders.rs"));
}

use std::cell::{Cell, RefCell};
use std::future::Future;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec2, Vec3};
use saya_gfx::capture::{CAPTURE_FORMAT, CaptureError, Readback, capture_texture};
use saya_gfx::gpu::{Gpu, GpuError, GpuRequest};
use saya_gfx::lines::LineList;
use saya_gfx::pipeline::{LayoutBuilder, PipelineBuilder, shader};
use saya_gfx::screen::{Screen, ScreenFrame};
use saya_gfx::shadow::{Cascade, CascadeBlock, CascadeCamera, ShadowMaps, cascades};
use saya_gfx::sky_light::SkyLight;
use saya_gfx::target::{DEPTH_FORMAT, DepthResolve, SceneTargets};
use saya_post::post::{Post, PostCamera, PostFrame, PostSettings, jittered};
use saya_post::{HDR_FORMAT, OutputPass};
use wgpu::util::DeviceExt;

use input::Input;
use saya_view::{
    Camera, FirstPersonCamera, FirstPersonSettings, FollowCamera, FollowSettings, Frustum,
    Projection,
};
use sky::Sky;

pub use saya_gfx::capture::Image;

/// How the walk opens: what a start after a lost device carries over, too.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    /// Whether the post-processing runs (occlusion, bloom, TRAA); without it the scene goes
    /// straight to the output pass.
    pub post: bool,
    /// Where the walker stands (x, z on the floor); none, the opening place.
    pub at: Option<[f32; 2]>,
    /// Their turn about the upright and their look up, radians; none, the opening ones.
    pub yaw: Option<f32>,
    pub pitch: Option<f32>,
    /// Which view the walk draws.
    pub view: View,
    /// Whether surfaces are drawn as facets, each triangle lit by its own face (G turns it on
    /// and off).
    pub facets: bool,
    /// How the edges of what's drawn are smoothed.
    pub antialias: Antialias,
    /// Whether the box of every copy the camera keeps is drawn (B turns it on and off).
    pub boxes: bool,
    /// How many figures walk the yard's loop.
    pub figures: usize,
    /// Seconds into the walk's time it starts at (the figures' loop, the leaves, the motes): none,
    /// 0.
    pub time: Option<f64>,
}

/// How the walk smooths the edges of what it draws (the additions plan, checkpoint 8).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Antialias {
    /// Four samples a pixel (MSAA): every frame's edges blended as it's drawn, with no frame
    /// before it needed, captures too. The walk's own.
    #[default]
    Msaa,
    /// saya-post's TRAA: each frame drawn a sub-pixel off and blended with those before. A
    /// capture, drawn alone, has none.
    Traa,
    /// Neither: one sample a pixel.
    Off,
}

impl Antialias {
    /// Its name, as the page's address and the window's flag give it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Msaa => "msaa",
            Self::Traa => "traa",
            Self::Off => "off",
        }
    }

    /// The way named `name`.
    pub fn named(name: &str) -> Option<Self> {
        [Self::Msaa, Self::Traa, Self::Off]
            .into_iter()
            .find(|antialias| antialias.name() == name)
    }
}

/// The walk's views, which V changes between.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    /// Through the walker's own eyes.
    #[default]
    FirstPerson,
    /// From behind and above the walker, a camera easing after them.
    Follow,
    /// A plan from straight above, the drawing's top toward −Z.
    Above,
}

impl View {
    /// The next view, as V turns them.
    pub fn next(self) -> Self {
        match self {
            Self::FirstPerson => Self::Follow,
            Self::Follow => Self::Above,
            Self::Above => Self::FirstPerson,
        }
    }

    /// Its name, as the page's address and the window's flag give it.
    pub fn name(self) -> &'static str {
        match self {
            Self::FirstPerson => "first",
            Self::Follow => "follow",
            Self::Above => "above",
        }
    }

    /// The view named `name`.
    pub fn named(name: &str) -> Option<Self> {
        [Self::FirstPerson, Self::Follow, Self::Above]
            .into_iter()
            .find(|view| view.name() == name)
    }
}

impl Default for Options {
    fn default() -> Self {
        Self {
            post: true,
            at: None,
            yaw: None,
            pitch: None,
            view: View::FirstPerson,
            facets: false,
            antialias: Antialias::Msaa,
            boxes: false,
            figures: look::FIGURES,
            time: None,
        }
    }
}

/// The walker, from the walk's look.
const WALKER: FirstPersonSettings = FirstPersonSettings {
    eye_height: look::EYE_HEIGHT,
    field_of_view_deg: look::FIELD_OF_VIEW_DEG,
    near: look::NEAR,
    far: look::FAR,
};

/// The camera following the walker, from the walk's look.
const FOLLOWING: FollowSettings = FollowSettings {
    distance: look::FOLLOW_DISTANCE,
    look_height: look::FOLLOW_LOOK_HEIGHT,
    lag: look::FOLLOW_LAG,
    lowest_pitch: -1.3,
    highest_pitch: 0.3,
    field_of_view_deg: look::FIELD_OF_VIEW_DEG,
    near: look::NEAR,
    far: look::FAR,
};

/// The block every scene draw shares. Its WGSL twin is `Frame` in shaders/scene.wesl; a test
/// holds the two to the same layout.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct FrameBlock {
    pub view_proj: [[f32; 4]; 4],
    pub inverse_view_proj: [[f32; 4]; 4],
    /// xyz: the eye; w: 1 where surfaces are drawn as facets.
    pub eye: [f32; 4],
    /// xyz: which way the camera looks, which picks a point's cascade.
    pub forward: [f32; 4],
    pub sun: [f32; 4],
    pub sun_color: [f32; 4],
    pub sun_disc: [f32; 4],
    pub sky: [f32; 4],
    /// The fog's thickness at the ground, how fast it thins with height, the ground's height.
    pub fog: [f32; 4],
    pub fog_color: [f32; 4],
    /// The lamp's spot light: where (and its reach), its aim (and its outer cone's cosine), its
    /// colour (and its inner cone's cosine).
    pub lamp_place: [f32; 4],
    pub lamp_aim: [f32; 4],
    pub lamp_color: [f32; 4],
    /// The sun's cascades, a layer of the shadow maps each.
    pub cascades: CascadeBlock,
}

/// The most inter-stage variables (what a vertex shader hands its fragment shader) any of the
/// walk's pipelines passes: its own shaders, saya-gfx's and saya-post's, counted as wgpu counts
/// them. The walk asks the device for this many rather than WebGPU's default of 16, as every saya
/// project does (the iOS simulator's Metal offers 15); `tests/shaders.rs` holds it to its shaders.
pub const INTER_STAGE_VARIABLES: u32 = 5;

/// What the walk asks of the GPU: WebGPU's default limits, which every adapter offers, with the
/// inter-stage variables cut to what its shaders use ([`INTER_STAGE_VARIABLES`]).
pub fn gpu_request() -> GpuRequest<'static> {
    GpuRequest {
        label: "saya walk",
        limits: wgpu::Limits {
            max_inter_stage_shader_variables: INTER_STAGE_VARIABLES,
            ..wgpu::Limits::default()
        },
        ..GpuRequest::default()
    }
}

/// What the walk couldn't do.
#[derive(Debug)]
pub enum WalkError {
    /// No GPU, or none that would give a device.
    Gpu(GpuError),
    /// The screen couldn't give a frame and drawing should stop.
    Screen(String),
    /// A frame couldn't be read back.
    Capture(CaptureError),
    /// A picture couldn't be read or decoded: its name, and why.
    Picture(String),
    /// A model's file couldn't be read: its name, and why.
    Model(String),
    /// The readout's font couldn't be read: its name, and why.
    Font(String),
}

impl std::fmt::Display for WalkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Gpu(error) => error.fmt(f),
            Self::Screen(why) => write!(f, "the screen: {why}"),
            Self::Capture(error) => error.fmt(f),
            Self::Picture(why) => write!(f, "a picture: {why}"),
            Self::Model(why) => write!(f, "a model: {why}"),
            Self::Font(why) => write!(f, "the font: {why}"),
        }
    }
}

impl std::error::Error for WalkError {}

impl From<GpuError> for WalkError {
    fn from(error: GpuError) -> Self {
        Self::Gpu(error)
    }
}

impl From<CaptureError> for WalkError {
    fn from(error: CaptureError) -> Self {
        Self::Capture(error)
    }
}

/// What a frame draws into besides its target: the scene's HDR light and depth, and the
/// post-processing's own, when it runs.
struct Targets {
    scene: SceneTargets,
    post: Option<PostFrame>,
}

impl Targets {
    /// The scene's targets at `size`, multisampled where `resolve` is given, and the
    /// post-processing's (as `settings` ask) when it runs.
    fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        post: Option<&Post>,
        settings: PostSettings,
        resolve: Option<&DepthResolve>,
        size: (u32, u32),
    ) -> Self {
        let scene = match resolve {
            Some(resolve) => SceneTargets::multisampled(device, size, HDR_FORMAT, None, resolve),
            None => SceneTargets::new(device, size, HDR_FORMAT, None),
        };
        let post = post.map(|post| {
            post.frame(
                device,
                queue,
                scene.color(),
                scene.depth_texture(),
                scene.size(),
                settings,
            )
        });
        Self { scene, post }
    }
}

/// The walk's renderer: the GPU, what it draws with, the walker and what steers them.
pub struct Walk {
    /// Kept for as long as the device lives: in a browser, dropping it aborts every GPU callback
    /// still pending (a capture's read-back would fail).
    _instance: wgpu::Instance,
    device: wgpu::Device,
    queue: wgpu::Queue,
    info: wgpu::AdapterInfo,
    screen: Option<Screen>,
    /// The drawing's size in pixels, and its pixels per point (pointer positions are in points).
    size: (u32, u32),
    pixel_ratio: f32,
    targets: Targets,
    shadows: ShadowMaps,
    sky: Sky,
    frame_buffer: wgpu::Buffer,
    frame_group: wgpu::BindGroup,
    backdrop_pipeline: wgpu::RenderPipeline,
    scene_pipeline: wgpu::RenderPipeline,
    shadow_pipeline: wgpu::RenderPipeline,
    vertices: wgpu::Buffer,
    vertex_count: u32,
    /// The far boulders, as cards of the boulder baked once (saya-gfx's far cards).
    cards: cards::Cards,
    /// The motes: soft glowing sprites in one of saya-gfx's batches.
    motes: motes::Motes,
    /// The things about the floor, copies of saya-gfx's meshes, and the walker's stand-in.
    things: things::Things,
    /// The ground and the sign, pictures read by name at the start.
    pictures: pictures::Pictures,
    /// Kenney's models, read whole by name at the start, and the pipelines every material is
    /// drawn with.
    models: models::Models,
    /// The figures: Kenney's rigged character, walking the loop and standing for the walker
    /// where the camera isn't their eyes; how many walk the loop; the walker's speed in the last
    /// step, and how far their own figure is into its clip.
    figures: figures::Figures,
    figure_count: usize,
    walker_speed: f32,
    walker_clip: f64,
    material_pipelines: materials::Pipelines,
    /// The falling leaves, placed every frame, and the draws and triangles they took last.
    leaves: leaves::Leaves,
    leaves_drawn: Cell<(u32, u64)>,
    /// The sun's cascades for the camera, as the last frame or capture placed them.
    cascades: Vec<Cascade>,
    /// Whether surfaces are drawn as facets.
    facets: bool,
    /// Seconds of frames since the start, which the motes drift by.
    elapsed: f64,
    /// The post-processing's passes, and whether they run.
    post: Option<Post>,
    output: OutputPass,
    /// How edges are smoothed, and with MSAA what resolves the scene's depth.
    antialias: Antialias,
    depth_resolve: Option<DepthResolve>,
    /// The readout and the boxes, over the finished frame (laid out as each frame is drawn), the
    /// view's safe area, the frame's time (smoothed, none before the first frame), and whether the
    /// boxes are drawn.
    readout: RefCell<readout::Readout>,
    insets: saya_run::Insets,
    frame_ms: Option<f32>,
    boxes: bool,
    /// The walker: where they stand and look, as a first-person camera.
    walker: FirstPersonCamera,
    /// The camera following them, and which view is drawn.
    follow: FollowCamera,
    view: View,
    input: Input,
    /// Whether the walk asks for the whole screen (F turns it on and off).
    fullscreen: bool,
    /// Whether the mouse is held for looking; where it isn't, a drag looks round.
    locked: bool,
    frames: u64,
    /// Which of TRAA's sub-pixel offsets the next frame on screen takes.
    jitter_frame: u32,
    /// Whether the screen's targets hold a frame TRAA can blend with (not since they were made).
    history: bool,
    /// The runner's time at the last frame, or none before the first and after being away
    /// (`src/app.rs`).
    last_sec: Option<f64>,
}

impl Walk {
    /// Starts the walk: a GPU from `instance` that can draw to `surface` (none, to capture only),
    /// configured at `size` pixels with `pixel_ratio` pixels per point, the sky painted and
    /// everything it draws with built, the walker where `options` say. It keeps the instance for
    /// as long as it lives.
    pub async fn new(
        instance: wgpu::Instance,
        surface: Option<wgpu::Surface<'static>>,
        size: (u32, u32),
        pixel_ratio: f32,
        options: Options,
    ) -> Result<Self, WalkError> {
        let Gpu {
            adapter,
            device,
            queue,
            info,
        } = Gpu::request(&instance, surface.as_ref(), &gpu_request()).await?;
        let size = (size.0.max(1), size.1.max(1));
        let screen = surface.map(|surface| Screen::new(surface, &adapter, &device, size));
        drop(adapter);

        // The sky, painted once and its light prepared; the sun's shadow maps, one layer for
        // each of its cascades.
        let sky = Sky::new(&device, &queue, Self::sun());
        let shadow_layout = ShadowMaps::layout(&device);
        let shadows = ShadowMaps::new(
            &device,
            &shadow_layout,
            look::SHADOW_MAP_SIZE,
            look::CASCADES.count,
        );

        // The scene pass's group: the frame's block, the shadow maps with the sampler a lit
        // shader filters them with, and the sky's light (saya-gfx's, at bindings 3 to 5).
        let frame_layout = LayoutBuilder::new("frame")
            .uniform::<FrameBlock>(0, wgpu::ShaderStages::VERTEX_FRAGMENT)
            .depth_array(1, wgpu::ShaderStages::FRAGMENT)
            .comparison_sampler(2, wgpu::ShaderStages::FRAGMENT)
            .entries(SkyLight::layout_entries(3))
            .build(&device);
        let frame_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("frame"),
            size: std::mem::size_of::<FrameBlock>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shadow_sampler = ShadowMaps::sampler(&device);
        let map = sky.light().map_view();
        let [e3, e4, e5] = sky.light().group_entries(&map, 3);
        let frame_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("frame"),
            layout: &frame_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: frame_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(shadows.array()),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&shadow_sampler),
                },
                e3,
                e4,
                e5,
            ],
        });

        // With MSAA, every pipeline that draws the scene draws at four samples a pixel.
        let depth_resolve =
            (options.antialias == Antialias::Msaa).then(|| DepthResolve::new(&device));
        let samples = if depth_resolve.is_some() {
            saya_gfx::target::MULTISAMPLES
        } else {
            1
        };
        let backdrop_pipeline = backdrop_pipeline(&device, &frame_layout, samples);
        let scene_pipeline = scene_pipeline(&device, &frame_layout, samples);
        let shadow_pipeline = shadow_pipeline(&device, &shadow_layout);
        let cards = cards::Cards::new(&device, &queue, &frame_layout, samples);
        let motes = motes::Motes::new(&device, &queue, &frame_layout, samples);
        let things = things::Things::new(&device, &frame_layout, &shadow_layout, samples);
        let material_layout = materials::layout(&device);
        let material_pipelines =
            materials::Pipelines::new(&device, &frame_layout, &material_layout, samples);
        let pictures = pictures::Pictures::load(&device, &queue, &material_layout).await?;
        let leaves = leaves::Leaves::load(&device, &queue, &material_layout).await?;
        let mut models = models::Models::load(
            &device,
            &queue,
            &material_layout,
            &shadow_layout,
            &model_files(),
        )
        .await?;
        let copies = yard_copies(&models);
        models.place(&copies);
        let figures = figures::Figures::load(
            &device,
            &queue,
            &frame_layout,
            &material_layout,
            &shadow_layout,
            samples,
        )
        .await?;
        let mesh = scene::vertices();
        let vertices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("scene"),
            contents: bytemuck::cast_slice(&mesh),
            usage: wgpu::BufferUsages::VERTEX,
        });

        // The output pass writes the screen's format and a capture's.
        let mut formats = vec![CAPTURE_FORMAT];
        if let Some(screen) = &screen
            && !formats.contains(&screen.view_format())
        {
            formats.push(screen.view_format());
        }
        let output = OutputPass::new(&device, &queue, &formats);
        let readout = readout::Readout::load(&device, &queue, &formats).await?;
        let post = options.post.then(|| Post::new(&device, &queue));
        let targets = Targets::new(
            &device,
            &queue,
            post.as_ref(),
            post_settings(options.antialias),
            depth_resolve.as_ref(),
            size,
        );
        let [x, z] = options.at.unwrap_or(look::OPENING_AT);
        let mut walker = FirstPersonCamera::new(
            Vec3::new(x, 0.0, z),
            options.yaw.unwrap_or(look::OPENING_YAW),
            options.pitch.unwrap_or(look::OPENING_PITCH),
            WALKER,
        );
        walker.set_position(within_bounds(walker.position()));
        let follow = FollowCamera::new(
            walker.position(),
            walker.yaw(),
            look::FOLLOW_PITCH,
            FOLLOWING,
        );
        tracing::info!("saya walk ready ({:?}, {})", info.backend, info.name);
        Ok(Self {
            _instance: instance,
            device,
            queue,
            info,
            screen,
            size,
            pixel_ratio: pixel_ratio.max(0.1),
            targets,
            shadows,
            sky,
            frame_buffer,
            frame_group,
            backdrop_pipeline,
            scene_pipeline,
            shadow_pipeline,
            vertices,
            vertex_count: mesh.len() as u32,
            cards,
            motes,
            things,
            pictures,
            models,
            material_pipelines,
            figures,
            figure_count: options.figures,
            walker_speed: 0.0,
            walker_clip: 0.0,
            leaves,
            leaves_drawn: Cell::new((0, 0)),
            cascades: Vec::new(),
            facets: options.facets,
            elapsed: options.time.filter(|t| t.is_finite()).unwrap_or(0.0),
            post,
            output,
            antialias: options.antialias,
            depth_resolve,
            readout: RefCell::new(readout),
            insets: saya_run::Insets::NONE,
            frame_ms: None,
            boxes: options.boxes,
            walker,
            follow,
            view: options.view,
            input: Input::default(),
            fullscreen: false,
            locked: false,
            frames: 0,
            jitter_frame: 0,
            history: false,
            last_sec: None,
        })
    }

    /// The device, for a host that routes its errors elsewhere.
    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    /// The graphics API and the adapter's name, as `Vulkan, llvmpipe (…)`.
    pub fn adapter(&self) -> String {
        format!("{:?}, {}", self.info.backend, self.info.name)
    }

    /// Frames drawn to the screen so far.
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// The walker: where they stand and look.
    pub fn walker(&self) -> &FirstPersonCamera {
        &self.walker
    }

    /// The camera following the walker.
    pub fn follow(&self) -> &FollowCamera {
        &self.follow
    }

    /// Which view the walk draws.
    pub fn view(&self) -> View {
        self.view
    }

    /// Draws `view` from now on.
    pub fn set_view(&mut self, view: View) {
        self.view = view;
        // History from another view would smear into this one's first frames.
        self.history = false;
    }

    /// Whether surfaces are drawn as facets.
    pub fn facets(&self) -> bool {
        self.facets
    }

    /// What the walker's own figure is doing, by how fast they went.
    fn walker_gait(&self) -> figures::Gait {
        if self.walker_speed >= look::FIGURE_RUNS_FROM {
            figures::Gait::Sprint
        } else if self.walker_speed >= look::FIGURE_WALKS_FROM {
            figures::Gait::Walk
        } else {
            figures::Gait::Idle
        }
    }

    /// The figures the last frame or capture drew, the walker's own among them where it's seen,
    /// and the joints' matrices each has.
    pub fn figures_drawn(&self) -> (usize, usize) {
        (self.figures.count(), self.figures.joints_per_figure())
    }

    /// Seconds into the walk's time: the figures' loop, the leaves and the motes go by it.
    pub fn elapsed(&self) -> f64 {
        self.elapsed
    }

    /// Whether the box of every copy the camera keeps is drawn.
    pub fn boxes(&self) -> bool {
        self.boxes
    }

    /// Draws the kept copies' boxes, or not, from now on.
    pub fn set_boxes(&mut self, boxes: bool) {
        self.boxes = boxes;
    }

    /// The view's safe area from now on: the readout stays inside it.
    pub fn set_insets(&mut self, insets: saya_run::Insets) {
        self.insets = insets;
    }

    /// What the readout said in the last frame or capture.
    pub fn readout(&self) -> String {
        self.readout.borrow().said().to_owned()
    }

    /// Where the readout's panel was in the last frame or capture (points: left, top, width,
    /// height).
    pub fn readout_panel(&self) -> [f32; 4] {
        self.readout.borrow().panel()
    }

    /// The boxes' lines drawn in the last frame or capture (none unless they're on).
    pub fn box_lines(&self) -> u32 {
        self.readout.borrow().box_lines()
    }

    /// Draws surfaces as facets, each triangle lit by its own face, or not, from now on.
    pub fn set_facets(&mut self, facets: bool) {
        self.facets = facets;
        self.history = false;
    }

    /// The camera the walk draws through now: the walker's eyes, the following camera, or a plan
    /// from above, centred on the walker.
    pub fn camera(&self) -> Camera {
        match self.view {
            View::FirstPerson => self.walker.camera(),
            View::Follow => self.follow.camera(),
            View::Above => {
                let below = self.walker.position();
                Camera::orthographic(
                    below + Vec3::Y * look::ABOVE_HEIGHT,
                    Vec3::NEG_Y,
                    look::ABOVE_SPAN,
                    look::NEAR,
                    look::ABOVE_HEIGHT + 10.0,
                )
            }
        }
    }

    /// The drawing's size in pixels.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Draws at `width` × `height` pixels, `pixel_ratio` of them a point, from now on.
    pub fn resize(&mut self, width: u32, height: u32, pixel_ratio: f32) {
        self.pixel_ratio = pixel_ratio.max(0.1);
        let size = (width.max(1), height.max(1));
        if size == self.size {
            return;
        }
        self.size = size;
        self.targets = self.targets_at(size);
        self.history = false;
        if let Some(screen) = &mut self.screen {
            screen.resize(&self.device, size);
        }
    }

    /// Draws one frame to the screen, `dt_sec` after the last: the walker steps as they're
    /// steered, then the scene is drawn. A frame the screen can't give now is skipped, not an
    /// error. Made without a screen, the walker steps and nothing is drawn: pictures are captures.
    pub fn frame(&mut self, dt_sec: f32) -> Result<(), WalkError> {
        // The frame's time, eased toward each new one so the readout reads steadily.
        if dt_sec.is_finite() && dt_sec > 0.0 {
            let ms = dt_sec * 1000.0;
            self.frame_ms = Some(self.frame_ms.map_or(ms, |before| {
                before + (ms - before) * look::FRAME_TIME_SMOOTHING
            }));
        }
        self.step(dt_sec);
        self.elapsed += f64::from(dt_sec.max(0.0));
        let Some(screen) = &self.screen else {
            return Ok(());
        };
        let Some(ScreenFrame { texture, view }) = screen
            .acquire(&self.device)
            .map_err(|e| WalkError::Screen(e.0))?
        else {
            return Ok(());
        };
        let format = screen.view_format();
        self.update_things(self.size);
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame"),
            });
        // A frame on screen is jittered for TRAA, and blends with the one before once there is one.
        self.jitter_frame = self.jitter_frame.wrapping_add(1);
        self.draw(
            &mut encoder,
            &self.targets,
            &view,
            format,
            self.size,
            true,
            self.history,
        );
        self.queue.submit([encoder.finish()]);
        self.queue.present(texture);
        self.frames += 1;
        self.history = true;
        Ok(())
    }

    /// A frame drawn into a texture of `width` × `height` and read back as RGBA, for tests and
    /// `--capture`. The future owns what it needs; natively, call [`Self::wait_for_gpu`] before
    /// awaiting it (a browser maps the buffer by itself).
    pub fn capture(
        &mut self,
        width: u32,
        height: u32,
    ) -> Result<impl Future<Output = Result<Image, CaptureError>> + 'static + use<>, WalkError>
    {
        let size = (width.max(1), height.max(1));
        self.update_things(size);
        let texture = capture_texture(&self.device, size.0, size.1);
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        // A capture is drawn alone, with no jitter and no history, into targets of its own.
        let targets = self.targets_at(size);
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("capture"),
            });
        self.draw(
            &mut encoder,
            &targets,
            &view,
            CAPTURE_FORMAT,
            size,
            false,
            false,
        );
        let readback = Readback::record(&self.device, &mut encoder, &texture)?;
        self.queue.submit([encoder.finish()]);
        Ok(readback.read())
    }

    /// Places the sun's cascades round the camera on a drawing `size` pixels big; keeps the
    /// things it may see, and those each cascade's map may hold; stands the walker's stand-in
    /// where they are, unless the camera is their eyes; and places the leaves round them.
    fn update_things(&mut self, size: (u32, u32)) {
        let aspect = size.0 as f32 / size.1.max(1) as f32;
        let camera = self.camera();
        let frustum = camera.frustum(aspect);
        self.cascades = cascades(
            &cascade_camera(&camera, aspect),
            Self::sun(),
            &look::CASCADES,
            look::SHADOW_MAP_SIZE,
        );
        let boxes: Vec<Frustum> = self
            .cascades
            .iter()
            .map(|cascade| Frustum::from_view_proj(cascade.view_proj))
            .collect();
        let at = self.walker.position();
        self.things
            .update(&self.device, &self.queue, &frustum, &boxes);
        // The figures walking the loop, and the walker's own where the camera isn't their eyes.
        let mut figures: Vec<figures::Figure> = (0..self.figure_count)
            .map(|i| figures::on_the_loop(i, self.figure_count, self.elapsed))
            .collect();
        if self.view != View::FirstPerson {
            figures.push(figures::Figure {
                at,
                // Facing +Z turned to the walker's own way, −Z at a turn of 0.
                facing: self.walker.yaw() + std::f32::consts::PI,
                gait: self.walker_gait(),
                time: self.walker_clip as f32,
            });
        }
        self.figures.update(&self.device, &self.queue, &figures);
        self.motes.update(&self.queue, self.elapsed);
        self.models
            .update(&self.device, &self.queue, &frustum, camera.eye, &boxes);
        self.leaves.update(
            &self.device,
            &self.queue,
            self.elapsed,
            Vec2::new(at.x, at.z),
        );
    }

    /// The copies of the models' parts the last frame or capture drew, and how many there are.
    pub fn models_seen(&self) -> (u32, usize) {
        (self.models.seen(), self.models.total())
    }

    /// The copies of things and of models' parts the sun's cascades drew into their maps last,
    /// all together.
    pub fn shadows_cast(&self) -> u32 {
        self.things.cast() + self.models.cast()
    }

    /// The sun's cascades as the last frame or capture placed them.
    pub fn cascades(&self) -> &[Cascade] {
        &self.cascades
    }

    /// The draws and the triangles the leaves took in the last frame or capture.
    pub fn leaves_drawn(&self) -> (u32, u64) {
        self.leaves_drawn.get()
    }

    /// The things about the floor the last frame or capture drew (those the camera may see),
    /// and how many there are in all.
    pub fn things_seen(&self) -> (u32, usize) {
        (self.things.seen(), self.things.total())
    }

    /// Natively, blocks until the GPU has finished everything submitted, so a capture's
    /// read-back lands. A browser does this by itself.
    pub fn wait_for_gpu(&self) {
        if let Err(error) = self.device.poll(wgpu::PollType::wait_indefinitely()) {
            tracing::warn!("waiting for the GPU failed: {error}");
        }
    }

    /// The view's width in points, as pointers are measured.
    pub fn view_width(&self) -> f32 {
        self.size.0 as f32 / self.pixel_ratio
    }

    /// What steers the walker, for the app to hand what its runner passes.
    pub fn input(&mut self) -> &mut Input {
        &mut self.input
    }

    /// Steps the walker `dt_sec` on: as far and as fast as what's held says, turned as it says.
    fn step(&mut self, dt_sec: f32) {
        let dt = if dt_sec.is_finite() {
            dt_sec.max(0.0)
        } else {
            0.0
        };
        let step = self.input.step(dt);
        // Turning turns the walker in every view; looking up or down tips the view drawn (the
        // walker's eyes, or the following camera round them).
        match self.view {
            View::Follow => {
                self.walker.turn(step.turn.x, 0.0);
                self.follow.turn(0.0, step.turn.y);
            }
            View::FirstPerson | View::Above => self.walker.turn(step.turn.x, step.turn.y),
        }
        let speed = if step.run {
            look::RUN_SPEED
        } else {
            look::WALK_SPEED
        };
        let before = self.walker.position();
        self.walker.walk(step.way, speed * dt);
        self.walker
            .set_position(within_bounds(self.walker.position()));
        // How fast they went, and their figure's clip played at a pace to match: the walk's at
        // the figures' own speed, faster as they go faster.
        if dt > 0.0 {
            self.walker_speed = self.walker.position().distance(before) / dt;
        }
        self.walker_clip += f64::from(dt * (self.walker_speed / look::FIGURE_SPEED).max(1.0));
        // The following camera stays behind the walker, easing after them.
        self.follow.turn(self.walker.yaw() - self.follow.yaw(), 0.0);
        self.follow.update(self.walker.position(), dt);
    }

    /// Whether the walk asks for the whole screen.
    pub fn wants_fullscreen(&self) -> bool {
        self.fullscreen
    }

    /// Asks for the whole screen, or stops asking.
    pub fn set_wants_fullscreen(&mut self, fullscreen: bool) {
        self.fullscreen = fullscreen;
    }

    /// Whether the mouse is held for looking now.
    pub fn mouse_held(&self) -> bool {
        self.locked
    }

    /// The runner took the mouse's hold, or lost it.
    pub fn set_mouse_held(&mut self, held: bool) {
        self.locked = held;
    }

    /// Where world point `point` falls on the drawing, in pixels from its top left.
    pub fn to_pixels(&self, point: Vec3, size: (u32, u32)) -> Vec2 {
        self.camera()
            .to_screen(point, Vec2::new(size.0 as f32, size.1 as f32))
    }

    /// The direction toward the sun, unit length.
    pub fn sun() -> Vec3 {
        Vec3::from(look::SUN_TOWARD).normalize()
    }

    /// Whether the post-processing runs.
    pub fn post_processing(&self) -> bool {
        self.post.is_some()
    }

    /// How the walk smooths the edges of what it draws.
    pub fn antialias(&self) -> Antialias {
        self.antialias
    }

    /// The scene's targets and the post-processing's for a drawing of `size`.
    fn targets_at(&self, size: (u32, u32)) -> Targets {
        Targets::new(
            &self.device,
            &self.queue,
            self.post.as_ref(),
            post_settings(self.antialias),
            self.depth_resolve.as_ref(),
            size,
        )
    }

    /// Records one frame into `target` (`format`, `size` pixels): the sun's shadow map, the
    /// backdrop and the scene into `targets`' HDR light, the post-processing (`jitter`: drawn a
    /// sub-pixel off for TRAA; `history`: last frame's can be blended), then the output pass.
    #[allow(clippy::too_many_arguments)]
    fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        targets: &Targets,
        target: &wgpu::TextureView,
        format: wgpu::TextureFormat,
        size: (u32, u32),
        jitter: bool,
        history: bool,
    ) {
        let aspect = size.0 as f32 / size.1.max(1) as f32;
        let camera = self.camera();
        // TRAA draws each frame a sub-pixel off, from saya-post's sequence.
        let traa = self.post.is_some() && self.antialias == Antialias::Traa;
        let offset = if traa && jitter {
            saya_post::post::jitter(self.jitter_frame)
        } else {
            [0.0, 0.0]
        };
        let projection = Mat4::from_cols_array_2d(&jittered(
            camera.projection(aspect).to_cols_array_2d(),
            offset,
            size,
        ));
        let view_proj = projection * camera.view();
        let sun = Self::sun();
        let eye = camera.eye;
        let [lamp_x, lamp_z] = look::LAMP_AT;
        let [outer, inner] = look::LAMP_CONE_DEG.map(f32::to_radians);
        let [r, g, b] = look::LAMP_COLOR;
        let block = FrameBlock {
            view_proj: view_proj.to_cols_array_2d(),
            inverse_view_proj: view_proj.inverse().to_cols_array_2d(),
            eye: [eye.x, eye.y, eye.z, if self.facets { 1.0 } else { 0.0 }],
            forward: four(camera.forward.into()),
            sun: [sun.x, sun.y, sun.z, look::SUN_RADIUS.cos()],
            sun_color: four(look::SUN_COLOR),
            sun_disc: four(look::SUN_RADIANCE),
            sky: [look::SKY_LIGHT, self.sky.levels() as f32, 0.0, 0.0],
            // The plan from above is a map, seen through no air: no fog.
            fog: [
                if self.view == View::Above {
                    0.0
                } else {
                    look::FOG_DENSITY
                },
                look::FOG_FALLOFF,
                0.0,
                0.0,
            ],
            fog_color: four(look::FOG_COLOR),
            lamp_place: [lamp_x, look::LAMP_HEIGHT, lamp_z, look::LAMP_REACH],
            lamp_aim: [0.0, -1.0, 0.0, outer.cos()],
            lamp_color: [r, g, b, inner.cos()],
            cascades: CascadeBlock::new(
                &self.cascades,
                &look::CASCADES,
                look::SHADOW_FILTER_TEXELS,
                self.shadows.size(),
            ),
        };
        self.queue
            .write_buffer(&self.frame_buffer, 0, bytemuck::bytes_of(&block));

        // Every draw the frame makes, for the readout.
        let mut draws = 0;

        // The sun's cascades, a map each: everything its box holds that casts, depth only.
        for (layer, cascade) in self.cascades.iter().enumerate() {
            self.shadows.set_view(&self.queue, layer, cascade.view_proj);
            let mut pass = self.shadows.begin_pass(encoder, layer, None);
            pass.set_pipeline(&self.shadow_pipeline);
            pass.set_vertex_buffer(0, self.vertices.slice(..));
            pass.draw(0..self.vertex_count, 0..1);
            draws += 1;
            draws += self.things.draw_shadows(&mut pass, layer);
            draws += self.models.draw_shadows(&mut pass, layer);
            draws += self.figures.draw_shadows(&mut pass);
        }

        // The sky behind, then the scene, lit by the sun and the sky, into the HDR light.
        {
            // Multisampled or not, as the scene's targets were made: with MSAA its light is
            // resolved as the pass ends.
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene"),
                color_attachments: &[Some(
                    targets
                        .scene
                        .color_attachment(wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)),
                )],
                depth_stencil_attachment: Some(
                    targets.scene.depth_attachment(wgpu::LoadOp::Clear(1.0)),
                ),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.frame_group, &[]);
            pass.set_pipeline(&self.backdrop_pipeline);
            pass.draw(0..3, 0..1);
            pass.set_pipeline(&self.scene_pipeline);
            pass.set_vertex_buffer(0, self.vertices.slice(..));
            pass.draw(0..self.vertex_count, 0..1);
            draws += 2;
            // The things about the floor the camera may see, each kind in one call, Kenney's
            // models part by part, then the ground under them all and the sign.
            draws += self.things.draw(&mut pass);
            draws += self.models.draw_opaque(&mut pass, &self.material_pipelines);
            // The figures, skinned, each mesh of theirs in one call.
            draws += self.figures.draw(&mut pass);
            draws += self.pictures.draw(&mut pass, &self.material_pipelines);
            // The far boulders' cards, then the motes over everything, glowing.
            draws += self.cards.draw(&mut pass);
            // The leaves, every one in one call, cut out of their picture.
            let leaves = self.leaves.draw(&mut pass, &self.material_pipelines);
            self.leaves_drawn.set(leaves);
            draws += leaves.0;
            // What's see-through (the fountain's water), over everything opaque, furthest first.
            draws += self
                .models
                .draw_blended(&mut pass, &self.material_pipelines);
            draws += self.motes.draw(&mut pass);
        }

        // With MSAA, the depth resolved for what reads it: the occlusion.
        targets.scene.resolve_depth(encoder);

        // Occlusion, bloom, TRAA and depth of field, when they run.
        let mut finished = targets.scene.color();
        if let (Some(post), Some(frame)) = (&self.post, &targets.post) {
            post.run(
                encoder,
                &self.queue,
                frame,
                &PostCamera {
                    projection: projection.to_cols_array_2d(),
                    inverse_projection: projection.inverse().to_cols_array_2d(),
                    inverse_view_projection: view_proj.inverse().to_cols_array_2d(),
                    view_projection: camera.view_proj(aspect).to_cols_array_2d(),
                    history,
                },
                &|| None,
            );
            finished = frame.output();
        }

        // AgX onto the screen or the capture.
        self.output.draw(
            encoder,
            finished,
            target,
            format,
            size,
            look::EXPOSURE,
            None,
            None,
        );

        // Over the finished frame, neither tone mapped nor bloomed: the boxes of what the camera
        // keeps (B), through the camera's own view (not TRAA's jittered one), and the readout.
        let mut boxes = LineList::new();
        if self.boxes {
            self.things.boxes(&mut boxes, look::BOX_COLOR);
            self.models.boxes(&mut boxes, look::BOX_COLOR);
        }
        let mut readout = self.readout.borrow_mut();
        readout.update(
            &self.device,
            &self.queue,
            &readout::said(self.frame_ms, draws),
            size,
            self.pixel_ratio,
            self.insets,
            &boxes,
            camera.view_proj(aspect),
        );
        readout.draw(encoder, target, format);
    }
}

/// Every model file the walk reads: what's planted, the town's pieces, then the lamp, each once.
pub fn model_files() -> Vec<&'static str> {
    let mut files: Vec<&'static str> = Vec::new();
    let named = look::PLANTINGS
        .iter()
        .map(|p| p.file)
        .chain(look::TOWN.iter().map(|p| p.file))
        .chain([look::LAMP_FILE]);
    for file in named {
        if !files.contains(&file) {
            files.push(file);
        }
    }
    files
}

/// Where every copy of a model stands: the plantings, each scaled to its height, the town's
/// pieces, and the lamp.
fn yard_copies(models: &models::Models) -> Vec<(usize, Mat4, [f32; 4])> {
    let index = |file: &str| {
        models
            .index_of(file)
            .expect("every file the yard names is read")
    };
    let mut copies: Vec<(usize, Mat4, [f32; 4])> = things::scatter()
        .planted
        .iter()
        .map(|planted| {
            let model = index(look::PLANTINGS[planted.planting].file);
            let scale = planted.height / models.model(model).height().max(1e-3);
            let place = Mat4::from_translation(Vec3::new(planted.at.x, 0.0, planted.at.y))
                * Mat4::from_rotation_y(planted.turn)
                * Mat4::from_scale(Vec3::splat(scale));
            (model, place, [1.0; 4])
        })
        .collect();
    copies.extend(
        look::TOWN
            .iter()
            .map(|piece| (index(piece.file), things::town_place(piece), [1.0; 4])),
    );
    // The lamp: the lantern scaled to stand as tall as the look says, its foot on the floor.
    let lamp = index(look::LAMP_FILE);
    let lantern = models.model(lamp);
    let scale = look::LAMP_STANDS / lantern.height().max(1e-3);
    let [x, z] = look::LAMP_AT;
    copies.push((
        lamp,
        Mat4::from_translation(Vec3::new(x, -lantern.floor() * scale, z))
            * Mat4::from_scale(Vec3::splat(scale)),
        [1.0; 4],
    ));
    copies
}

/// The camera's view as the sun's cascades cut it into rings: a perspective camera as it is; the
/// plan from above (orthographic, which a ring of distance doesn't fit) as a narrow perspective
/// from its eye, as wide at the ground below as the plan's drawing is tall.
fn cascade_camera(camera: &Camera, aspect: f32) -> CascadeCamera {
    let field_of_view_deg = match camera.projection {
        Projection::Perspective { field_of_view_deg } => field_of_view_deg,
        Projection::Orthographic { height } => {
            let below = camera.eye.y.max(1.0);
            (2.0 * (height / 2.0 / below).atan()).to_degrees()
        }
    };
    CascadeCamera {
        eye: camera.eye,
        forward: camera.forward,
        up: camera.up,
        field_of_view_deg,
        aspect,
        near: camera.near,
    }
}

/// `position` kept on the floor and inside its bounds: the walker can't walk off its edge.
fn within_bounds(position: Vec3) -> Vec3 {
    Vec3::new(
        position.x.clamp(-look::BOUNDS, look::BOUNDS),
        0.0,
        position.z.clamp(-look::BOUNDS, look::BOUNDS),
    )
}

/// The post-processing the walk asks for (`look::POST`), TRAA only where it smooths the edges.
fn post_settings(antialias: Antialias) -> PostSettings {
    PostSettings {
        traa: antialias == Antialias::Traa,
        ..look::POST
    }
}

/// The vector with a fourth component of 0.
fn four(v: [f32; 3]) -> [f32; 4] {
    [v[0], v[1], v[2], 0.0]
}

/// The backdrop's pipeline: the sky over the whole screen, drawn first, behind everything (it
/// writes no depth and tests none).
fn backdrop_pipeline(
    device: &wgpu::Device,
    frame_layout: &wgpu::BindGroupLayout,
    samples: u32,
) -> wgpu::RenderPipeline {
    let module = shader(device, "backdrop", shaders::SCENE);
    PipelineBuilder::new("backdrop", &module)
        .groups(&[frame_layout])
        .vertex("backdrop_vs", &[])
        .fragment("backdrop_fs", &[HDR_FORMAT.into()])
        .depth(DEPTH_FORMAT, false, wgpu::CompareFunction::Always)
        .samples(samples)
        .build(device)
}

/// The scene pass's pipeline: lit and shadowed, into the HDR target, depth-tested, at `samples` a
/// pixel.
fn scene_pipeline(
    device: &wgpu::Device,
    frame_layout: &wgpu::BindGroupLayout,
    samples: u32,
) -> wgpu::RenderPipeline {
    let module = shader(device, "scene", shaders::SCENE);
    PipelineBuilder::new("scene", &module)
        .groups(&[frame_layout])
        .vertex("vs", &[scene::Vertex::layout()])
        .fragment("fs", &[HDR_FORMAT.into()])
        .cull(wgpu::Face::Back)
        .depth(DEPTH_FORMAT, true, wgpu::CompareFunction::Less)
        .samples(samples)
        .build(device)
}

/// The shadow pass's pipeline: positions only, into the light's map. Nothing is culled, as three
/// draws a front-sided material's back faces into a shadow map, so a surface turned away from
/// the light still casts.
fn shadow_pipeline(
    device: &wgpu::Device,
    shadow_layout: &wgpu::BindGroupLayout,
) -> wgpu::RenderPipeline {
    let module = shader(device, "shadow", shaders::SHADOW);
    PipelineBuilder::new("shadow", &module)
        .groups(&[shadow_layout])
        .vertex("vs", &[scene::Vertex::position_layout()])
        .depth(DEPTH_FORMAT, true, wgpu::CompareFunction::Less)
        .build(device)
}
