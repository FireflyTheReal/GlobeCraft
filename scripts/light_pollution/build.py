"""Builds GlobeCraft's light pollution map: how much light cities add to the night sky
straight up, world-wide, as a PMTiles archive of pictures whose colours are values.

Run: python3 build.py nightlights.tif out.pmtiles   (about 12 minutes, 4 GB of memory)
     python3 build.py --scale scale.rgb             (only the colours, three bytes each)
See README.md for the source, the method and how it was measured."""
import io
import math
import os
import sys
import time
from concurrent.futures import ThreadPoolExecutor

import numpy as np
from scattering import brightness, lambert

# --- The sky's brightness ------------------------------------------------------------
KM_PER_DEG = 111.195
CELL_DEG = 1 / 120            # 30 seconds of arc: two pixels of the source
COLUMNS = 43200
TOP_DEG = 87.37               # the source's northern edge
REACH_KM = 250.0              # a city's light is followed this far
BAND_ROWS = 120               # worked out together, with one kernel (its cos(latitude))
# mcd/m² for the kernel's units, fitted to 25 places (calibrate.py).
CALIBRATION = 15.982


def sky(source, path):
    """The added brightness (mcd/m²) of every cell, written to `path` (.npy)."""
    import rasterio
    from rasterio.windows import Window
    from scipy import fft

    lights = rasterio.open(source)
    rows = lights.height // 2
    pad = math.ceil(REACH_KM / KM_PER_DEG / CELL_DEG)
    known = np.geomspace(0.05, 300, 500)
    logs = np.log(known), np.log(brightness(known, lambert) + 1e-30)
    fall = lambda km: np.exp(np.interp(np.log(np.maximum(km, 0.05)), *logs)) * (km < REACH_KM)
    out = np.lib.format.open_memmap(path, "w+", np.float32, (rows, COLUMNS))
    # Within a cell the light of the cells close by is averaged over nine by nine points.
    points = (np.arange(9) - 4) / 9 * CELL_DEG * KM_PER_DEG

    def seen_from_space(first, last):
        cells = np.zeros((last - first, COLUMNS), np.float32)
        start, end = max(first, 0), min(last, rows)
        if end > start:
            fine = lights.read(1, window=Window(0, 2 * start, 2 * COLUMNS, 2 * (end - start))).astype(np.float32)
            fine[fine < 0] = 0
            cells[start - first : end - first] = fine.reshape(end - start, 2, COLUMNS, 2).mean((1, 3))
        return cells

    for row in range(0, rows, BAND_ROWS):
        cells = seen_from_space(row - pad, row + BAND_ROWS + pad)
        if cells.max() == 0:
            out[row : row + BAND_ROWS] = 0
            continue
        latitudes = TOP_DEG - (np.arange(row - pad, row + BAND_ROWS + pad) + 0.5) * CELL_DEG
        areas = (CELL_DEG * KM_PER_DEG) ** 2 * np.cos(np.radians(np.clip(latitudes, -89, 89)))
        cells *= areas[:, None]
        narrow = max(math.cos(math.radians(TOP_DEG - (row + BAND_ROWS / 2) * CELL_DEG)), 0.04)
        aside = min(int(REACH_KM / KM_PER_DEG / CELL_DEG / narrow) + 1, COLUMNS // 2 - 1)
        y = np.arange(-pad, pad + 1) * CELL_DEG * KM_PER_DEG
        x = np.arange(-aside, aside + 1) * CELL_DEG * KM_PER_DEG * narrow
        weights = fall(np.hypot(y[:, None], x[None]))
        for i in range(pad - 2, pad + 3):
            for j in range(aside - 4, aside + 5):
                near = np.hypot(y[i] + points[:, None], x[j] + points[None] * narrow)
                weights[i, j] = fall(near).mean()
        # Round the world and up and down, by Fourier transform.
        high = fft.next_fast_len(cells.shape[0] + pad, real=True)
        kernel = np.zeros((high, COLUMNS), np.float32)
        kernel[: pad + 1, : aside + 1] = weights[pad:, aside:]
        kernel[-pad:, : aside + 1] = weights[:pad, aside:]
        kernel[: pad + 1, -aside:] = weights[pad:, :aside]
        kernel[-pad:, -aside:] = weights[:pad, :aside]
        shape = (high, COLUMNS)
        product = fft.rfft2(cells, shape, workers=-1) * fft.rfft2(kernel, workers=-1)
        light = fft.irfft2(product, shape, workers=-1)
        some = min(BAND_ROWS, rows - row)
        out[row : row + some] = np.maximum(light[pad : pad + some], 0) * CALIBRATION
    out.flush()


# --- The pictures --------------------------------------------------------------------
# A colour is a value: the first stands for less than 1 % of UNIT_MCD, then eight to a
# doubling. `globecraft_data::light_pollution` reads them back.
UNIT_MCD = 0.174
LEAST, MOST = 0.01, 2000.0
STEP = 1 / 8
VALUES = int(math.log2(MOST / LEAST) / STEP) + 2
# Times the natural sky, colour, opacity.
STOPS = [
    (0.01, (16, 26, 72), 0), (0.04, (24, 48, 112), 90), (0.15, (28, 98, 168), 130),
    (0.35, (28, 150, 132), 150), (0.8, (96, 186, 70), 170), (2, (236, 214, 60), 188),
    (5, (245, 150, 40), 200), (14, (224, 70, 46), 210), (45, (200, 56, 130), 220),
    (150, (246, 186, 236), 230), (600, (255, 255, 255), 238), (2000, (214, 232, 255), 240),
]


def palette():
    at = [math.log2(stop[0] / LEAST) for stop in STOPS]
    colours, seen = [(0, 0, 0, 0)], {(0, 0, 0)}
    for value in range(1, VALUES):
        doublings = (value - 1) * STEP
        mix = lambda ends, doublings=doublings: round(float(np.interp(doublings, at, ends)))
        red, green, blue = (mix([stop[1][n] for stop in STOPS]) for n in range(3))
        for n in range(200):  # Two alike would be one value: the blue moves aside.
            aside = (n + 1) // 2 * (1 if n % 2 else -1)
            colour = (red, green, min(max(blue + aside, 0), 255))
            if colour not in seen:
                break
        seen.add(colour)
        colours.append((*colour, max(mix([stop[2] for stop in STOPS]), 1)))
    return np.array(colours, np.uint8)


MAX_ZOOM, TILE_PX = 6, 512


def values_of(light):
    steps = np.round(np.log2(np.maximum(light, 1e-9) / (LEAST * UNIT_MCD)) / STEP) + 1
    return np.where(light < LEAST * UNIT_MCD, 0, np.clip(steps, 1, VALUES - 1)).astype(np.uint8)


def tiles(path, archive):
    from PIL import Image
    from pmtiles.tile import Compression, TileType, zxy_to_tileid
    from pmtiles.writer import Writer

    light, colours = np.load(path, mmap_mode="r"), palette()
    rows, columns = light.shape
    side = (1 << MAX_ZOOM) * TILE_PX

    def finest(tile_row):
        """A row of tiles, between the middles of the cells."""
        y = (tile_row * TILE_PX + np.arange(TILE_PX) + 0.5) / side
        latitudes = np.degrees(np.arctan(np.sinh(np.pi * (1 - 2 * y))))
        down = (TOP_DEG - latitudes) / CELL_DEG - 0.5
        across = (np.arange(side) + 0.5) / side * columns - 0.5
        first, left = np.floor(down).astype(int), np.floor(across).astype(int)
        over, on = (down - first).astype(np.float32), (across - left).astype(np.float32)
        out = np.zeros((TILE_PX, side), np.float32)
        inside = (first >= 0) & (first < rows - 1)
        if not inside.any():
            return out
        top = first[inside].min()
        some = np.asarray(light[top : first[inside].max() + 2])
        for n in np.nonzero(inside)[0]:
            at = first[n] - top
            line = some[at] * (1 - over[n]) + some[at + 1] * over[n]
            out[n] = line[left % columns] * (1 - on) + line[(left + 1) % columns] * on
        return out

    def picture(values):
        out = io.BytesIO()
        image = Image.fromarray(colours[values], "RGBA")
        image.save(out, "WEBP", lossless=True, exact=True, quality=75, method=5)
        return out.getvalue()

    kept = {}

    def keep(zoom, tile_row, data):
        values = values_of(data)
        cut = [(x, values[:, x * TILE_PX : (x + 1) * TILE_PX]) for x in range(1 << zoom)]
        cut = [(x, tile) for x, tile in cut if tile.any()]  # A dark tile is left out.
        with ThreadPoolExecutor(os.cpu_count()) as pool:
            for (x, _), encoded in zip(cut, pool.map(lambda tile: picture(tile[1]), cut)):
                kept[zxy_to_tileid(zoom, x, tile_row)] = encoded

    # Half as large, the mean of the light, not of its colours.
    half = lambda a: (a[::2] + a[1::2]).reshape(a.shape[0] // 2, -1, 2).sum(2) / 4
    waiting = {}
    for finest_row in range(1 << MAX_ZOOM):
        zoom, tile_row, data = MAX_ZOOM, finest_row, finest(finest_row)
        while True:
            keep(zoom, tile_row, data)
            if zoom == 0:
                break
            smaller = half(data)
            if tile_row % 2 == 0:
                waiting[zoom] = smaller
                break
            data = np.concatenate([waiting.pop(zoom), smaller])
            zoom, tile_row = zoom - 1, tile_row // 2
    with open(archive, "wb") as file:
        writer = Writer(file)
        for tile in sorted(kept):
            writer.write_tile(tile, kept[tile])
        header = {
            "tile_type": TileType.WEBP, "tile_compression": Compression.NONE,
            "min_zoom": 0, "max_zoom": MAX_ZOOM,
            "min_lon_e7": -1800000000, "min_lat_e7": -600000000,
            "max_lon_e7": 1800000000, "max_lat_e7": 850000000,
            "center_zoom": 4, "center_lon_e7": 100000000, "center_lat_e7": 500000000,
        }
        writer.finalize(header, {
            "name": "GlobeCraft light pollution 2024",
            "attribution": "Artificial brightness of the night sky, computed by GlobeCraft from "
            "VIIRS nighttime lights 2024 (EOG, Hengl et al., CC BY 4.0)",
        })
    print(len(kept), "tiles,", round(sum(map(len, kept.values())) / 1e6, 1), "MB")


# Places and their sky straight up (magnitudes a square arcsecond) as this map had them
# on 2026-12-25; the measured ones among them are in calibrate.py.
KNOWN = [
    ("Berlin", 52.52, 13.405, 18.1), ("Vienna", 48.2085, 16.3731, 18.2), ("Jena", 50.9271, 11.5892, 19.8),
    ("Westhavelland", 52.733, 12.216, 21.7), ("La Palma", 28.757, -17.885, 21.85),
    ("Las Vegas", 36.1147, -115.1728, 15.5),
]
NATURAL_MCD = 0.188


def check(path):
    light = np.load(path, mmap_mode="r")
    for name, latitude, longitude, expected in KNOWN:
        added = light[int((TOP_DEG - latitude) / CELL_DEG), int((longitude + 180) / CELL_DEG)]
        found = -2.5 * math.log10((added + NATURAL_MCD) / 108e6)
        print(f"{name}: {found:.2f} mag")
        assert abs(found - expected) < 0.15, (name, found, expected)


if __name__ == "__main__":
    if sys.argv[1] == "--scale":
        palette()[:, :3].tofile(sys.argv[2])
        sys.exit()
    began, grid = time.time(), "sky-brightness.npy"
    sky(sys.argv[1], grid)
    print("the sky:", round(time.time() - began), "s")
    check(grid)
    tiles(grid, sys.argv[2])
    print("all:", round(time.time() - began), "s")
