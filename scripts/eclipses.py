#!/usr/bin/env python3
"""The Sun and the Moon at every eclipse from 1900 to 2100, and the Moon's edge at those of
the Sun: crates/globecraft-core/src/eclipses/table.bin.

    python3 scripts/eclipses.py de440s.bsp globecraft-moon-heights.pmtiles

Places: JPL's DE440 (public domain, ssd.jpl.nasa.gov/ftp/eph/planets/bsp/de440s.bsp), as
seen from the Earth's middle: with the time light takes and the Earth's own speed. The
Moon's edge: its mountains and valleys from NASA's LOLA heights (scripts/moon_heights.py),
as they stand against the Sun where the eclipse is greatest.

The file, little-endian: how many (u32), then for each the middle of its window (days TT
after J2000, f64), 1 for the Moon's or 0 for the Sun's (u32), which edge is its own (u32);
then the Moon's x, y, z (MOON coefficients each) and the Sun's (SUN each), km on the
celestial axes, as Chebyshev polynomials (f64) over HOURS to either side. Then the edges:
EDGE bytes each, from the Earth's north over the sky's east round the Moon: heights over
1,737.4 km in steps of 40 m from -5 km.
"""
import pathlib, struct, sys, zlib
import numpy as np
from jplephem.spk import SPK

HOURS, MOON, SUN, EDGE = 5.0, 9, 5, 1440
LIGHT = 299_792.458
MOON_KM, SUN_KM, EARTH_KM = 1737.4, 696_000.0, 6378.137
J2000 = 2451545.0

kernel = SPK.open(sys.argv[1])
def segment(center, target):
    return kernel[center, target]
def earth(jd):
    a, b = segment(0, 3).compute_and_differentiate(jd), segment(3, 399).compute_and_differentiate(jd)
    return a[0] + b[0], (a[1] + b[1]) / 86400
def body(jd, of):
    return segment(0, 10).compute(jd) if of == "sun" else segment(0, 3).compute(jd) + segment(3, 301).compute(jd)

def seen(jd, of):
    """From the Earth's middle, km: shape (3, times)."""
    here, speed = earth(jd)
    took = 0.0
    for _ in range(3):
        there = body(jd - took / 86400, of) - here
        far = np.linalg.norm(there, axis=0)
        took = far / LIGHT
    return there + far / LIGHT * speed

def apart(jd, lunar):
    """The angle between the Moon and the Sun (or the point opposite), radians."""
    sun, moon = seen(jd, "sun"), seen(jd, "moon")
    sun = -sun if lunar else sun
    cross = np.linalg.norm(np.cross(sun.T, moon.T), axis=1)
    return np.arctan2(cross, np.sum(sun * moon, axis=0))

def misses(jd, lunar):
    """What makes an eclipse one, km or radians: least where it is greatest."""
    if lunar:
        return apart(jd, True)
    sun, moon = seen(jd, "sun"), seen(jd, "moon")
    way = moon - sun
    way = way / np.linalg.norm(way, axis=0)
    return np.linalg.norm(np.cross(moon.T, way.T), axis=1)

def least(jd, lunar):
    for half in (0.8, 0.05, 0.004, 0.0003):
        times = jd + np.linspace(-half, half, 41)
        jd = times[np.argmin(misses(times, lunar))]
    return jd

def is_eclipse(jd, lunar):
    at = np.array([jd])
    sun, moon = np.linalg.norm(seen(at, "sun")), np.linalg.norm(seen(at, "moon"))
    if lunar:
        # A little more than the half shadow with the Earth's air.
        half = 1.03 * EARTH_KM / moon + (EARTH_KM + SUN_KM) / sun
        return misses(at, True)[0] < half + MOON_KM / moon
    spread = (SUN_KM + MOON_KM) / (sun - moon)
    return misses(at, False)[0] < EARTH_KM + MOON_KM + moon * spread + 30

# The Moon's own axes (IAU, Archinal et al. 2018), as crates/globecraft-core/src/planets.rs.
ANGLES = [(125.045, -0.0529921), (250.089, -0.1059842), (260.008, 13.0120009), (176.625, 13.3407154),
          (357.529, 0.9856003), (311.589, 26.4057084), (134.963, 13.0649930), (276.617, 0.3287146),
          (34.226, 1.7484877), (15.134, -0.1589763), (119.743, 0.0036096), (239.961, 0.1643573), (25.053, 12.9590088)]
ASC = [-3.8787, -0.1204, 0.0700, -0.0172, 0, 0.0072, 0, 0, 0, -0.0052, 0, 0, 0.0043]
DEC = [1.5419, 0.0239, -0.0278, 0.0068, 0, -0.0029, 0.0009, 0, 0, 0.0008, 0, 0, -0.0009]
TURN = [3.5610, 0.1208, -0.0642, 0.0158, 0.0252, -0.0066, -0.0047, -0.0046, 0.0028, 0.0052, 0.0040, 0.0019, -0.0044]

def moon_axes(days):
    t = days / 36525
    ra, dec, turn = 269.9949 + 0.0031 * t, 66.5392 + 0.0130 * t, 38.3213 + 13.17635815 * days - 1.4e-12 * days * days
    for (start, a_day), a, d, w in zip(ANGLES, ASC, DEC, TURN):
        sin, cos = np.sin(np.radians(start + a_day * days)), np.cos(np.radians(start + a_day * days))
        ra, dec, turn = ra + a * sin, dec + d * cos, turn + w * sin
    def z(deg):
        c, s = np.cos(np.radians(deg)), np.sin(np.radians(deg))
        return np.array([[c, s, 0], [-s, c, 0], [0, 0, 1]])
    def x(deg):
        c, s = np.cos(np.radians(deg)), np.sin(np.radians(deg))
        return np.array([[1, 0, 0], [0, c, s], [0, -s, c]])
    return z(turn) @ x(90 - dec) @ z(90 + ra)  # celestial to the Moon's

def pole(days):
    """The Earth's axis of the day (precession alone, which is all but a few seconds)."""
    t = days / 36525
    x = np.radians((2004.191898 * t - 0.4297829 * t * t) / 3600)
    y = np.radians((-0.025896 * t - 22.4072747 * t * t) / 3600)
    return np.array([x, y, np.sqrt(1 - x * x - y * y)])

LEVEL = 4  # of the heights: 666 m a step
def heights(path):
    """The whole Moon, metres, rows from the north, columns from 180 degrees west."""
    sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
    from moon_heights import tile_id
    file = open(path, "rb")
    head = file.read(127)
    root_at, root_long, _, _, _, _, tiles_at = struct.unpack("<7Q", head[8:64])
    file.seek(root_at)
    import gzip
    raw = gzip.decompress(file.read(root_long))
    values, value, shift = [], 0, 0
    for byte in raw:
        value |= (byte & 127) << shift
        shift += 7
        if byte < 128:
            values.append(value)
            value = shift = 0
    count, values = values[0], values[1:]
    ids = np.cumsum(values[:count])
    long, offset = values[2 * count:3 * count], values[3 * count:]
    at, places = 0, {}
    for index in range(count):
        at = at if offset[index] == 0 else offset[index] - 1
        places[ids[index]] = (at, long[index])
        at += long[index]
    whole = np.empty((512 << LEVEL, 1024 << LEVEL), np.int16)
    for y in range(1 << LEVEL):
        for x in range(2 << LEVEL):
            start, size = places[tile_id(LEVEL + 1, x, y)]
            file.seek(tiles_at + start)
            steps = np.frombuffer(zlib.decompress(file.read(size)[4:], -15), "<i4")
            whole[y * 512:y * 512 + 512, x * 512:x * 512 + 512] = np.round(np.cumsum(steps) / 10).reshape(512, 512)
    return whole

def edge(jd, ground):
    """The Moon's edge from the place where the eclipse is greatest, km over its radius."""
    at = np.array([jd])
    sun, moon = seen(at, "sun")[:, 0], seen(at, "moon")[:, 0]
    way = (moon - sun) / np.linalg.norm(moon - sun)
    foot = moon - way * moon.dot(way)
    inside = EARTH_KM ** 2 - foot.dot(foot)
    place = foot - way * np.sqrt(inside) if inside > 0 else foot / np.linalg.norm(foot) * EARTH_KM
    to = moon - place
    far = np.linalg.norm(to)
    to = to / far
    axes = moon_axes(jd - J2000)
    east = np.cross(pole(jd - J2000), to)
    east /= np.linalg.norm(east)
    north = np.cross(to, east)
    rows, columns = ground.shape
    FINE = 4  # looks in each step round
    turn = (np.arange(EDGE * FINE) + 0.5) / (EDGE * FINE) * 2 * np.pi
    out = np.outer(np.cos(turn), north) + np.outer(np.sin(turn), east)
    best = np.full(EDGE * FINE, -1e9)
    # The ground up to 6 degrees before and behind the edge can stand over it.
    rim = np.arcsin(MOON_KM / far)
    for over in np.radians(np.arange(-6, 6, 0.04)):
        angle = over + rim
        # The direction from the Moon's middle: outwards, and towards the eye.
        up = (out * np.cos(angle) - to * np.sin(angle)) @ axes.T
        lat, lon = np.degrees(np.arcsin(up[:, 2])), np.degrees(np.arctan2(up[:, 1], up[:, 0]))
        row = np.clip(np.round((90 - lat) / 180 * rows), 0, rows - 1).astype(int)
        column = np.round((lon + 180) / 360 * columns).astype(int) % columns
        radius = MOON_KM + ground[row, column] / 1000
        # How large it looks, as the radius of a ball at the Moon's middle.
        looks = np.sin(np.arctan2(radius * np.cos(angle), far - radius * np.sin(angle))) * far
        best = np.maximum(best, looks)
    # The Sun shines through the lowest place of each step.
    return best.reshape(EDGE, FINE).min(axis=1) - MOON_KM

def main():
    ground = heights(sys.argv[2])
    print("heights", ground.min(), ground.max(), "m", file=sys.stderr)
    first, last = 2415020.5, 2488434.5  # 1 January 1900 and 2101
    times = np.arange(first, last, 0.25)
    sun, moon = seen(times, "sun"), seen(times, "moon")
    turned = pole(0)
    def round_sky(v):
        return np.arctan2(v[1] * np.cos(0.4090928) + v[2] * np.sin(0.4090928), v[0])
    phase = np.unwrap(round_sky(moon) - round_sky(sun)) / np.pi  # even: new, odd: full
    found = []
    for half in range(int(np.ceil(phase[0])), int(np.floor(phase[-1])) + 1):
        about = times[np.searchsorted(phase, half)]
        lunar = half % 2 != 0
        jd = least(about, lunar)
        if is_eclipse(jd, lunar):
            found.append((jd, lunar))
    print(len(found), "eclipses,", sum(l for _, l in found), "of the Moon", file=sys.stderr)
    records, edges, worst = [], [], 0.0
    for jd, lunar in found:
        def fit(of, count):
            nonlocal worst
            nodes = np.cos(np.pi * (np.arange(40) + 0.5) / 40)
            values = seen(jd + nodes * HOURS / 24, of)
            told = np.polynomial.chebyshev.chebfit(nodes, values.T, count - 1)
            check = np.linspace(-1, 1, 101)
            off = np.polynomial.chebyshev.chebval(check, told) - seen(jd + check * HOURS / 24, of)
            worst = max(worst, np.abs(off).max())
            return told.T.ravel()
        own = 0xFFFFFFFF
        if not lunar:
            own = len(edges)
            told = edge(jd, ground)
            edges.append(np.clip(np.round((told + 5) / 0.04), 0, 255).astype(np.uint8).tobytes())
        records.append(struct.pack("<dII", jd - J2000, int(lunar), own)
                       + np.concatenate([fit("moon", MOON), fit("sun", SUN)]).astype("<f8").tobytes())
    print(f"polynomials off by {worst * 1000:.1f} m at most", file=sys.stderr)
    sample = np.concatenate([np.frombuffer(e, np.uint8) for e in edges]) * 0.04 - 5
    print("edges", sample.min(), sample.mean(), sample.max(), "km", file=sys.stderr)
    to = pathlib.Path(__file__).resolve().parent.parent / "crates/globecraft-core/src/eclipses/table.bin"
    to.write_bytes(struct.pack("<I", len(records)) + b"".join(records) + b"".join(edges))
    print(to.stat().st_size, "bytes", file=sys.stderr)

main()
