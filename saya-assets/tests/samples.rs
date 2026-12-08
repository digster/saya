//! Khronos's glTF sample files read whole (the additions plan, checkpoint 6): a binary GLB with
//! vertex colours, one with an embedded picture and five materials, a `.gltf` whose buffer is a
//! file beside it, and two whose buffers are data URIs, one with no index. Each is CC0
//! (`tests/fixtures/khronos/LICENSE.md`). They're read through a `read` over the fixtures folder,
//! as a project reads its own through saya-run's `files::read`.

#![cfg(feature = "scenes")]

use std::path::Path;

use saya_assets::scenes::{self, Alpha, Scene, SceneError, transform_point};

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

/// The sample named `name` (a path under the fixtures folder), read whole; the names it asked
/// for besides its own.
fn read(name: &str) -> (Result<Scene, SceneError>, Vec<String>) {
    let mut asked = Vec::new();
    let scene = ready(scenes::load(name, |file| {
        asked.push(file.clone());
        let bytes = std::fs::read(Path::new(FIXTURES).join(&file)).map_err(|e| e.to_string());
        async move { bytes }
    }));
    asked.remove(0);
    (scene, asked)
}

#[test]
fn a_glb_with_vertex_colours() {
    let (scene, asked) = read("BoxVertexColors/glTF-Binary/BoxVertexColors.glb");
    let scene = scene.unwrap();
    assert!(asked.is_empty(), "everything in the GLB: {asked:?}");
    let primitive = &scene.meshes[0].primitives[0];
    assert_eq!(primitive.indices.len(), 36, "a box's twelve triangles");
    assert!(
        primitive.colors.iter().any(|c| c != &[1.0; 4]),
        "its own colours"
    );
    assert!(primitive.normals.iter().all(|n| {
        let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        (length - 1.0).abs() < 1e-3
    }));
    assert_eq!(primitive.material, None, "glTF's default material");
}

#[test]
fn a_glb_with_an_embedded_picture_and_five_materials() {
    let (scene, asked) = read("TextureCoordinateTest/glTF-Binary/TextureCoordinateTest.glb");
    let scene = scene.unwrap();
    assert!(asked.is_empty(), "{asked:?}");
    assert_eq!(scene.meshes.len(), 5);
    assert_eq!(scene.materials.len(), 5);
    assert_eq!(scene.images.len(), 1);
    let image = &scene.images[0];
    assert!(image.width > 0 && image.rgba.len() == (image.width * image.height * 4) as usize);
    let textured = scene
        .materials
        .iter()
        .filter(|m| m.base_color_texture.is_some())
        .count();
    assert_eq!(
        textured, 4,
        "the four corners read the picture; the back plane doesn't"
    );
    assert!(scene.materials.iter().all(|m| m.alpha == Alpha::Opaque));
    for name in [
        "BackPlane",
        "TopLeftObj",
        "TopRightObj",
        "BottomLeftObj",
        "BottomRightObj",
    ] {
        assert!(scene.node(name).is_some(), "{name}");
    }
    assert_eq!(scene.placed_meshes().len(), 5);
}

#[test]
fn a_gltf_whose_buffer_is_a_file_beside_it_placed_twice() {
    let (scene, asked) = read("SimpleMeshes/glTF/SimpleMeshes.gltf");
    let scene = scene.unwrap();
    assert_eq!(asked, ["SimpleMeshes/glTF/SimpleMeshes.bin"]);
    let placed = scene.placed_meshes();
    assert_eq!(placed.len(), 2, "one mesh, two nodes");
    let first = transform_point(&placed[0].1, [0.0; 3]);
    let second = transform_point(&placed[1].1, [0.0; 3]);
    assert_eq!(second[0] - first[0], 1.0, "the second moved one along x");
}

#[test]
fn data_uris_and_a_primitive_with_no_index() {
    for name in [
        "Triangle/glTF-Embedded/Triangle.gltf",
        "TriangleWithoutIndices/glTF-Embedded/TriangleWithoutIndices.gltf",
    ] {
        let (scene, asked) = read(name);
        let scene = scene.unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(asked.is_empty(), "{name}: {asked:?}");
        let primitive = &scene.meshes[0].primitives[0];
        // No normals in either: flat, facing +Z as wound.
        assert_eq!(primitive.indices, [0, 1, 2], "{name}");
        assert!(
            primitive.normals.iter().all(|n| *n == [0.0, 0.0, 1.0]),
            "{name}"
        );
    }
}

#[test]
fn a_file_that_isnt_there_is_named() {
    let (scene, _) = read("Nowhere/missing.glb");
    match scene.unwrap_err() {
        SceneError::File { name, .. } => assert_eq!(name, "Nowhere/missing.glb"),
        other => panic!("{other}"),
    }
}
