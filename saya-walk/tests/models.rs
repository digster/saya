//! Every model file the walk keeps, read whole (the additions plan, checkpoint 6): Kenney's CC0
//! trees, stones, plants and wood, coloured by materials, and the town's windmill and props,
//! coloured from a palette picture each names beside itself, read by name through saya-run's
//! `files::read` as the walk reads them at its start. No GPU is needed.

#![cfg(not(target_arch = "wasm32"))]

use saya_assets::scenes::{self, Alpha, Scene};

/// Every `.glb` under the walk's `assets/kenney/`, by its name there.
fn model_names() -> Vec<String> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let mut names = Vec::new();
    for kit in ["kenney/nature", "kenney/town"] {
        for entry in std::fs::read_dir(root.join(kit)).unwrap() {
            let name = entry.unwrap().file_name().into_string().unwrap();
            if name.ends_with(".glb") {
                names.push(format!("{kit}/{name}"));
            }
        }
    }
    names.sort();
    names
}

fn load(name: &str) -> Result<Scene, scenes::SceneError> {
    pollster::block_on(scenes::load(name, |file| async move {
        saya_run::files::read(&file)
            .await
            .map_err(|e| e.to_string())
    }))
}

#[test]
fn every_model_the_walk_keeps_reads_whole() {
    let names = model_names();
    assert!(names.len() > 30, "{names:?}");
    for name in &names {
        let scene = load(name).unwrap_or_else(|e| panic!("{name}: {e}"));
        let (min, max) = scene
            .bounds()
            .unwrap_or_else(|| panic!("{name} places nothing"));
        let parts: usize = scene
            .placed_meshes()
            .iter()
            .map(|(mesh, _)| scene.meshes[*mesh].primitives.len())
            .sum();
        assert!(parts > 0, "{name}");
        println!(
            "{name}: {parts} parts, {} materials, {} images, size {:.2} × {:.2} × {:.2}, floor {:.2}",
            scene.materials.len(),
            scene.images.len(),
            max[0] - min[0],
            max[1] - min[1],
            max[2] - min[2],
            min[1]
        );
        for primitive in scene.meshes.iter().flat_map(|m| &m.primitives) {
            assert_eq!(primitive.indices.len() % 3, 0, "{name}");
            assert_eq!(primitive.normals.len(), primitive.positions.len(), "{name}");
        }
    }
}

#[test]
fn the_town_is_coloured_from_its_palette_and_the_water_is_blended() {
    let windmill = load("kenney/town/windmill.glb").unwrap();
    assert_eq!(
        windmill.images.len(),
        1,
        "the palette, read beside the file"
    );
    let palette = &windmill.images[0];
    assert!(palette.width >= 8 && palette.height >= 8);
    let material = &windmill.materials[0];
    let texture = material
        .base_color_texture
        .expect("coloured from the palette");
    assert!(texture.transform.is_identity());
    let fountain = load("kenney/town/fountain-round.glb").unwrap();
    assert!(fountain.materials.iter().any(|m| m.alpha == Alpha::Blend));
    // The nature kit's are coloured by their materials alone: its files list
    // KHR_materials_unlit but no material takes it, and every one says it's fully metal, which
    // the walk, lighting none as metal, doesn't draw.
    let tree = load("kenney/nature/tree_oak.glb").unwrap();
    assert!(tree.images.is_empty());
    assert!(tree.materials.len() >= 2);
    assert!(tree.materials.iter().all(|m| !m.unlit && m.metallic == 1.0));
}
