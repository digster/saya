# /// script
# requires-python = ">=3.10"
# dependencies = ["pillow>=11"]
# ///
"""Writes the walk's two pictures (the additions plan, checkpoint 5), made by code so the walk has
files of its own to read by name, one of each format saya-assets decodes:

- ground.jpg: 512 x 512 pale gravel that tiles (its noise repeats at the picture's edges), laid
  over the walk's floor many times;
- sign.png: 512 x 256, a painted board saying SAYA WALK with an arrow toward the box, in letters
  drawn from a small bitmap font here, so no font file is needed;
- leaf.png: 128 x 128, a pale leaf with its veins on a see-through ground, cut out by its alpha,
  which each falling leaf's tint colours (the additions plan, checkpoint 7).

Seeded, so every run draws the same pictures (the JPEG's bytes depend on Pillow's encoder too).

    uv run saya-walk/assets/pictures.py
"""

import math
import random
from pathlib import Path

from PIL import Image

HERE = Path(__file__).parent
SEED = 5

# ----- The ground -----

GROUND_SIZE = 512
# The gravel's colour (sRGB) and how far the noise moves it.
GRAVEL = (182, 176, 163)
GRAVEL_SPREAD = 26
# Pebbles: how many, their radius in pixels, and how much darker or lighter than the gravel.
PEBBLES = 900
PEBBLE_RADIUS = (2.0, 5.5)
PEBBLE_SHADE = (-38, 30)


def lattice(period, rng):
    """A period x period grid of random values, for noise that repeats every `period` cells."""
    return [[rng.random() for _ in range(period)] for _ in range(period)]


def smooth(t):
    return t * t * (3 - 2 * t)


def value_noise(x, y, grid, period):
    """Value noise at (x, y) in cells, wrapping round the grid so the picture tiles."""
    x0, y0 = int(math.floor(x)), int(math.floor(y))
    fx, fy = smooth(x - x0), smooth(y - y0)
    at = lambda i, j: grid[j % period][i % period]
    top = at(x0, y0) * (1 - fx) + at(x0 + 1, y0) * fx
    bottom = at(x0, y0 + 1) * (1 - fx) + at(x0 + 1, y0 + 1) * fx
    return top * (1 - fy) + bottom * fy


def ground(rng):
    size = GROUND_SIZE
    octaves = [(4, 0.5), (8, 0.25), (16, 0.15), (64, 0.10)]
    grids = [(period, weight, lattice(period, rng)) for period, weight in octaves]
    shade = [[0.0] * size for _ in range(size)]
    for y in range(size):
        for x in range(size):
            total = 0.0
            for period, weight, grid in grids:
                total += weight * value_noise(x * period / size, y * period / size, grid, period)
            shade[y][x] = (total - 0.5) * 2 * GRAVEL_SPREAD
    # Pebbles, each a soft-edged disc, wrapped round the edges so the tiling shows no seam.
    for _ in range(PEBBLES):
        cx, cy = rng.random() * size, rng.random() * size
        radius = rng.uniform(*PEBBLE_RADIUS)
        tone = rng.uniform(*PEBBLE_SHADE)
        reach = int(radius) + 2
        for dy in range(-reach, reach + 1):
            for dx in range(-reach, reach + 1):
                d = math.hypot(dx, dy) / radius
                if d < 1.2:
                    x, y = int(cx + dx) % size, int(cy + dy) % size
                    shade[y][x] += tone * max(0.0, min(1.0, (1.2 - d) / 0.4))
    picture = Image.new("RGB", (size, size))
    picture.putdata(
        [
            tuple(max(0, min(255, round(c + shade[y][x]))) for c in GRAVEL)
            for y in range(size)
            for x in range(size)
        ]
    )
    picture.save(HERE / "ground.jpg", quality=88, optimize=True)


# ----- The sign -----

SIGN_SIZE = (512, 256)
WOOD = (150, 104, 62)
WOOD_DARK = (98, 64, 36)
PAINT = (244, 236, 214)
BORDER = 14
# A 5 x 7 font for the letters the sign needs: each row's five pixels, top row first.
FONT = {
    "S": ["01111", "10000", "10000", "01110", "00001", "00001", "11110"],
    "A": ["01110", "10001", "10001", "11111", "10001", "10001", "10001"],
    "Y": ["10001", "10001", "01010", "00100", "00100", "00100", "00100"],
    "W": ["10001", "10001", "10001", "10101", "10101", "10101", "01010"],
    "L": ["10000", "10000", "10000", "10000", "10000", "10000", "11111"],
    "K": ["10001", "10010", "10100", "11000", "10100", "10010", "10001"],
    " ": ["00000"] * 7,
}
TEXT = "SAYA WALK"
LETTER_SCALE = 8


def sign(rng):
    width, height = SIGN_SIZE
    picture = Image.new("RGB", SIGN_SIZE)
    pixels = picture.load()
    # Boards running across, each a little lighter or darker, with grain.
    boards = 4
    tones = [rng.uniform(-14, 14) for _ in range(boards)]
    for y in range(height):
        board = y * boards // height
        for x in range(width):
            grain = 10 * math.sin(x * 0.045 + 3 * math.sin(y * 0.11 + board)) + rng.uniform(-4, 4)
            seam = -40 if y % (height // boards) < 2 else 0
            edge = x < BORDER or x >= width - BORDER or y < BORDER or y >= height - BORDER
            base = WOOD_DARK if edge else WOOD
            pixels[x, y] = tuple(
                max(0, min(255, round(c + tones[board] + grain + seam))) for c in base
            )
    # The letters, centred in the top half.
    step = (5 + 1) * LETTER_SCALE
    left = (width - (len(TEXT) * step - LETTER_SCALE)) // 2
    top = 40
    for i, letter in enumerate(TEXT):
        for row, bits in enumerate(FONT[letter]):
            for column, bit in enumerate(bits):
                if bit == "1":
                    for dy in range(LETTER_SCALE):
                        for dx in range(LETTER_SCALE):
                            x = left + i * step + column * LETTER_SCALE + dx
                            pixels[x, top + row * LETTER_SCALE + dy] = PAINT
    # An arrow toward the left, under them.
    cy, tip, tail = 180, 140, 372
    for x in range(tip, tail + 1):
        head = x - tip
        half = 34 - head if head < 34 else 10
        for y in range(cy - half, cy + half + 1):
            pixels[x, y] = PAINT
    picture.save(HERE / "sign.png", optimize=True)


# ----- The leaf -----

LEAF_SIZE = 128
LEAF = (236, 232, 222)
VEIN = (196, 188, 172)


def leaf():
    size = LEAF_SIZE
    picture = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    pixels = picture.load()
    for y in range(size):
        for x in range(size):
            # Along the leaf from its stem (v = 0, at the bottom) to its tip (v = 1), and across.
            v = 1.0 - (y + 0.5) / size
            u = (x + 0.5) / size * 2.0 - 1.0
            # Its half width along it: widest a little below the middle, to a point at the tip.
            half = 0.62 * math.sin(math.pi * v ** 0.8) * (1.0 - 0.15 * v)
            if v < 0.06 or abs(u) > half:
                # The stem: a thin line below the blade.
                if v < 0.12 and abs(u) < 0.035:
                    pixels[x, y] = VEIN + (255,)
                continue
            edge = min(1.0, (half - abs(u)) / 0.04)
            rib = abs(u) < 0.03
            # Veins: from the midrib out toward the tip on each side.
            vein = abs(((v - abs(u) * 0.9) * 7.0) % 1.0 - 0.5) < 0.06 and abs(u) > 0.05
            color = VEIN if rib or vein else LEAF
            pixels[x, y] = color + (round(255 * edge),)
    picture.save(HERE / "leaf.png", optimize=True)


def main():
    rng = random.Random(SEED)
    ground(rng)
    sign(rng)
    leaf()


if __name__ == "__main__":
    main()
