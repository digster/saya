//! Rigs read and posed (the additions plan, checkpoint 10): a two-joint rig made here, bent by its
//! clip and its vertices skinned to where they were worked out by hand; and Khronos's rigged
//! samples (`tests/fixtures/khronos/LICENSE.md`), each read with its skin and clip, posed at
//! times through its clip, and in its rest pose moved whole, undeformed.

#![cfg(feature = "scenes")]

use std::path::Path;

use saya_assets::rigs::{self, Pose};
use saya_assets::scenes::{self, Matrix, Scene, transform_point};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/khronos");

/// Runs `future` to its end: every read here is ready at once.
fn ready<T>(future: impl std::future::Future<Output = T>) -> T {
    let mut future = std::pin::pin!(future);
    let mut context = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(value) = future.as_mut().poll(&mut context) {
            return value;
        }
    }
}

/// The file `name` read whole from the fixtures, or from `text` where it's given.
fn read(name: &str, text: Option<String>) -> Scene {
    ready(scenes::load(name, move |file| {
        let bytes = match &text {
            Some(text) if file == name => Ok(text.clone().into_bytes()),
            _ => std::fs::read(Path::new(FIXTURES).join(&file)).map_err(|e| e.to_string()),
        };
        async move { bytes }
    }))
    .unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn encode64(bytes: &[u8]) -> String {
    const DIGITS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let bits = u32::from_be_bytes([0, b[0], b[1], b[2]]);
        for i in 0..4 {
            out.push(if i <= chunk.len() {
                DIGITS[(bits >> (18 - 6 * i) & 63) as usize] as char
            } else {
                '='
            });
        }
    }
    out
}

/// A two-joint rig: a root at the origin and a child a unit above it, which the clip `bend`
/// turns a quarter about z over a second. Three vertices: one at 1.5 up, all the child's; two at
/// 0.5 up, half each joint's.
fn rig() -> String {
    let mut bytes: Vec<u8> = Vec::new();
    let mut f32s = |values: &[f32]| {
        for v in values {
            bytes.extend(v.to_le_bytes());
        }
    };
    // Positions, 36 bytes.
    f32s(&[0.0, 1.5, 0.0, 0.0, 0.5, 0.0, 0.1, 0.5, 0.0]);
    let mut buffer = bytes;
    // Joints, 24 bytes (unsigned shorts): the child's; then the root's and the child's.
    for joints in [[1u16, 0, 0, 0], [0, 1, 0, 0], [0, 1, 0, 0]] {
        for j in joints {
            buffer.extend(j.to_le_bytes());
        }
    }
    let mut more: Vec<u8> = Vec::new();
    let mut put = |values: &[f32]| {
        for v in values {
            more.extend(v.to_le_bytes());
        }
    };
    // Weights, 48 bytes.
    put(&[1.0, 0.0, 0.0, 0.0, 0.5, 0.5, 0.0, 0.0, 0.5, 0.5, 0.0, 0.0]);
    // Inverse bind matrices, 128 bytes: the root's the identity, the child's a unit down.
    put(&[
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]);
    put(&[
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 1.0,
    ]);
    // The clip's times, 8 bytes, and its rotations, 32: none, then a quarter turn about z.
    let quarter = std::f32::consts::FRAC_PI_4;
    put(&[0.0, 1.0]);
    put(&[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, quarter.sin(), quarter.cos()]);
    buffer.extend(more);
    assert_eq!(buffer.len(), 276);
    format!(
        r#"{{"asset":{{"version":"2.0"}},
        "buffers":[{{"byteLength":276,"uri":"data:application/octet-stream;base64,{}"}}],
        "bufferViews":[
            {{"buffer":0,"byteOffset":0,"byteLength":36}},
            {{"buffer":0,"byteOffset":36,"byteLength":24}},
            {{"buffer":0,"byteOffset":60,"byteLength":48}},
            {{"buffer":0,"byteOffset":108,"byteLength":128}},
            {{"buffer":0,"byteOffset":236,"byteLength":8}},
            {{"buffer":0,"byteOffset":244,"byteLength":32}}],
        "accessors":[
            {{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3",
              "min":[0,0.5,0],"max":[0.1,1.5,0]}},
            {{"bufferView":1,"componentType":5123,"count":3,"type":"VEC4"}},
            {{"bufferView":2,"componentType":5126,"count":3,"type":"VEC4"}},
            {{"bufferView":3,"componentType":5126,"count":2,"type":"MAT4"}},
            {{"bufferView":4,"componentType":5126,"count":2,"type":"SCALAR","min":[0],"max":[1]}},
            {{"bufferView":5,"componentType":5126,"count":2,"type":"VEC4"}}],
        "meshes":[{{"name":"arm","primitives":[{{"attributes":
            {{"POSITION":0,"JOINTS_0":1,"WEIGHTS_0":2}}}}]}}],
        "skins":[{{"name":"arm","joints":[1,2],"inverseBindMatrices":3}}],
        "animations":[{{"name":"bend",
            "channels":[{{"sampler":0,"target":{{"node":2,"path":"rotation"}}}}],
            "samplers":[{{"input":4,"output":5,"interpolation":"LINEAR"}}]}}],
        "nodes":[{{"name":"arm","mesh":0,"skin":0}},
                 {{"name":"root","children":[2]}},
                 {{"name":"child","translation":[0,1,0]}}],
        "scenes":[{{"nodes":[0,1]}}],"scene":0}}"#,
        encode64(&buffer)
    )
}

/// Where each vertex of `scene`'s first skinned primitive goes in `pose`.
fn skinned(scene: &Scene, pose: &Pose) -> Vec<[f32; 3]> {
    let (node, skin) = scene
        .nodes
        .iter()
        .find_map(|n| n.skin.map(|s| (n, s)))
        .expect("a skinned node");
    let primitive = &scene.meshes[node.mesh.unwrap()].primitives[0];
    let joints: Vec<Matrix> = scene.skins[skin].joint_matrices(&pose.world(scene));
    primitive
        .positions
        .iter()
        .zip(primitive.joints.iter().zip(&primitive.weights))
        .map(|(&p, (j, w))| {
            let mut at = [0.0; 3];
            for k in 0..4 {
                let moved = transform_point(&joints[j[k] as usize], p);
                for axis in 0..3 {
                    at[axis] += w[k] * moved[axis];
                }
            }
            at
        })
        .collect()
}

fn near(a: [f32; 3], b: [f32; 3], within: f32) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < within)
}

#[test]
fn a_small_rig_bends_as_worked_out_by_hand() {
    let scene = read("rig.gltf", Some(rig()));
    assert_eq!(scene.skins.len(), 1);
    assert_eq!(scene.skins[0].joints, [1, 2]);
    let primitive = &scene.meshes[0].primitives[0];
    assert_eq!(primitive.joints, [[1, 0, 0, 0], [0, 1, 0, 0], [0, 1, 0, 0]]);
    assert_eq!(primitive.weights[1], [0.5, 0.5, 0.0, 0.0]);
    let bend = scene.clip("bend").expect("the clip");
    assert_eq!(bend.duration, 1.0);

    // At rest, and at the clip's start, every vertex is where it was bound.
    for pose in [Pose::rest(&scene), bend.pose(&scene, 0.0)] {
        let at = skinned(&scene, &pose);
        assert!(near(at[0], [0.0, 1.5, 0.0], 1e-6), "{at:?}");
        assert!(near(at[1], [0.0, 0.5, 0.0], 1e-6), "{at:?}");
    }
    // Half way: the child turned an eighth (45°) about z, round the point a unit up. The vertex
    // half a unit above it swings to (−½ sin 45°, 1 + ½ cos 45°); the one half a unit below it,
    // half bound to the still root, lands half way between (0, ½) and (½ sin 45°, 1 − ½ cos 45°).
    let (s, c) = std::f32::consts::FRAC_PI_4.sin_cos();
    let at = skinned(&scene, &bend.pose(&scene, 0.5));
    assert!(
        near(at[0], [-0.5 * s, 1.0 + 0.5 * c, 0.0], 1e-5),
        "{:?}",
        at[0]
    );
    assert!(
        near(at[1], [0.25 * s, (0.5 + 1.0 - 0.5 * c) / 2.0, 0.0], 1e-5),
        "{:?}",
        at[1]
    );
    // A quarter of the way, along the sphere: 22.5° (a straight blend of the two rotations,
    // normalized, would give 21.6°).
    let (s, c) = (std::f32::consts::PI / 8.0).sin_cos();
    let at = skinned(&scene, &bend.pose(&scene, 0.25));
    assert!(
        near(at[0], [-0.5 * s, 1.0 + 0.5 * c, 0.0], 1e-5),
        "{:?}",
        at[0]
    );
    // At the end, a quarter turn: half a unit up from the joint points along −x.
    let at = skinned(&scene, &bend.pose(&scene, 1.0));
    assert!(near(at[0], [-0.5, 1.0, 0.0], 1e-5), "{:?}", at[0]);
    // Past its end the clip holds its last key; a loop is the caller's.
    assert_eq!(bend.pose(&scene, 7.0), bend.pose(&scene, 1.0));
}

// A layer over a clip (soccer-sim's wish): the arm's bend blended half way equals the clip half
// way through, and a blend over nodes that aren't the arm's leaves it at rest.
#[test]
fn a_pose_blends_whole_or_over_a_limb() {
    let scene = read("rig.gltf", Some(rig()));
    let bend = scene.clip("bend").expect("the clip");
    let rest = Pose::rest(&scene);
    let bent = bend.pose(&scene, 1.0);
    let half = rest.blend(&bent, 0.5);
    let at = skinned(&scene, &half);
    let by_clip = skinned(&scene, &bend.pose(&scene, 0.5));
    for (a, b) in at.iter().zip(&by_clip) {
        assert!(near(*a, *b, 1e-5), "{a:?} by blending, {b:?} by the clip");
    }
    // The limb from the root down is the root and its child; the arm's own node is no joint.
    assert_eq!(rigs::below(&scene, 1), [1, 2]);
    assert_eq!(rigs::below(&scene, 2), [2]);
    assert!(rigs::below(&scene, 9).is_empty());
    let limb = skinned(
        &scene,
        &rest.blend_some(&bent, 0.5, &rigs::below(&scene, 1)),
    );
    for (a, b) in limb.iter().zip(&by_clip) {
        assert!(near(*a, *b, 1e-5), "{a:?} over the limb, {b:?} by the clip");
    }
    let elsewhere = skinned(&scene, &rest.blend_some(&bent, 1.0, &[0]));
    for (a, b) in elsewhere.iter().zip(&skinned(&scene, &rest)) {
        assert!(near(*a, *b, 1e-6), "{a:?} blended elsewhere, {b:?} at rest");
    }
}

#[test]
fn khronos_s_rigged_samples_read_pose_and_rest_undeformed() {
    for (name, joints, duration) in [
        ("SimpleSkin/glTF-Embedded/SimpleSkin.gltf", 2, 5.5),
        ("RiggedSimple/glTF-Binary/RiggedSimple.glb", 2, 2.083_333),
        ("RiggedFigure/glTF-Binary/RiggedFigure.glb", 19, 1.25),
    ] {
        let scene = read(name, None);
        assert_eq!(scene.skins.len(), 1, "{name}");
        assert_eq!(scene.skins[0].joints.len(), joints, "{name}");
        assert_eq!(scene.clips.len(), 1, "{name}");
        let clip = &scene.clips[0];
        assert!(
            (clip.duration - duration).abs() < 1e-3,
            "{name}: {}",
            clip.duration
        );
        for primitive in scene.meshes.iter().flat_map(|m| &m.primitives) {
            assert_eq!(primitive.joints.len(), primitive.positions.len(), "{name}");
            for (j, w) in primitive.joints.iter().zip(&primitive.weights) {
                assert!(j.iter().all(|&j| (j as usize) < joints), "{name}: {j:?}");
                assert!((w.iter().sum::<f32>() - 1.0).abs() < 1e-4, "{name}: {w:?}");
            }
        }
        // Through its clip, every joint's matrix is a finite one.
        for step in 0..=8 {
            let pose = clip.pose(&scene, clip.duration * step as f32 / 8.0);
            for matrix in scene.skins[0].joint_matrices(&pose.world(&scene)) {
                assert!(matrix.iter().flatten().all(|v| v.is_finite()), "{name}");
            }
        }
        // At rest the inverse bind matrices undo the joints' rest places: every joint's matrix
        // is the same one, so the mesh is moved whole, undeformed (to where its skeleton's root
        // puts it: a skinned mesh's own node's transform is ignored, as glTF has it).
        let rest = scene.skins[0].joint_matrices(&Pose::rest(&scene).world(&scene));
        let scale = rest[0].iter().flatten().fold(1.0f32, |m, v| m.max(v.abs()));
        for matrix in &rest {
            let off = (0..4)
                .flat_map(|c| (0..4).map(move |r| (c, r)))
                .map(|(c, r)| (matrix[c][r] - rest[0][c][r]).abs())
                .fold(0.0f32, f32::max);
            assert!(
                off < scale * 1e-3,
                "{name}: a joint's rest matrix is {off} off the rest"
            );
        }
        let skinned_rest = skinned(&scene, &Pose::rest(&scene));
        let node = scene.nodes.iter().find(|n| n.skin.is_some()).unwrap();
        let positions = &scene.meshes[node.mesh.unwrap()].primitives[0].positions;
        let wrong = skinned_rest
            .iter()
            .zip(positions)
            .filter(|(at, p)| !near(**at, transform_point(&rest[0], **p), scale * 1e-3))
            .count();
        assert_eq!(wrong, 0, "{name}: {wrong} vertices deformed at rest");
    }
}
