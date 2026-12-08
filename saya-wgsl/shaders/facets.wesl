// Facets (saya-wgsl's library, mounted at `package::wgsl`; the additions plan, checkpoint 7): a
// surface drawn flat, each triangle lit by its own face's normal whatever its vertices' normals,
// the look of low-poly models drawn without splitting their vertices.
//
// The face's normal comes from how the world position changes across the screen (`dpdx`,
// `dpdy`), so it's computed in the fragment shader and needs no extra vertex data. The sign of
// that cross product depends on the screen's y and the triangle's winding, which differ between
// GPUs and between front and back faces: `facet_normal` turns it to the side the interpolated
// normal points to, so facets face the same way everywhere. Call it where control flow is uniform,
// as any derivative must be: before a `discard`, outside branches that differ per pixel.

/// The face's own normal at `world`, unit length, on the side `toward` (the interpolated normal)
/// points to.
fn facet_normal(world: vec3f, toward: vec3f) -> vec3f {
    let face = normalize(cross(dpdx(world), dpdy(world)));
    return select(-face, face, dot(face, toward) >= 0.0);
}
