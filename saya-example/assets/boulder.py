# /// script
# requires-python = ">=3.10"
# dependencies = []
# ///
"""Writes saya's example's boulder, boulder.glb (graphics library plan, checkpoint 5).

A model made by code, so the example has a file of its own to read: an icosphere, its corners
pushed in and out by a few smooth waves (seeded, so every run writes the same bytes), its base
flattened where it rests, written as a triangle soup with each triangle's own normal (faceted, as
Rubirium's plants are, which saya-assets' smooth normals round) and a colour a corner (stone grey,
lighter where it faces up), in the one-mesh, one-primitive binary glTF saya-assets reads.

    uv run core/saya-example/assets/boulder.py
"""

import json
import math
import struct
from pathlib import Path

OUT = Path(__file__).with_name("boulder.glb")
# How many times the icosahedron's triangles are split in four: 320 triangles at 2.
SUBDIVISIONS = 2
# Its size: about this wide, and this much of its height as tall.
RADIUS = 0.45
SQUASH = 0.72
# The waves that make it lumpy: (frequency, amplitude, phase), each along a fixed direction.
WAVES = [
    ((1.7, 0.6, 2.3), 0.10, 0.4),
    ((-2.9, 1.3, 0.8), 0.06, 1.9),
    ((0.5, -3.7, 2.2), 0.04, 0.7),
]
# The stone's colour (linear), lighter on top, and its roughness.
STONE = (0.34, 0.33, 0.31)
TOP = (0.46, 0.45, 0.42)
ROUGHNESS = 0.9


def normalize(v):
    length = math.sqrt(sum(c * c for c in v)) or 1.0
    return tuple(c / length for c in v)


def icosphere(subdivisions):
    t = (1.0 + math.sqrt(5.0)) / 2.0
    points = [
        normalize(p)
        for p in [
            (-1, t, 0), (1, t, 0), (-1, -t, 0), (1, -t, 0),
            (0, -1, t), (0, 1, t), (0, -1, -t), (0, 1, -t),
            (t, 0, -1), (t, 0, 1), (-t, 0, -1), (-t, 0, 1),
        ]
    ]
    faces = [
        (0, 11, 5), (0, 5, 1), (0, 1, 7), (0, 7, 10), (0, 10, 11),
        (1, 5, 9), (5, 11, 4), (11, 10, 2), (10, 7, 6), (7, 1, 8),
        (3, 9, 4), (3, 4, 2), (3, 2, 6), (3, 6, 8), (3, 8, 9),
        (4, 9, 5), (2, 4, 11), (6, 2, 10), (8, 6, 7), (9, 8, 1),
    ]
    for _ in range(subdivisions):
        middles = {}

        def middle(a, b):
            key = (min(a, b), max(a, b))
            if key not in middles:
                pa, pb = points[a], points[b]
                points.append(normalize(tuple((x + y) / 2 for x, y in zip(pa, pb))))
                middles[key] = len(points) - 1
            return middles[key]

        split = []
        for a, b, c in faces:
            ab, bc, ca = middle(a, b), middle(b, c), middle(c, a)
            split += [(a, ab, ca), (b, bc, ab), (c, ca, bc), (ab, bc, ca)]
        faces = split
    return points, faces


def shape(p):
    """A unit sphere's point pushed by the waves, squashed, and its base flattened at 0."""
    bump = sum(
        amplitude * math.sin(sum(f * c for f, c in zip(freq, p)) + phase)
        for freq, amplitude, phase in WAVES
    )
    r = RADIUS * (1.0 + bump)
    x, y, z = (c * r for c in p)
    y *= SQUASH
    return (x, y, z)


def main():
    points, faces = icosphere(SUBDIVISIONS)
    shaped = [shape(p) for p in points]
    lowest = min(p[1] for p in shaped)
    # Rest on the ground: lift it to 0, and flatten what would sink below a little way up.
    floor = lowest + 0.25 * RADIUS * SQUASH
    shaped = [(x, max(y, floor) - floor, z) for x, y, z in shaped]
    positions, normals, colors = [], [], []
    for a, b, c in faces:
        pa, pb, pc = shaped[a], shaped[b], shaped[c]
        u = tuple(q - p for p, q in zip(pa, pb))
        v = tuple(q - p for p, q in zip(pa, pc))
        n = normalize((u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]))
        for p in (pa, pb, pc):
            positions.append(p)
            normals.append(n)
            up = max(0.0, n[1])
            colors.append(tuple(s + (t - s) * up for s, t in zip(STONE, TOP)) + (ROUGHNESS,))
    count = len(positions)
    blob = b"".join(struct.pack("<3f", *p) for p in positions)
    blob += b"".join(struct.pack("<3f", *n) for n in normals)
    blob += b"".join(struct.pack("<4f", *c) for c in colors)
    lo = [min(p[i] for p in positions) for i in range(3)]
    hi = [max(p[i] for p in positions) for i in range(3)]
    gltf = {
        "asset": {"version": "2.0", "generator": "saya example boulder.py"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0, "name": "boulder"}],
        "meshes": [
            {
                "name": "boulder",
                "primitives": [{"attributes": {"POSITION": 0, "NORMAL": 1, "COLOR_0": 2}}],
            }
        ],
        "buffers": [{"byteLength": len(blob)}],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": count * 12},
            {"buffer": 0, "byteOffset": count * 12, "byteLength": count * 12},
            {"buffer": 0, "byteOffset": count * 24, "byteLength": count * 16},
        ],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": count, "type": "VEC3", "min": lo, "max": hi},
            {"bufferView": 1, "componentType": 5126, "count": count, "type": "VEC3"},
            {"bufferView": 2, "componentType": 5126, "count": count, "type": "VEC4"},
        ],
    }
    text = json.dumps(gltf, separators=(",", ":")).encode()
    text += b" " * (-len(text) % 4)
    blob += b"\0" * (-len(blob) % 4)
    body = struct.pack("<II", len(text), 0x4E4F534A) + text + struct.pack("<II", len(blob), 0x004E4942) + blob
    OUT.write_bytes(struct.pack("<III", 0x46546C67, 2, 12 + len(body)) + body)
    print(f"{OUT.name}: {count // 3} triangles, {12 + len(body)} bytes")


if __name__ == "__main__":
    main()
