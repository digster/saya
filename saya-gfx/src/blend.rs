//! Blend presets for what's drawn over a scene (moved from Rubirium's renderer, graphics library
//! plan, checkpoint 5). The colour blends as three.js's materials do; the alpha channel is free
//! for a mask the frame's post-processing reads (Rubirium's: the glow that blooms), and each
//! preset says what it does to it:
//!
//! - an opaque or depth-writing surface writes its mask (0 for most) with no blend at all, or,
//!   see-through, with [`OVER_CLEARING`] (it hides any mask behind it, as it writes depth);
//! - an overlay that doesn't add to the mask ([`OVER`], [`ADD`]) leaves it as it is;
//! - an additive overlay that does adds its coverage ([`ADD_GLOWING`]);
//! - normal blending of the alpha too is wgpu's own [`wgpu::BlendState::ALPHA_BLENDING`].

/// Alpha left as it is.
const KEEP: wgpu::BlendComponent = wgpu::BlendComponent {
    src_factor: wgpu::BlendFactor::Zero,
    dst_factor: wgpu::BlendFactor::One,
    operation: wgpu::BlendOperation::Add,
};

/// Alpha written as 0.
const CLEAR: wgpu::BlendComponent = wgpu::BlendComponent {
    src_factor: wgpu::BlendFactor::Zero,
    dst_factor: wgpu::BlendFactor::Zero,
    operation: wgpu::BlendOperation::Add,
};

/// Alpha added.
const ADDED: wgpu::BlendComponent = wgpu::BlendComponent {
    src_factor: wgpu::BlendFactor::One,
    dst_factor: wgpu::BlendFactor::One,
    operation: wgpu::BlendOperation::Add,
};

/// three's normal blending (not premultiplied) for colour.
const NORMAL: wgpu::BlendComponent = wgpu::BlendComponent {
    src_factor: wgpu::BlendFactor::SrcAlpha,
    dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
    operation: wgpu::BlendOperation::Add,
};

/// Light added to what's there, whatever the alpha.
const PLUS: wgpu::BlendComponent = wgpu::BlendComponent {
    src_factor: wgpu::BlendFactor::One,
    dst_factor: wgpu::BlendFactor::One,
    operation: wgpu::BlendOperation::Add,
};

/// An overlay over what's behind it (puffs, cards, drops, haze): normal blending by its alpha,
/// the mask kept.
pub const OVER: wgpu::BlendState = wgpu::BlendState {
    color: NORMAL,
    alpha: KEEP,
};

/// A see-through surface that writes depth (water): normal blending by its alpha, and no mask
/// left behind it.
pub const OVER_CLEARING: wgpu::BlendState = wgpu::BlendState {
    color: NORMAL,
    alpha: CLEAR,
};

/// Light added (stars, a sun's glow), the mask kept.
pub const ADD: wgpu::BlendState = wgpu::BlendState {
    color: PLUS,
    alpha: KEEP,
};

/// Light added, and its alpha added to the mask (a sun's disc that blooms where it covers).
pub const ADD_GLOWING: wgpu::BlendState = wgpu::BlendState {
    color: PLUS,
    alpha: ADDED,
};
