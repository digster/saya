//! The GPU: an adapter, and a device asked for what a renderer needs (graphics library plan,
//! checkpoint 1; moved here from Rubirium's renderer).
//!
//! A renderer states the limits its shaders need and the features it would use where the adapter
//! has them (timestamps for a GPU timer, say). [`Gpu::request`] takes the high-performance
//! adapter that can draw to the surface (if there is one) and asks it for a device with exactly
//! those limits and whichever of those features it offers, so asking can't fail for a feature
//! the adapter lacks.
//!
//! **Limits.** Ask for WebGPU's defaults ([`wgpu::Limits::default`]), changed only where the
//! shaders need it. Every adapter offers the defaults, so a device can always be had, with one
//! known exception a renderer must state itself: the iOS simulator's Metal passes 15 values
//! between shader stages where WebGPU's default is 16, so a renderer that wants to start there
//! asks for no more than its shaders use (`max_inter_stage_shader_variables`).
//!
//! **The iOS simulator.** wgpu 31.0.1 aborts there opening a device (a probe its fix, wgpu#11209,
//! skips, unreleased); built for the simulator, [`Gpu::request`] first makes the call it aborts on
//! answer nil (`simulator.rs`), so a device can be had there too.
//!
//! **The instance stays the caller's.** In a browser, dropping the [`wgpu::Instance`] aborts
//! every GPU callback still pending (a capture's read-back fails), so whoever draws keeps the
//! instance for as long as the device lives. This module only borrows it.

use std::sync::Arc;

/// What a renderer asks of the GPU.
#[derive(Clone, Debug)]
pub struct GpuRequest<'a> {
    /// The device's label, which the GPU's own error messages name.
    pub label: &'a str,
    /// The limits the device must have: WebGPU's defaults, changed where the shaders need it.
    pub limits: wgpu::Limits,
    /// Features the renderer uses where the adapter has them, and does without where it doesn't.
    pub optional_features: wgpu::Features,
}

impl Default for GpuRequest<'_> {
    fn default() -> Self {
        Self {
            label: "saya",
            limits: wgpu::Limits::default(),
            optional_features: wgpu::Features::empty(),
        }
    }
}

/// Why there's no GPU to draw with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GpuError {
    /// No adapter: the browser has no WebGPU, or the machine no supported GPU.
    NoAdapter(String),
    /// The adapter refused a device with what was asked.
    NoDevice(String),
}

impl std::fmt::Display for GpuError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoAdapter(why) => write!(f, "no GPU adapter: {why}"),
            Self::NoDevice(why) => write!(f, "the GPU refused a device: {why}"),
        }
    }
}

impl std::error::Error for GpuError {}

/// An adapter and the device and queue asked of it.
#[derive(Debug)]
pub struct Gpu {
    /// The adapter, which a [`crate::screen::Screen`] reads the surface's formats from. Drop it
    /// once the screen is made; the device lives on without it.
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    /// What the adapter is (its backend and name), for a renderer's report.
    pub info: wgpu::AdapterInfo,
}

impl Gpu {
    /// The high-performance adapter that can draw to `surface` (any adapter, with none), and a
    /// device with `request`'s limits and whichever of its optional features the adapter has.
    ///
    /// The device logs what it can't do (a pipeline or pass the GPU refuses) as an error under
    /// the target `saya:gpu`, where otherwise it would only reach the browser's console. A
    /// renderer that logs elsewhere sets its own handler afterwards
    /// ([`wgpu::Device::on_uncaptured_error`] replaces this one).
    pub async fn request(
        instance: &wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
        request: &GpuRequest<'_>,
    ) -> Result<Self, GpuError> {
        // Before any device is opened: the simulator's Metal aborts on what wgpu 31.0.1 probes.
        #[cfg(all(target_vendor = "apple", target_abi = "sim"))]
        crate::simulator::refuse_indirect_command_buffers();
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: surface,
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            })
            .await
            .map_err(|e| GpuError::NoAdapter(e.to_string()))?;
        let info = adapter.get_info();
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some(request.label),
                required_features: adapter.features() & request.optional_features,
                required_limits: request.limits.clone(),
                ..wgpu::DeviceDescriptor::default()
            })
            .await
            .map_err(|e| GpuError::NoDevice(e.to_string()))?;
        device.on_uncaptured_error(Arc::new(|error: wgpu::Error| {
            tracing::error!(target: "saya:gpu", "{error}");
        }));
        Ok(Self {
            adapter,
            device,
            queue,
            info,
        })
    }
}
