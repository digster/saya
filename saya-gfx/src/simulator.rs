//! The iOS simulator's Metal and wgpu 31 (built only for the simulator, `target_abi = "sim"`).
//!
//! wgpu 31.0.1's Metal backend, opening a device, runs a probe: it makes an indirect command
//! buffer and draws through it, to learn whether multi-draws may be lowered to one. It skips the
//! probe on virtual GPUs, but not in the iOS simulator, whose Metal device (`MTLSimDevice`)
//! doesn't return nil from `newIndirectCommandBufferWithDescriptor:maxCommandCount:options:` but
//! aborts the process ("not supported in the simulator"). So no app, test or check could start a
//! device there: every step of `pnpm check:ios` failed from the move to wgpu 31 on.
//!
//! wgpu has fixed it (gfx-rs/wgpu#11209, "don't create ICBs in Simulator": the probe is skipped
//! under `target_abi = "sim"`), on its trunk after 31.0.1, and not released. Until saya takes a
//! wgpu with the fix, [`refuse_indirect_command_buffers`] gives the simulator's device a method
//! that answers that call with nil, as a device that can't make one should: the probe then says
//! no, as it would on a GPU that failed it, and wgpu keeps its per-draw loop for multi-draws,
//! the path the fix takes. Nothing saya draws uses indirect command buffers. It touches only the
//! simulator, whose builds never ship, and only that one method. When wgpu is upgraded past the
//! fix, delete this file and its call (`docs/upgrading-wgpu.md` says so).
//!
//! The device's class is taken from a device, never looked up by its name: the simulator's Metal
//! driver, which holds it, is loaded only when the first device is made. An app has made one
//! before saya runs (UIKit draws with Metal), but a bare program run in the simulator
//! (`xcrun simctl spawn`, as `pnpm check:ios` runs the tests and `--check`) hasn't, and the first
//! version of this looked the class up by name, found nothing there, and let the abort through.

use std::ffi::{c_char, c_void};
use std::sync::Once;

// The Objective-C runtime, which every Apple platform links.
#[link(name = "objc")]
unsafe extern "C" {
    fn object_getClass(object: *mut c_void) -> *mut c_void;
    fn objc_release(object: *mut c_void);
    fn class_getName(class: *mut c_void) -> *const c_char;
    fn sel_registerName(name: *const c_char) -> *mut c_void;
    fn class_getInstanceMethod(class: *mut c_void, selector: *mut c_void) -> *mut c_void;
    fn method_setImplementation(
        method: *mut c_void,
        implementation: *const c_void,
    ) -> *const c_void;
}

// Metal, which wgpu links already: the system's default device, as wgpu makes it on iOS.
#[link(name = "Metal", kind = "framework")]
unsafe extern "C" {
    fn MTLCreateSystemDefaultDevice() -> *mut c_void;
}

/// `-[MTLSimDevice newIndirectCommandBufferWithDescriptor:maxCommandCount:options:]` as it is
/// here: no buffer. A `new…` method's caller owns what it returns, and owns nothing of nil.
extern "C" fn no_indirect_command_buffer(
    _device: *mut c_void,
    _selector: *mut c_void,
    _descriptor: *mut c_void,
    _max_command_count: usize,
    _options: usize,
) -> *mut c_void {
    std::ptr::null_mut()
}

/// Makes the simulator's Metal device answer a request for an indirect command buffer with nil
/// instead of aborting, once, before the first device is opened: on the class of the system's
/// default device, made here (which loads the simulator's driver) and let go. Says so where there
/// is no device, or no such method on it (a simulator that has learned to say no).
pub(crate) fn refuse_indirect_command_buffers() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // SAFETY: Metal's and the runtime's own calls, each result checked before it's used. The
        // device is made with a +1 count (a create call), which `objc_release` gives back. The
        // new implementation has the method's signature (self, _cmd, an object, two machine
        // words) and returns an object, nil.
        let patched = unsafe {
            let device = MTLCreateSystemDefaultDevice();
            if device.is_null() {
                tracing::warn!(target: "saya:gpu", "the simulator offered no Metal device");
                return;
            }
            let class = object_getClass(device);
            let selector = sel_registerName(
                c"newIndirectCommandBufferWithDescriptor:maxCommandCount:options:".as_ptr(),
            );
            let method = class_getInstanceMethod(class, selector);
            let name = std::ffi::CStr::from_ptr(class_getName(class))
                .to_string_lossy()
                .into_owned();
            if !method.is_null() {
                method_setImplementation(method, no_indirect_command_buffer as *const c_void);
            }
            objc_release(device);
            (name, !method.is_null())
        };
        match patched {
            (name, true) => tracing::debug!(
                target: "saya:gpu",
                "{name} answers indirect command buffers with nil (wgpu#11209)"
            ),
            (name, false) => tracing::warn!(
                target: "saya:gpu",
                "{name} has no newIndirectCommandBufferWithDescriptor: to keep from aborting"
            ),
        }
    });
}
