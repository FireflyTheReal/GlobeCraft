#!/usr/bin/env python3
"""The Moon's heights for GlobeCraft: a PMTiles archive in latitude and longitude.

Reads NASA's LOLA map of 118 m (USGS Astrogeology, public domain, an uncompressed GeoTIFF
of 92,160 by 46,080 metres-above-1,737.4-km values) once from its start to its end, and
writes tiles of 512 values a side whose values stand on the crossings of the grid: level 0
of the map is two tiles across, one down. A PMTiles level is a whole square, so the map's
level L is the archive's level L + 1. A tile is "GCH1", then its heights in decimetres
(i32, each the difference from the one before), deflated (tiles/worlds.rs reads it);
heights are rounded to 2 m, finer than the map is exact.

    python3 scripts/moon_heights.py globecraft-moon-heights.pmtiles
"""
import gzip, json, struct, sys, urllib.request, zlib
import numpy as np

SOURCE = "https://asc-pds-services.s3.us-west-2.amazonaws.com/mosaic/Lunar_LRO_LOLA_Global_LDEM_118m_Mar2014.tif"
AGENT = "GlobeCraft-build (+https://github.com/FireflyTheReal/GlobeCraft)"
FINEST = 5
SIDE = 512
# The map's own step: heights are held as halves of a metre.
METRES = 0.5
ROUND_M = 2.0


def fetch(start, length):
    for _ in range(8):
        try:
            ask = urllib.request.Request(SOURCE, headers={"User-Agent": AGENT, "Range": f"bytes={start}-{start + length - 1}"})
            data = urllib.request.urlopen(ask, timeout=120).read()
            if len(data) == length:
                return data
        except Exception as error:  # the network: asked again
            print("again:", error, file=sys.stderr)
    raise SystemExit("the map cannot be read")


def layout():
    head = fetch(0, 1 << 20)
    order = "<"
    at = struct.unpack(order + "Q", head[8:16])[0]
    tags = {}
    for n in range(struct.unpack(order + "Q", head[at:at + 8])[0]):
        entry = head[at + 8 + 20 * n:][:20]
        tag, kind, count = struct.unpack(order + "HHQ", entry[:12])
        tags[tag] = (kind, count, entry[12:])
    width = struct.unpack("<I", tags[256][2][:4])[0]
    height = struct.unpack("<H" if tags[257][0] == 3 else "<I", tags[257][2][:2 if tags[257][0] == 3 else 4])[0]
    offsets = struct.unpack("<Q", tags[273][2])[0]
    first = struct.unpack("<QQ", head[offsets:offsets + 16])
    assert first[1] - first[0] == width * 2, "rows stand one after the other"
    return width, height, first[0]


def level_rows(width, height, begin):
    """The finest level's rows from north to south, from the map's pixels' middles."""
    across, down = (2 * SIDE) << FINEST, SIDE << FINEST
    # Where the crossings lie among the pixels, columns and rows.
    x = np.arange(across) * (width / across) - 0.5
    left = np.floor(x).astype(np.int64)
    right_share = (x - left).astype(np.float32)
    left, right = left % width, (left + 1) % width
    wide = width / across
    chunk, first = None, 0
    ROWS = 512
    def row(y):
        nonlocal chunk, first
        y = min(max(y, 0), height - 1)
        if chunk is None or not first <= y < first + len(chunk):
            first = y
            count = min(ROWS, height - first)
            raw = fetch(begin + first * width * 2, count * width * 2)
            chunk = np.frombuffer(raw, "<i2").reshape(count, width)
            print(f"\r{100 * first / height:5.1f} %", end="", file=sys.stderr, flush=True)
        return chunk[y - first].astype(np.float32) * METRES
    kept = {}
    for j in range(down):
        y = j * (height / down) - 0.5
        # The mean of the pixels round the crossing, as far as the next one.
        from_row, to_row = int(np.floor(y - wide / 2 + 0.5)), int(np.floor(y + wide / 2 + 0.5))
        rows = range(max(from_row, 0), max(to_row, from_row) + 1)
        for old in [k for k in kept if k < rows[0]]:
            del kept[old]
        for k in rows:
            if k not in kept:
                values = row(k)
                # Across: a mean over as many pixels as a step takes, then between them.
                reach = int(round(wide))
                if reach > 1:
                    total = np.cumsum(np.concatenate([values[-reach:], values, values[:reach]]).astype(np.float64))
                    middle = np.arange(width) + reach
                    half = reach // 2
                    values = ((total[middle + (reach - half) - 1] - total[middle - half - 1]) / reach).astype(np.float32)
                kept[k] = values
        mean = sum(kept[k] for k in rows) / len(rows)
        yield mean[left] * (1 - right_share) + mean[right] * right_share


def tile_id(z, x, y):
    base = (4 ** z - 1) // 3
    d, s = 0, 1 << z >> 1
    n = 1 << z
    while s:
        rx, ry = int(x & s > 0), int(y & s > 0)
        d += s * s * ((3 * rx) ^ ry)
        if ry == 0:
            if rx:
                x, y = n - 1 - x, n - 1 - y
            x, y = y, x
        s >>= 1
    return base + d


def packed(heights):
    whole = (np.round(heights / ROUND_M) * ROUND_M * 10).astype(np.int32).ravel()
    steps = np.diff(whole, prepend=np.int32(0)).astype("<i4")
    squeeze = zlib.compressobj(9, zlib.DEFLATED, -15, 9)
    return b"GCH1" + squeeze.compress(steps.tobytes()) + squeeze.flush()


def varint(value):
    out = bytearray()
    while value > 127:
        out.append(value & 127 | 128)
        value >>= 7
    out.append(value)
    return bytes(out)


def directory(entries):
    out = [varint(len(entries))]
    before = 0
    for one, _, _ in entries:
        out.append(varint(one - before))
        before = one
    out += [varint(1) for _ in entries]
    out += [varint(length) for _, _, length in entries]
    end = None
    for _, offset, length in entries:
        out.append(varint(0 if offset == end else offset + 1))
        end = offset + length
    return gzip.compress(b"".join(out))


def main(to):
    width, height, begin = layout()
    print(width, height, begin, file=sys.stderr)
    data = open(to + ".tiles", "wb")
    entries, at = [], 0
    across = (2 * SIDE) << FINEST

    def put(level, x, y, heights):
        nonlocal at
        blob = packed(heights)
        data.write(blob)
        entries.append((tile_id(level + 1, x, y), at, len(blob)))
        at += len(blob)

    # Each level is every second crossing of the one below, so all are made at once.
    bands = {level: [] for level in range(FINEST + 1)}
    for j, row in enumerate(level_rows(width, height, begin)):
        for level in range(FINEST, -1, -1):
            step = 1 << (FINEST - level)
            if j % step:
                break
            band = bands[level]
            band.append(row[::step])
            if len(band) == SIDE:
                block = np.stack(band)
                y = j // step // SIDE
                for x in range((2 << level)):
                    put(level, x, y, block[:, x * SIDE:(x + 1) * SIDE])
                band.clear()
    assert not any(bands.values()) and across == (2 * SIDE) << FINEST
    data.close()
    entries.sort()
    leaves, roots = [], []
    LEAF = 4096
    place = 0
    for n in range(0, len(entries), LEAF):
        leaf = directory(entries[n:n + LEAF])
        roots.append((entries[n][0], place, len(leaf)))
        leaves.append(leaf)
        place += len(leaf)
    if len(leaves) == 1:
        root, leaves = directory(entries), []
    else:
        raise SystemExit("more tiles than one directory holds")
    about = gzip.compress(json.dumps({
        "name": "GlobeCraft: heights of the Moon",
        "attribution": "NASA LOLA, USGS Astrogeology (public domain)",
        "description": "Latitude and longitude, not Web Mercator; see scripts/moon_heights.py",
    }).encode())
    root_at = 127
    about_at = root_at + len(root)
    tiles_at = about_at + len(about)
    header = b"PMTiles" + bytes([3]) + struct.pack(
        "<QQQQQQQQQQQ", root_at, len(root), about_at, len(about), about_at + len(about), 0, tiles_at, at,
        len(entries), len(entries), len(entries))
    header += bytes([0, 2, 1, 0, 1, FINEST + 1])
    header += struct.pack("<iiii", -1800000000, -850000000, 1800000000, 850000000) + bytes([2]) + struct.pack("<ii", 0, 0)
    assert len(header) == 127, len(header)
    with open(to, "wb") as out:
        out.write(header + root + about)
        with open(to + ".tiles", "rb") as tiles:
            while block := tiles.read(1 << 24):
                out.write(block)


if __name__ == "__main__":
    main(sys.argv[1])
