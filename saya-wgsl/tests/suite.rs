//! saya's shader suite for tests (graphics library plan, checkpoint 7): a crate's shaders checked
//! together, a Rust block against its WGSL twin found by its own name, the inter-stage count, and
//! fingerprints.

use std::sync::atomic::{AtomicUsize, Ordering};

use saya_wgsl::assert_same_layout;
use saya_wgsl::check::{ShaderSuite, find_struct, validate};
use saya_wgsl::join::{Library, join_with};

/// A block a shader imports from a library, so joining writes its name mangled.
const BLOCKS: Library = Library {
    root: "blocks",
    modules: &[(
        "frame",
        "struct Frame { view_proj: mat4x4f, light: vec4f, scale: f32 }",
    )],
};

/// A vertex and a fragment stage passing two values between them, reading `Frame`.
const SHADER: &str = "import package::blocks::frame::Frame;\n\
    @group(0) @binding(0) var<uniform> frame: Frame;\n\
    struct Out { @builtin(position) clip: vec4f, @location(0) a: vec3f, @location(1) b: f32 }\n\
    @vertex fn vs(@location(0) p: vec3f) -> Out {\n\
      var out: Out;\n\
      out.clip = frame.view_proj * vec4f(p * frame.scale, 1.0);\n\
      out.a = p; out.b = frame.light.w;\n\
      return out;\n\
    }\n\
    @fragment fn fs(in: Out) -> @location(0) vec4f { return vec4f(in.a, in.b); }\n";

/// The shader joined, in a scratch folder of its own: the tests run on threads of one process, so
/// a folder named for the process alone would be shared, and one test's write or clean-up could cut
/// another's shader short.
fn joined() -> String {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let call = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("saya-suite-{}-{call}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("mkdir");
    std::fs::write(dir.join("lit.wesl"), SHADER).expect("write");
    let text = join_with(&dir, "lit", &[], &[BLOCKS]).expect("joins");
    let _ = std::fs::remove_dir_all(&dir);
    text
}

/// Rust's twin of `Frame`, as a renderer writes it.
#[repr(C)]
#[allow(dead_code)]
struct FrameBlock {
    view_proj: [[f32; 4]; 4],
    light: [f32; 4],
    scale: f32,
    _pad: [f32; 3],
}

/// The same block with a field out of place.
#[repr(C)]
#[allow(dead_code)]
struct Wrong {
    light: [f32; 4],
    view_proj: [[f32; 4]; 4],
    scale: f32,
    _pad: [f32; 3],
}

/// The tests run on threads of one process, so their scratch folders must be their own: when the
/// folder was named for the process alone, one test's write or clean-up could cut short another's
/// shader, which then joined without `Frame` ("no struct Frame in the shader", now and then).
#[test]
fn joins_on_many_threads_at_once_each_see_their_own_shader() {
    let threads: Vec<_> = (0..8)
        .map(|_| std::thread::spawn(|| (0..25).all(|_| joined().contains("_Frame"))))
        .collect();
    for thread in threads {
        assert!(
            thread.join().expect("a thread"),
            "a join lost its shader to another's"
        );
    }
}

#[test]
fn a_block_is_found_by_its_own_name_however_the_join_wrote_it() {
    let text = joined();
    let checked = validate("lit", &text).expect("valid");
    let (found, fields, size) = find_struct(&checked, "Frame").expect("finds Frame");
    assert_ne!(found, "Frame", "the join mangled it: {found}");
    assert!(found.ends_with("_Frame"), "{found}");
    assert_eq!(fields.len(), 3);
    assert_eq!(size, 96);
    assert!(find_struct(&checked, "Missing").is_err());
}

#[test]
fn a_rust_block_matches_its_twin_field_by_field() {
    let suite = ShaderSuite::check(&[("lit", &joined())]);
    assert_same_layout!(
        suite.get("lit"),
        "Frame",
        FrameBlock {
            view_proj,
            light,
            scale
        }
    );
    assert_same_layout!(suite.get("lit"), "Frame", FrameBlock);
}

#[test]
#[should_panic(expected = "lay their fields out differently")]
fn a_field_out_of_place_is_caught() {
    let suite = ShaderSuite::check(&[("lit", &joined())]);
    assert_same_layout!(
        suite.get("lit"),
        "Frame",
        Wrong {
            view_proj,
            light,
            scale
        }
    );
}

#[test]
#[should_panic(expected = "Frame is 96 bytes and Rust's block 80")]
fn a_block_of_another_size_is_caught() {
    let suite = ShaderSuite::check(&[("lit", &joined())]);
    saya_wgsl::check::assert_layout(suite.get("lit"), "Frame", &[], 80);
}

#[test]
#[should_panic(expected = "broken")]
fn a_shader_that_doesnt_validate_is_named() {
    let text = joined();
    ShaderSuite::check(&[("lit", &text), ("broken", "fn nope( {")]);
}

#[test]
fn the_suite_counts_inter_stage_variables_and_fingerprints_by_name() {
    let text = joined();
    let plain = "@fragment fn fs() -> @location(0) vec4f { return vec4f(1.0); }";
    let suite = ShaderSuite::check(&[("lit", &text), ("a_plain", plain)]);
    assert_eq!(suite.names(), vec!["lit", "a_plain"]);
    let (most, top) = suite.inter_stage();
    assert_eq!(most, 2);
    assert_eq!(top[0], "lit 2");
    suite.assert_inter_stage(2, "INTER_STAGE_VARIABLES");
    let prints = suite.fingerprints();
    let names: Vec<&str> = prints
        .lines()
        .map(|l| l.split(' ').next().unwrap())
        .collect();
    assert_eq!(names, vec!["a_plain", "lit"], "sorted by name");
}

#[test]
#[should_panic(expected = "set INTER_STAGE_VARIABLES to 2")]
fn asking_the_device_for_more_than_the_shaders_use_is_caught() {
    ShaderSuite::check(&[("lit", &joined())]).assert_inter_stage(16, "INTER_STAGE_VARIABLES");
}
