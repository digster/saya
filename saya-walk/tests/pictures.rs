//! The walk's pictures read by name (the additions plan, checkpoint 5), as its window and its
//! command line read them: saya-run's `files::read` finds them in the crate's `assets/` while cargo
//! runs the test, and saya-assets decodes the ground's JPEG and the sign's PNG. A name that isn't
//! there is an error that says which, and where it was looked for. No GPU is needed.

#![cfg(not(target_arch = "wasm32"))]

use saya_assets::images;
use saya_run::files;
use saya_walk::look;

fn read(name: &str) -> Result<Vec<u8>, files::FileError> {
    pollster::block_on(files::read(name))
}

#[test]
fn the_ground_and_the_sign_are_read_by_name_and_decode() {
    for (name, size) in [
        (look::GROUND_PICTURE, (512, 512)),
        (look::SIGN_PICTURE, (512, 256)),
    ] {
        let bytes = read(name).unwrap_or_else(|e| panic!("{e}"));
        let pixels = images::decode(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!((pixels.width, pixels.height), size, "{name}");
        assert!(
            pixels.rgba.chunks_exact(4).all(|p| p[3] == 255),
            "{name} is opaque"
        );
    }
    // The ground is a JPEG and the sign a PNG: one of each format the walk decodes.
    let ground = read(look::GROUND_PICTURE).unwrap();
    assert_eq!(images::format_of(&ground), Some(images::Format::Jpeg));
    let sign = read(look::SIGN_PICTURE).unwrap();
    assert_eq!(images::format_of(&sign), Some(images::Format::Png));
}

#[test]
fn a_picture_that_isnt_there_is_named() {
    let error = read("pictures/missing.png").unwrap_err();
    assert_eq!(error.name, "pictures/missing.png");
    let message = error.to_string();
    assert!(message.contains("pictures/missing.png"), "{message}");
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    assert!(message.contains(&folder.display().to_string()), "{message}");
}
