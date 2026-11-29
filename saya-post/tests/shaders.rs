//! The passes' shaders, checked with no GPU: each validates in naga and translates to Metal's
//! shading language, as a Mac or an iPhone needs.

use saya_wgsl::check::{to_metal, validate};

#[test]
fn the_output_pass_validates_and_translates_to_metal() {
    let checked = validate("output", saya_post::shaders::OUTPUT).unwrap_or_else(|e| panic!("{e}"));
    to_metal("output", &checked).unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn every_pass_validates_and_translates_to_metal() {
    for (name, source) in [
        ("gtao", saya_post::shaders::GTAO),
        ("bloom", saya_post::shaders::BLOOM),
        ("beauty", saya_post::shaders::BEAUTY),
        ("traa", saya_post::shaders::TRAA),
        ("dof", saya_post::shaders::DOF),
        ("output_graded", saya_post::shaders::OUTPUT_GRADED),
    ] {
        let checked = validate(name, source).unwrap_or_else(|e| panic!("{name}: {e}"));
        to_metal(name, &checked).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}

#[test]
fn the_plain_output_pass_carries_no_grade() {
    // Checkpoint 13: the grade is built behind the `grade` switch, so the plain pass (the
    // diorama's, and any tier without a grade) stays as it was.
    assert!(!saya_post::shaders::OUTPUT.contains("grade"));
    assert!(saya_post::shaders::OUTPUT_GRADED.contains("fn fs_graded"));
}
