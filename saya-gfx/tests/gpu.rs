//! Asking for a device (graphics library plan, checkpoint 1): the limits asked for are the ones
//! the device has, and an optional feature the adapter lacks is left out rather than refused.
//! Runs where the machine has an adapter (a Mac, or Linux's lavapipe on Vulkan); elsewhere it
//! says so and passes.

use saya_gfx::gpu::{Gpu, GpuRequest};

fn instance() -> wgpu::Instance {
    wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle())
}

#[test]
fn the_device_has_the_limits_asked_for_and_only_features_the_adapter_has() {
    let instance = instance();
    let wanted = wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::SHADER_F64;
    let request = GpuRequest {
        label: "gpu test",
        // A limit below WebGPU's default, as Rubirium asks for the iOS simulator's sake.
        limits: wgpu::Limits {
            max_inter_stage_shader_variables: 13,
            ..wgpu::Limits::default()
        },
        optional_features: wanted,
    };
    let gpu = match pollster::block_on(Gpu::request(&instance, None, &request)) {
        Ok(gpu) => gpu,
        Err(error) => {
            eprintln!("no GPU here ({error}): the device request isn't tested");
            return;
        }
    };
    assert_eq!(gpu.device.limits().max_inter_stage_shader_variables, 13);
    let has = gpu.adapter.features();
    assert_eq!(
        gpu.device.features() & wanted,
        has & wanted,
        "each optional feature is on exactly where the adapter has it"
    );
    assert!(!gpu.info.name.is_empty(), "the adapter names itself");
}

#[test]
fn a_device_no_adapter_offers_is_an_error_not_a_panic() {
    let instance = instance();
    let request = GpuRequest {
        limits: wgpu::Limits {
            // Far past anything a GPU offers.
            max_texture_dimension_2d: u32::MAX,
            ..wgpu::Limits::default()
        },
        ..GpuRequest::default()
    };
    match pollster::block_on(Gpu::request(&instance, None, &request)) {
        Err(saya_gfx::gpu::GpuError::NoDevice(why)) => assert!(!why.is_empty()),
        Err(saya_gfx::gpu::GpuError::NoAdapter(_)) => {
            eprintln!("no GPU here: the refused device isn't tested");
        }
        Ok(_) => panic!("a device past every adapter's limits was handed out"),
    }
}
