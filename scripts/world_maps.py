#!/usr/bin/env python3
"""Maps of other worlds nobody serves as tiles, as PMTiles archives in latitude and longitude.

    pip install numpy rasterio opencv-python-headless
    python3 scripts/world_maps.py heights-vesta            # writes globecraft-heights-vesta.pmtiles
    python3 scripts/world_maps.py map-pluto --keep sources # keeps what it downloads

Level 0 of a map is two tiles of 512 pixels across and one down, from 180° west and 90°
north. A PMTiles level is a whole square, so the map's level L is the archive's level
L + 1. Pictures are WebP; heights stand on the crossings of the grid and are packed as
scripts/moon_heights.py packs the Moon's (tiles/worlds.rs reads both).

What no spacecraft has seen is one plain, darker tone in a picture. Heights are filled in
smoothly from round about there: a gap has no cliffs at its edge, and no mountains.
"""
import argparse, gzip, json, os, struct, sys, time, urllib.parse, urllib.request
from concurrent.futures import ThreadPoolExecutor
import numpy as np
import cv2
import rasterio
from rasterio.windows import Window

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import moon_heights

os.environ["OPENCV_IO_MAX_IMAGE_PIXELS"] = str(1 << 40)
AGENT = "GlobeCraft-build (+https://github.com/FireflyTheReal/GlobeCraft)"
FAR_READING = {
    "GDAL_DISABLE_READDIR_ON_OPEN": "EMPTY_DIR",
    "CPL_VSIL_CURL_CHUNK_SIZE": str(16 << 20),
    "CPL_VSIL_CURL_CACHE_SIZE": str(64 << 20),
    "GDAL_CACHEMAX": "256",
    "GDAL_HTTP_MAX_RETRY": "8",
    "GDAL_HTTP_RETRY_DELAY": "3",
}
USGS = "https://asc-pds-services.s3.us-west-2.amazonaws.com/mosaic/"
SIDE = 512


def ellipsoid(equator_km, pole_km, sphere_km):
    """The heights of a flattened world over a ball: taken off, since the app draws balls."""
    def height(lat):
        c, s = np.cos(np.radians(lat)), np.sin(np.radians(lat))
        return (1 / np.sqrt((c / equator_km) ** 2 + (s / pole_km) ** 2) - sphere_km) * 1000
    return height


# file, finest level, and for heights: metres they are rounded to, what is taken off them.
# `west`: the longitude of a picture's left edge that does not tell it (Jupiter's Red Spot
# is put where the app expects it).
MAPS = {
    "heights-mercury": dict(file=USGS + "Mercury_Messenger_USGS_DEM_Global_665m_v2.tif", level=4, metres=5, credit="NASA MESSENGER, USGS Astrogeology"),
    "heights-mars": dict(far=USGS + "Mars/HRSC_MOLA_Blend/Mars_HRSC_MOLA_BlendDEM_Global_200mp_v2.tif", level=6, metres=2, credit="NASA MOLA, ESA/DLR/FU Berlin HRSC, USGS Astrogeology"),
    "heights-venus": dict(file=USGS + "Venus_Magellan_Topography_Global_4641m_v02.tif", level=3, metres=10, credit="NASA Magellan, USGS Astrogeology"),
    "heights-ceres": dict(file=USGS + "Ceres_Dawn_FC_HAMO_DTM_DLR_Global_60ppd_Oct2016.tif", level=4, metres=5, less=ellipsoid(482.15, 445.9, 470.0), credit="NASA Dawn, DLR"),
    "heights-vesta": dict(file=USGS + "Vesta_Dawn_HAMO_DTM_DLR_Global_48ppd.tif", level=4, metres=5, zero=255_000, less=ellipsoid(285.0, 229.0, 255.0), credit="NASA Dawn, DLR"),
    "heights-enceladus": dict(file=USGS + "Enceladus/enceladus_cassini_iss_shapemodel_bland_2019/enceladus_2019pm_topography.tif", level=0, metres=2, credit="NASA Cassini, M. Bland (USGS)"),
    "heights-pluto": dict(file=USGS + "Pluto_NewHorizons_Global_DEM_300m_Jul2017_16bit.tif", level=4, metres=5, credit="NASA New Horizons, P. Schenk (LPI)"),
    "heights-charon": dict(file=USGS + "Charon_NewHorizons_Global_DEM_300m_Jul2017_16bit.tif", level=4, metres=5, credit="NASA New Horizons, P. Schenk (LPI)"),
    "map-pluto": dict(file=USGS + "Pluto_NewHorizons_Global_Mosaic_300m_Jul2017_8bit.tif", level=5, unseen=88, credit="NASA New Horizons (JHUAPL, SwRI, LPI)"),
    "map-charon": dict(file=USGS + "Charon_NewHorizons_Global_Mosaic_300m_Jul2017_8bit.tif", level=4, unseen=70, credit="NASA New Horizons (JHUAPL, SwRI, LPI)"),
    "map-triton": dict(file=USGS + "Triton_Voyager2_ClrMosaic_GlobalFill_600m.tif", level=4, unseen=88, grey=True, credit="NASA Voyager 2, P. Schenk (LPI)"),
    "map-mars": dict(hips="CDS/P/Mars/Tianwen1-MoRIC", level=6, credit="CNSA/CLEP/GRAS/NAOC (Tianwen-1 MoRIC, Liu et al. 2024), CDS Strasbourg; ODbL 1.0"),
    "map-titan": dict(file=USGS + "Titan_ISS_Globe_65Sto45N_450M_AvgMos.tif", level=5, unseen=None, stretch=(0.043, 0.065), credit="NASA Cassini ISS, USGS Astrogeology"),
    "map-jupiter": dict(file="https://planetary.s3.amazonaws.com/assets/images/5-jupiter/2018/jupiter_map_css_plus_juno_bj.png", level=4, west=-354.375, credit="NASA/JPL-Caltech/SSI/SwRI/MSSS/ASI/INAF/JIRAM/Björn Jónsson (CC BY 3.0)"),
}


def fetch(address, folder):
    path = os.path.join(folder, os.path.basename(address))
    while True:
        have = os.path.getsize(path) if os.path.exists(path) else 0
        ask = urllib.request.Request(address, headers={"User-Agent": AGENT, "Range": f"bytes={have}-"})
        try:
            with urllib.request.urlopen(ask, timeout=120) as answer:
                if answer.status != 206:
                    raise SystemExit(f"{address}: no part of it to be had")
                whole = int(answer.headers["Content-Range"].split("/")[1])
                with open(path, "ab") as out:
                    while block := answer.read(1 << 22):
                        out.write(block)
        except urllib.error.HTTPError as error:
            if error.code == 416:
                return path
            raise
        except Exception as error:  # the network: goes on where it stopped
            print("again:", error, file=sys.stderr)
            continue
        if os.path.getsize(path) == whole:
            return path


class Sheet:
    """A map of a whole world read in rows; columns go round, rows stop at the poles."""

    def __init__(self, path, west=-180.0):
        self.data = rasterio.open(path)
        self.width, self.height = self.data.width, self.data.height
        self.missing = self.data.nodata
        crs = self.data.crs.to_dict() if self.data.crs else {}
        # Metres to degrees; a picture without a place is a whole world from 180° west.
        if crs.get("proj") == "longlat":
            left, _, right, self.north = self.data.bounds
            self.per_degree, self.west = self.width / (right - left), left
        elif crs.get("R"):
            degree = np.pi * crs["R"] / 180
            left, _, right, top = *self.data.bounds[:3], self.data.bounds[3]
            self.per_degree = self.width / ((right - left) / degree)
            self.west = left / degree + crs.get("lon_0", 0)
            self.north = top / degree
        else:
            self.per_degree, self.west, self.north = self.width / 360, west, 90.0

    def rows(self, first, last):
        """Rows as float32 (rows, columns, bands) and where there is something."""
        inside = np.clip(np.arange(first, last), 0, self.height - 1)
        low, high = inside[0], inside[-1] + 1
        block = self.data.read(window=Window(0, low, self.width, high - low))[:3]
        seen = np.ones(block.shape[1:], bool)
        if self.missing is not None:
            seen = ~(block == np.asarray(self.missing, block.dtype)).all(axis=0) & (block > -1e30).all(axis=0)
            block = np.where(seen, block, 0)
        block = np.moveaxis(block, 0, 2).astype(np.float32)
        return block[inside - low], seen[inside - low]


class Cutouts:
    """The same from a map in HEALPix tiles: the CDS in Strasbourg cuts plain pieces of it."""

    SERVICE = "https://alasky.cds.unistra.fr/hips-image-services/hips2fits?"
    WIDE, HIGH = 8192, 4096

    def __init__(self, name, level, folder):
        self.name, self.folder = name, folder
        self.width, self.height = (2 * SIDE) << level, SIDE << level
        self.per_degree, self.west, self.north = self.width / 360, -180.0, 90.0
        self.data = type("Bands", (), {"count": 3})
        self.kept = (None, None)

    def piece(self, x, y):
        path = os.path.join(self.folder, f"{self.name.replace('/', '-')}-{self.width}-{x}-{y}.jpg")
        for wait in (5, 30, 120, 300, 0):
            if os.path.exists(path) and cv2.imread(path) is not None:
                return cv2.imread(path)[..., ::-1]
            degree = 360 / self.width
            wcs = {"NAXIS": 2, "NAXIS1": self.WIDE, "NAXIS2": self.HIGH, "CTYPE1": "RA---CAR", "CTYPE2": "DEC--CAR",
                   "CRVAL1": 0.0, "CRVAL2": 0.0, "CUNIT1": "deg", "CUNIT2": "deg", "CDELT1": degree, "CDELT2": degree,
                   "CRPIX1": self.width / 2 - x + 0.5, "CRPIX2": self.HIGH - (self.height / 2 - y) + 0.5, "RADESYS": "ICRS"}
            ask = self.SERVICE + urllib.parse.urlencode({"hips": self.name, "format": "jpg", "wcs": json.dumps(wcs)})
            try:
                with urllib.request.urlopen(urllib.request.Request(ask, headers={"User-Agent": AGENT}), timeout=900) as answer:
                    data = answer.read()
                with open(path, "wb") as out:
                    out.write(data)
                print(f"piece {x} {y}", file=sys.stderr, flush=True)
            except OSError as error:
                print("again:", error, file=sys.stderr, flush=True)
                time.sleep(wait)
        raise SystemExit(f"{path} cannot be had")

    def band(self, index):
        if self.kept[0] != index:
            pieces = [self.piece(x, index * self.HIGH) for x in range(0, self.width, self.WIDE)]
            self.kept = (index, np.concatenate(pieces, axis=1))
        return self.kept[1]

    def rows(self, first, last):
        wanted = np.clip(np.arange(first, last), 0, self.height - 1)
        out = np.empty((len(wanted), self.width, 3), np.float32)
        for index in np.unique(wanted // self.HIGH):
            here = wanted // self.HIGH == index
            out[here] = self.band(index)[wanted[here] % self.HIGH]
        return out, np.ones(out.shape[:2], bool)


def warp(sheet, across, first, count, crossings):
    """`count` rows of a map `across` wide, from its row `first`; and how much of each pixel is known."""
    per_degree = across / 360
    middle = 0.0 if crossings else 0.5
    lon = (np.arange(across) + middle) / per_degree - 180
    lat = 90 - (np.arange(first, first + count) + middle) / per_degree
    x = (((lon - sheet.west) % 360) * sheet.per_degree - 0.5).astype(np.float32)
    y = (sheet.north - lat) * sheet.per_degree - 0.5
    ratio = sheet.per_degree / per_degree
    reach = max(int(round(ratio)), 1)
    top = int(np.floor(y[0])) - reach - 1
    block, seen = sheet.rows(top, int(np.ceil(y[-1])) + reach + 2)
    # Columns go round.
    around = max(sheet.width - int(round(360 * sheet.per_degree)), 0)
    if around:
        block, seen = block[:, :sheet.width - around], seen[:, :sheet.width - around]
    edge = reach + 2
    wrap = lambda values: np.concatenate([values[:, -edge:], values, values[:, :edge]], axis=1)
    full = abs(block.shape[1] - 360 * sheet.per_degree) < 3
    if full:
        block, seen = wrap(block), wrap(seen)
    else:
        edge = 0
    share = seen.astype(np.float32)
    block = block * share[..., None]
    if reach > 1:
        share = cv2.blur(share, (reach, reach), borderType=cv2.BORDER_REPLICATE)
        block = cv2.blur(block, (reach, reach), borderType=cv2.BORDER_REPLICATE)
        block = block.reshape(*share.shape, -1)
        shift = 0.5 if reach % 2 == 0 else 0.0
    else:
        shift = 0.0
    gx = np.repeat((x + edge + shift)[None], count, 0)
    gy = np.repeat((y - top + shift).astype(np.float32)[:, None], across, 1)
    # OpenCV warps at most 32,767 pixels across: in pieces.
    out, known = [], []
    PIECE = 8192
    for at in range(0, across, PIECE):
        mx, my = gx[:, at:at + PIECE], gy[:, at:at + PIECE]
        low = max(int(mx.min()) - 2, 0)
        part, held = block[:, low:int(mx.max()) + 3], share[:, low:int(mx.max()) + 3]
        # A piece over the map's seam reaches from one end to the other.
        if part.shape[1] > 32_000:
            for half in np.array_split(np.arange(mx.shape[1]), 2 * (part.shape[1] // 32_000 + 1)):
                a, b = mx[:, half], my[:, half]
                low = max(int(a.min()) - 2, 0)
                piece = slice(low, int(a.max()) + 3)
                out.append(cv2.remap(block[:, piece], a - low, b, cv2.INTER_LINEAR, borderMode=cv2.BORDER_CONSTANT).reshape(count, len(half), -1))
                known.append(cv2.remap(share[:, piece], a - low, b, cv2.INTER_LINEAR, borderMode=cv2.BORDER_CONSTANT))
            continue
        out.append(cv2.remap(part, mx - low, my, cv2.INTER_LINEAR, borderMode=cv2.BORDER_CONSTANT).reshape(count, mx.shape[1], -1))
        known.append(cv2.remap(held, mx - low, my, cv2.INTER_LINEAR, borderMode=cv2.BORDER_CONSTANT))
    out, known = np.concatenate(out, 1), np.concatenate(known, 1)
    return out / np.maximum(known, 1e-6)[..., None], known


def never_seen(sheet):
    """Where a map has nothing over a wide stretch, by latitude and longitude: single black
    pixels are shadows. A mask of the map, a sixteenth as fine."""
    wide, high = sheet.width // 16, sheet.height // 16
    share = np.empty((high, wide), np.float32)
    for row in range(high):
        _, seen = sheet.rows(row * 16, row * 16 + 16)
        share[row] = seen[:, :wide * 16].reshape(16, wide, 16).mean(axis=(0, 2))
    count, parts, about, _ = cv2.connectedComponentsWithStats((share < 0.5).astype(np.uint8), connectivity=8)
    large = [part for part in range(1, count) if about[part, cv2.CC_STAT_AREA] > wide * high / 300]
    # Up to its rim.
    return cv2.dilate(np.isin(parts, large).astype(np.uint8), np.ones((3, 3), np.uint8)) > 0


def filled(values, known):
    """`values` with their gaps filled from coarser and coarser means of what is round them."""
    if known.min() > 0.999:
        return values
    small = [(values * known, known)]
    while min(small[-1][0].shape) > 2:
        value, share = small[-1]
        size = (max(value.shape[1] // 2, 1), max(value.shape[0] // 2, 1))
        small.append((cv2.resize(value, size, interpolation=cv2.INTER_AREA), cv2.resize(share, size, interpolation=cv2.INTER_AREA)))
    value, share = small[-1]
    below = value / np.maximum(share, 1e-6)
    for value, share in reversed(small[:-1]):
        size = (value.shape[1], value.shape[0])
        enough = np.clip(share * 2, 0, 1)
        coarse = cv2.resize(below, size, interpolation=cv2.INTER_LINEAR)
        below = coarse * (1 - enough) + value / np.maximum(share, 1e-6) * enough
    return below


class Archive:
    def __init__(self, path):
        self.path, self.at, self.entries = path, 0, []
        self.tiles = open(path + ".tiles", "wb")

    def put(self, level, x, y, blob):
        self.tiles.write(blob)
        self.entries.append((moon_heights.tile_id(level + 1, x, y), self.at, len(blob)))
        self.at += len(blob)

    def close(self, finest, kind, name, credit):
        self.tiles.close()
        self.entries.sort()
        LEAF = 4096
        if len(self.entries) <= LEAF:
            root, leaves = moon_heights.directory(self.entries), b""
        else:
            roots, leaves = [], b""
            for n in range(0, len(self.entries), LEAF):
                leaf = moon_heights.directory(self.entries[n:n + LEAF])
                roots.append((self.entries[n][0], len(leaves), len(leaf)))
                leaves += leaf
            root = leaf_directory(roots)
        about = gzip.compress(json.dumps({"name": f"GlobeCraft: {name}", "attribution": credit, "description": "Latitude and longitude, not Web Mercator; see scripts/world_maps.py"}).encode())
        about_at = 127 + len(root)
        leaves_at = about_at + len(about)
        tiles_at = leaves_at + len(leaves)
        n = len(self.entries)
        header = b"PMTiles\x03" + struct.pack("<11Q", 127, len(root), about_at, len(about), leaves_at, len(leaves), tiles_at, self.at, n, n, n)
        header += bytes([0, 2, 1, kind, 1, finest + 1])
        header += struct.pack("<iiii", -1800000000, -850000000, 1800000000, 850000000) + bytes([2]) + struct.pack("<ii", 0, 0)
        with open(self.path, "wb") as out:
            out.write(header + root + about + leaves)
            with open(self.path + ".tiles", "rb") as tiles:
                while block := tiles.read(1 << 24):
                    out.write(block)
        os.remove(self.path + ".tiles")


def leaf_directory(entries):
    """A directory of directories: a run of none."""
    v = moon_heights.varint
    out, before = [v(len(entries))], 0
    for one, _, _ in entries:
        out.append(v(one - before))
        before = one
    out += [v(0) for _ in entries] + [v(length) for _, _, length in entries]
    out += [v(offset + 1) if n == 0 else v(0) for n, (_, offset, _) in enumerate(entries)]
    return gzip.compress(b"".join(out))


def heights(about, sheet, archive):
    finest = about["level"]
    across, down = (2 * SIDE) << finest, SIDE << finest
    whole = np.empty((down, across), np.float32)
    known = np.empty((down, across), np.float32)
    for first in range(0, down, SIDE):
        block, share = warp(sheet, across, first, SIDE, True)
        block = block[..., 0] * sheet.data.scales[0] - about.get("zero", 0)
        if "less" in about:
            block -= about["less"](90 - np.arange(first, first + SIDE) * 180 / down)[:, None]
        whole[first:first + SIDE], known[first:first + SIDE] = block, (share > 0.5) * share
    whole = filled(whole, known)
    print(f"{100 * (known < 0.5).mean():.1f} % unknown, {whole.min():.0f} to {whole.max():.0f} m")
    moon_heights.ROUND_M = float(about["metres"])
    for level in range(finest + 1):
        grid = whole[::1 << (finest - level), ::1 << (finest - level)]
        for y in range(1 << level):
            for x in range(2 << level):
                archive.put(level, x, y, moon_heights.packed(grid[y * SIDE:(y + 1) * SIDE, x * SIDE:(x + 1) * SIDE]))
    return 0


def streamed_heights(about, sheet, archive):
    """The same for a map too large to hold: row of tiles by row of tiles, each level every
    second crossing of the one below."""
    finest = about["level"]
    across, down = (2 * SIDE) << finest, SIDE << finest
    moon_heights.ROUND_M = float(about["metres"])
    waiting = [[] for _ in range(finest + 1)]
    for first in range(0, down, SIDE):
        block, share = warp(sheet, across, first, SIDE, True)
        # A column at the seam, no more.
        assert (share > 0.5).mean() > 0.999, "a gap"
        block = filled(block[..., 0], (share > 0.5) * share)
        for level in range(finest, -1, -1):
            step = 1 << (finest - level)
            rows = np.arange(first, first + SIDE)
            waiting[level].append(block[rows % step == 0][:, ::step].copy())
            if (first + SIDE) % (SIDE * step):
                continue
            grid, waiting[level] = np.concatenate(waiting[level]), []
            assert len(grid) == SIDE
            tiles = [grid[:, x * SIDE:(x + 1) * SIDE] for x in range(2 << level)]
            with ThreadPoolExecutor() as at_once:
                for x, blob in enumerate(at_once.map(moon_heights.packed, tiles)):
                    archive.put(level, x, first // step // SIDE, blob)
        print(f"{100 * (first + SIDE) // down} %, {archive.at / 1e6:.0f} MB", file=sys.stderr, flush=True)
    return 0


def picture(about, sheet, archive):
    finest = about["level"]
    across, down = (2 * SIDE) << finest, SIDE << finest
    bands = 1 if about.get("grey") else min(sheet.data.count, 3)
    half = np.empty((down // 2, across // 2, bands), np.uint8)
    unseen = about.get("unseen", 0)
    empty = never_seen(sheet) if unseen else None

    def put(level, x, y, tile):
        tile = tile[..., ::-1] if tile.shape[2] == 3 else cv2.cvtColor(tile, cv2.COLOR_GRAY2BGR)
        archive.put(level, x, y, cv2.imencode(".webp", tile, [cv2.IMWRITE_WEBP_QUALITY, 84])[1].tobytes())

    for first in range(0, down, SIDE):
        block, share = warp(sheet, across, first, SIDE, False)
        if about.get("grey") and block.shape[2] == 3:
            block = (block * [0.30, 0.59, 0.11]).sum(axis=2, keepdims=True)
        if "stretch" in about:
            low, high = about["stretch"]
            block = np.clip((block - low) / (high - low), 0.02, 1) * 255
        # Black stays black where the app fills it from a coarser map.
        if empty is not None:
            degree = across / 360
            lat = 90 - (np.arange(first, first + SIDE) + 0.5) / degree
            lon = (np.arange(across) + 0.5) / degree - 180
            j = np.clip((sheet.north - lat) * sheet.per_degree / 16, 0, empty.shape[0] - 1).astype(int)
            i = np.clip(((lon - sheet.west) % 360) * sheet.per_degree / 16, 0, empty.shape[1] - 1).astype(int)
            here = empty[j[:, None], i[None]]
            # A shadow is dark, but no gap (which 2 and less is to the app).
            block = np.where(here[..., None], block * share[..., None] + unseen * (1 - share[..., None]),
                             np.maximum(block * share[..., None], 4))
        else:
            block = block * share[..., None]
        block = np.clip(np.round(block), 0, 255).astype(np.uint8)
        for x in range(2 << finest):
            put(finest, x, first // SIDE, block[:, x * SIDE:(x + 1) * SIDE])
        smaller = cv2.resize(block, (across // 2, SIDE // 2), interpolation=cv2.INTER_AREA)
        half[first // 2:(first + SIDE) // 2] = smaller.reshape(SIDE // 2, across // 2, bands)
        print(f"\r{100 * (first + SIDE) // down} %", end="", file=sys.stderr, flush=True)
    for level in range(finest - 1, -1, -1):
        for y in range(1 << level):
            for x in range(2 << level):
                put(level, x, y, half[y * SIDE:(y + 1) * SIDE, x * SIDE:(x + 1) * SIDE])
        half = cv2.resize(half, (half.shape[1] // 2, half.shape[0] // 2), interpolation=cv2.INTER_AREA).reshape(half.shape[0] // 2, half.shape[1] // 2, bands)
    return 4


def main():
    ask = argparse.ArgumentParser()
    ask.add_argument("name", choices=MAPS)
    ask.add_argument("--keep", default=".", help="where the sources are kept")
    ask = ask.parse_args()
    about = MAPS[ask.name]
    to = f"globecraft-{ask.name}.pmtiles"
    if "far" in about:
        # Read a row of tiles at a time, in large pieces, asked anew when one fails.
        for key, value in FAR_READING.items():
            os.environ.setdefault(key, value)
        sheet = Sheet("/vsicurl/" + about["far"])
    elif "hips" in about:
        sheet = Cutouts(about["hips"], about["level"], ask.keep)
    else:
        sheet = Sheet(fetch(about["file"], ask.keep), about.get("west", -180.0))
    archive = Archive(to)
    make = streamed_heights if "far" in about else heights if ask.name.startswith("heights") else picture
    kind = make(about, sheet, archive)
    archive.close(about["level"], kind, ask.name, about["credit"])
    print(to, os.path.getsize(to), "bytes", len(archive.entries), "tiles")


if __name__ == "__main__":
    main()
