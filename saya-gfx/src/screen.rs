//! The screen: a surface configured for a device, resized, and a frame taken from it (graphics
//! library plan, checkpoint 1; moved here from Rubirium's renderer).
//!
//! A host makes the surface from whatever it draws on (a canvas, a window, a Metal layer) with
//! the same [`wgpu::Instance`] the device came from, and hands it over. [`Screen`] configures it
//! the same way everywhere:
//!
//! - **Its format** is the surface's first, its view's the same with sRGB encoding, so shaders
//!   write linear light and the hardware encodes it. A browser's canvas is plain `bgra8unorm`,
//!   which can't be configured as sRGB, so the view format is what makes the encoding happen.
//! - **Frames in sync with the display** (`AutoVsync`), at most two queued.
//! - **A frame the surface can't give is skipped, not an error** ([`Screen::acquire`]): a
//!   surface out of date or lost (resized under the renderer, the app back from the background)
//!   is configured again and the next frame draws; one that timed out or is covered draws
//!   nothing.

/// A surface, and how it's configured.
#[derive(Debug)]
pub struct Screen {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    /// The format the renderer draws in: the surface's own with sRGB encoding.
    view_format: wgpu::TextureFormat,
}

/// Why the screen couldn't give a frame and drawing should stop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScreenError(pub String);

impl std::fmt::Display for ScreenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the screen: {}", self.0)
    }
}

impl std::error::Error for ScreenError {}

/// A frame from the screen to draw into: its texture, to present once drawn, and a view of it in
/// the screen's view format.
#[derive(Debug)]
pub struct ScreenFrame {
    pub texture: wgpu::SurfaceTexture,
    pub view: wgpu::TextureView,
}

impl Screen {
    /// `surface` configured for `device` at `size` pixels (each at least 1), with the formats and
    /// modes `adapter` offers it.
    pub fn new(
        surface: wgpu::Surface<'static>,
        adapter: &wgpu::Adapter,
        device: &wgpu::Device,
        size: (u32, u32),
    ) -> Self {
        let size = (size.0.max(1), size.1.max(1));
        let capabilities = surface.get_capabilities(adapter);
        let format = capabilities
            .formats
            .first()
            .copied()
            .unwrap_or(wgpu::TextureFormat::Bgra8Unorm);
        let view_format = format.add_srgb_suffix();
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.0,
            height: size.1,
            present_mode: wgpu::PresentMode::AutoVsync,
            desired_maximum_frame_latency: 2,
            alpha_mode: capabilities
                .alpha_modes
                .first()
                .copied()
                .unwrap_or(wgpu::CompositeAlphaMode::Auto),
            view_formats: if view_format == format {
                vec![]
            } else {
                vec![view_format]
            },
            ..surface
                .get_default_config(adapter, size.0, size.1)
                .unwrap_or_else(|| default_config(format, size))
        };
        surface.configure(device, &config);
        Self {
            surface,
            config,
            view_format,
        }
    }

    /// The format to draw in: the surface's own, sRGB-encoded.
    pub fn view_format(&self) -> wgpu::TextureFormat {
        self.view_format
    }

    /// The surface's size in pixels.
    pub fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    /// Configures the surface again at `size` pixels (each at least 1).
    pub fn resize(&mut self, device: &wgpu::Device, size: (u32, u32)) {
        self.config.width = size.0.max(1);
        self.config.height = size.1.max(1);
        self.surface.configure(device, &self.config);
    }

    /// The next frame to draw into, or `None` when the surface can't give one now: it was out of
    /// date or lost (configured again here, so the next frame draws), timed out, or is covered.
    /// A surface that suboptimally fits is configured again and its frame still drawn. Only a
    /// validation error stops drawing.
    ///
    /// Natively this blocks until the display frees a frame when two are already queued, which a
    /// host timing its frames should tell apart from its own work.
    pub fn acquire(&self, device: &wgpu::Device) -> Result<Option<ScreenFrame>, ScreenError> {
        let texture = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture) => texture,
            wgpu::CurrentSurfaceTexture::Suboptimal(texture) => {
                self.surface.configure(device, &self.config);
                texture
            }
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(device, &self.config);
                return Ok(None);
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                return Ok(None);
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                return Err(ScreenError("validation error".into()));
            }
        };
        let view = texture.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(self.view_format),
            ..wgpu::TextureViewDescriptor::default()
        });
        Ok(Some(ScreenFrame { texture, view }))
    }
}

/// A surface configuration for `format` at `size`, where the surface offers no default.
fn default_config(format: wgpu::TextureFormat, size: (u32, u32)) -> wgpu::SurfaceConfiguration {
    wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format,
        width: size.0,
        height: size.1,
        present_mode: wgpu::PresentMode::AutoVsync,
        desired_maximum_frame_latency: 2,
        alpha_mode: wgpu::CompositeAlphaMode::Auto,
        view_formats: vec![],
        color_space: Default::default(),
    }
}
