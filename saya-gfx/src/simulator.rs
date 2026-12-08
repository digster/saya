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

use std::ffi::{c_char, c_void};
use std::sync::Once;

// The Objective-C runtime, which every Apple platform links.
#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> *mut c_void;
    fn sel_registerName(name: *const c_char) -> *mut c_void;
    fn class_getInstanceMethod(class: *mut c_void, selector: *mut c_void) -> *mut c_void;
    fn method_setImplementation(
        method: *mut c_void,
        implementation: *const c_void,
    ) -> *const c_void;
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
/// instead of aborting, once, before the first device is opened. Does nothing where the class or
/// the method isn't there (another simulator, or one that has learned to say no).
pub(crate) fn refuse_indirect_command_buffers() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // SAFETY: the runtime's own lookups, each result checked before it's used; the new
        // implementation has the method's signature (self, _cmd, an object, two machine words)
        // and returns an object, nil.
        unsafe {
            let class = objc_getClass(c"MTLSimDevice".as_ptr());
            if class.is_null() {
                return;
            }
            let selector = sel_registerName(
                c"newIndirectCommandBufferWithDescriptor:maxCommandCount:options:".as_ptr(),
            );
            let method = class_getInstanceMethod(class, selector);
            if method.is_null() {
                return;
            }
            method_setImplementation(method, no_indirect_command_buffer as *const c_void);
        }
        tracing::debug!(
            target: "saya:gpu",
            "the simulator's Metal device answers indirect command buffers with nil (wgpu#11209)"
        );
    });
}
