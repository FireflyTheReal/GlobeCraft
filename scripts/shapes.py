#!/usr/bin/env python3
"""Makes crates/globecraft-data/src/shapes.bin: the true shapes of moons, asteroids and
comets that are no balls, as spacecraft measured them.

    pip install numpy scipy spiceypy trimesh embreex fast-simplification opencv-python-headless
    python3 scripts/shapes.py FOLDER [NAME ...]

FOLDER keeps what is downloaded; with NAMEs only those are made anew, the others stay as they
are in the file. sbnarchive.psi.edu answers no scripts: load the files of Saturn's small moons
in a browser and put them into FOLDER.

Each is thinned out to some thousand triangles; how its ground lies there (the normals) is
taken from the full shape, how bright it is from a map where there is one, and how much of
the sky is open to it is worked out, so that the hollows are darker.

The file, deflated, for each body: its name (length, text), the radius of a ball as large
(f32, km), the length one stands for (f32, km), the counts of corners and triangles (u16);
then per corner its place (3 i16, 32,767 is one), its normal (3 i8), its brightness (u8);
then the triangles' corners (3 u16).
"""
import os, re, struct, sys, time, urllib.request, zlib
from pathlib import Path

os.environ["OPENCV_IO_MAX_IMAGE_PIXELS"] = str(1 << 40)
import cv2
import fast_simplification
import numpy as np
import spiceypy
import trimesh
from scipy.spatial import ConvexHull, cKDTree

FROM = Path(sys.argv[1])
TO = Path(__file__).resolve().parent.parent / "crates/globecraft-data/src/shapes.bin"
AGENT = {"User-Agent": "GlobeCraft-build (+https://github.com/FireflyTheReal/GlobeCraft)"}
NAIF = "https://naif.jpl.nasa.gov/pub/naif/"
PDS = "https://pdssbn.astro.umd.edu/holdings/"
USGS = "https://asc-pds-services.s3.us-west-2.amazonaws.com/mosaic/"
PSI = "https://sbnarchive.psi.edu/pds4/cassini/"
TREK = "https://trek.nasa.gov/tiles/Phobos/EQ/Base_Orthomosaik_MExLab/1.0.0/default/default028mm/2/{y}/{x}.png"

# Name, file, km a unit of it, triangles, map of its brightness and how far that counts.
SHAPES = [
    ("phobos", NAIF + "MEX/kernels/dsk/PHOBOS_K275_DLR_V02.BDS", 1, 14_000, "phobos", 0.8),
    ("deimos", NAIF + "MEX/kernels/dsk/DEIMOS_K005_THO_V02.BDS", 1, 9_000, None, 0),
    # Saturn Small Moon Shape Models V1.0 (P. Thomas), its plates written as an OBJ.
    ("hyperion", PSI + "saturn_satellite_shape_models_V1_0/data/hyperion_30k_plt.tab.obj", 1, 14_000, None, 0),
    *(
        (moon, PSI + f"saturn_satellite_shape_models_V1_0/data/{moon}_30k_plt.tab", 1, wanted, None, 0)
        for moon, wanted in (("janus", 9_000), ("epimetheus", 9_000), ("prometheus", 8_000), ("pandora", 8_000), ("helene", 7_000),
                             ("atlas", 6_000), ("pan", 6_000), ("telesto", 6_000), ("calypso", 6_000), ("daphnis", 4_000))
    ),
    # Weirich, Gaskell, Palmer, Domingue, Hare 2023, doi:10.26033/3k3c-5713.
    ("phoebe", PSI + "satellite-phoebe.cassini.shape-models-maps_V1_0/data/phoebe_128_o.obj", 1, 14_000, PSI + "satellite-phoebe.cassini.shape-models-maps_V1_0/data/phoebe_albedo_g.tif", 0.8),
    ("433", NAIF + "generic_kernels/dsk/asteroids/eros/near-a-msi-5-erosshape-v1_0_64q.bds", 1, 14_000, None, 0),
    ("25143", NAIF + "generic_kernels/dsk/asteroids/itokawa/hay_a_amica_5_itokawashape_v1_0_64q.bds", 1, 14_000, None, 0),
    ("101955", NAIF + "ORX/kernels/dsk/bennu_g_06370mm_alt_obj_0000n00000_v021.bds", 1, 14_000, USGS + "Bennu/Bennu_global_ShapeV20_GndControl_ROLOphase_ALBEDO_8bit_v6.tif", 0.8),
    ("99942", NAIF + "ORX/kernels/dsk/apophis_g_25000mm_rad_obj_0000n00000_v001.bds", 1, 4_000, None, 0),
    ("16", NAIF + "PSYCHE/kernels/dsk/psyche_shepard2021_k003_v1.bds", 1, 4_000, None, 0),
    ("52246", NAIF + "LUCY/kernels/dsk/lcy_donj_k548_iso20m_v10.bds", 1, 9_000, None, 0),
    ("21", NAIF + "ROSETTA/kernels/dsk/ROS_LU_K048_OSPCLAM_N_V1.BDS", 1, 12_000, None, 0),
    ("2867", PDS + "ro-a-osinac_osiwac-5-steins-shape-v1.0/data/steins_cart.wrl", 1, 9_000, None, 0),
    ("65803", PDS + "pds4-dart_shapemodel-v1.0/data_derived_didymos_model_v003/didymos_g_1165mm_spc_obj_0000n00000_v003.obj", 1, 9_000, None, 0),
    ("dimorphos", PDS + "pds4-dart_shapemodel-v1.0/data_derived_dimorphos_model_v004/dimorphos_g_0243mm_spc_obj_0000n00000_v004.obj", 1, 12_000, None, 0),
    ("486958", PDS + "pds4-nh_derived-v4.0/arrokoth_shapemodel_porter2024/arrokoth_porter_2024_v01.obj", 1, 12_000, None, 0),
    ("67P", NAIF + "ROSETTA/kernels/dsk/ROS_CG_K048_OMSDLAM_N_V1.BDS", 1, 18_000, None, 0),
    ("9P", PDS + "dif-c-hriv_its_mri-5-tempel1-shape-v2.0/data/tempel1_2012_cart.wrl", 1, 9_000, None, 0),
    ("103P", PDS + "dif-c-hriv_mri-5-hartley2-shape-v1.0/data/hartley2_2012_cart.wrl", 1, 9_000, None, 0),
]


def get(url, name=None):
    path = FROM / (name or url.rsplit("/", 1)[1])
    for wait in (2, 5, 20, 0):
        if path.exists():
            return path
        try:
            path.write_bytes(urllib.request.urlopen(urllib.request.Request(url, headers=AGENT), timeout=600).read())
        except OSError:
            if not wait:
                raise
            time.sleep(wait)
    return path


def sewn_anew(places):
    """The models of Saturn's small moons are sewn together wrongly along the equator: folded
    needles, which showed as streaks (Julien, 28 Dec 2026). Their corners are right, each
    the only one in its direction from the middle: seen from there they are joined anew."""
    ways = places / np.linalg.norm(places, axis=1, keepdims=True)
    plates = ConvexHull(ways).simplices
    assert len(np.unique(plates)) == len(places)
    a, b, c = (ways[plates[:, k]] for k in range(3))
    inward = np.einsum("ij,ij->i", np.cross(b - a, c - a), a) < 0
    plates[inward] = plates[inward][:, ::-1]
    return places, plates


def read(path):
    """Corners (km) and triangles."""
    kind = path.suffix.lower()
    if kind == ".bds":
        handle = spiceypy.dasopr(str(path))
        piece = spiceypy.dlabfs(handle)
        corners, triangles = spiceypy.dskz02(handle, piece)
        places = np.vstack([spiceypy.dskv02(handle, piece, 1 + at, min(100_000, corners - at)) for at in range(0, corners, 100_000)])
        plates = np.vstack([spiceypy.dskp02(handle, piece, 1 + at, min(100_000, triangles - at)) for at in range(0, triangles, 100_000)])
        spiceypy.dascls(handle)
        return places, plates - 1
    text = path.read_text("utf8", "replace")
    if kind == ".tab":
        # How many corners and triangles, then these, then those.
        rows = [line.split() for line in text.splitlines()]
        return sewn_anew(np.array(rows[1 : int(rows[0][0]) + 1], float))
    if kind == ".obj":
        places = np.array([line.split()[1:4] for line in text.splitlines() if line.startswith("v ")], float)
        plates = np.array([[part.split("/")[0] for part in line.split()[1:4]] for line in text.splitlines() if line.startswith("f ")], int)
        return places, plates - 1
    text = re.sub("#.*", "", text)
    number = r"[-+]?\d*\.?\d+(?:[eE][-+]?\d+)?"
    points = re.search(r"point\s*\[(.*?)\]", text, re.S)[1]
    places = np.array(re.findall(number, points), float).reshape(-1, 3)
    index = np.array(re.findall(r"-?\d+", re.search(r"coordIndex\s*\[(.*?)\]", text, re.S)[1]), int)
    return places, index.reshape(-1, 4)[:, :3]


def brightness_map(name):
    """A map from 180 degrees west, its mean 1."""
    if name == "phobos":
        rows = []
        for y in range(4):
            tiles = [cv2.imread(str(get(TREK.format(x=x, y=y), f"phobos-{y}-{x}.png")), cv2.IMREAD_GRAYSCALE) for x in range(8)]
            rows.append(np.hstack(tiles))
        picture = np.vstack(rows)
    else:
        import rasterio
        with rasterio.open(get(name)) as data:
            picture = data.read(1, out_shape=(1024, 2048))
            around = (data.crs.to_dict() if data.crs else {}).get("lon_0", 0)
            picture = np.roll(picture, round(around / 360 * 2048), axis=1)
    picture = cv2.GaussianBlur(picture.astype(np.float32), (0, 0), 2)
    return picture / np.median(picture[picture > 0])


def shape(name, url, unit, wanted, chart, share):
    places, plates = read(get(url))
    places = places * unit
    full = trimesh.Trimesh(places, plates, process=True)
    if full.volume < 0:
        full.invert()
    radius = (abs(full.volume) * 3 / 4 / np.pi) ** (1 / 3)
    corners, triangles = np.asarray(full.vertices), np.asarray(full.faces)
    if len(triangles) > wanted:
        corners, triangles = fast_simplification.simplify(corners.astype(np.float32), triangles.astype(np.int32), target_count=wanted)
    thin = trimesh.Trimesh(corners, triangles, process=False)
    # The ground of the full shape over about what a triangle covers.
    tree = cKDTree(full.vertices)
    near = tree.query(corners, k=max(1, min(12, len(full.faces) // len(triangles))))[1].reshape(len(corners), -1)
    normals = np.asarray(full.vertex_normals)[near].sum(axis=1)
    normals /= np.linalg.norm(normals, axis=1, keepdims=True)
    # How much of the sky each corner sees, the light from straight above counting most.
    turn = np.pi * (3 - np.sqrt(5))
    n = np.arange(160) + 0.5
    up = 1 - n / 80
    sky = np.stack([np.sqrt(1 - up**2) * np.cos(turn * n), np.sqrt(1 - up**2) * np.sin(turn * n), up], axis=1)
    lit, whole = np.zeros(len(corners)), np.zeros(len(corners))
    start = corners + normals * radius * 0.004
    for way in sky:
        straight = normals @ way
        ahead = straight > 0.05
        free = ~thin.ray.intersects_any(start[ahead], np.repeat(way[None], ahead.sum(), 0))
        lit[ahead] += straight[ahead] * free
        whole[ahead] += straight[ahead]
    light = 0.35 + 0.65 * lit / np.maximum(whole, 1e-9)
    if chart:
        picture = brightness_map(chart)
        lon, lat = np.arctan2(corners[:, 1], corners[:, 0]), np.arcsin(corners[:, 2] / np.linalg.norm(corners, axis=1))
        i = ((lon / 2 / np.pi + 0.5) * picture.shape[1]).astype(int) % picture.shape[1]
        j = np.clip(((0.5 - lat / np.pi) * picture.shape[0]).astype(int), 0, picture.shape[0] - 1)
        light *= 1 + (np.clip(picture[j, i], 0.4, 1.7) - 1) * share
    light = np.clip(light * 170, 0, 255)
    reach = np.abs(corners).max()
    assert len(corners) < 65_536 and len(triangles) < 65_536
    print(f"{name}: {len(plates)} to {len(triangles)} triangles, {radius:.4g} km, reaches {reach:.4g} km, light {light.min():.0f} to {light.max():.0f}")
    out = bytes([len(name)]) + name.encode() + struct.pack("<ffHH", radius, reach, len(corners), len(triangles))
    # Column by column: alike stands beside alike.
    out += np.round(corners / reach * 32_767).astype("<i2").T.tobytes()
    out += np.round(normals * 127).astype(np.int8).T.tobytes()
    out += np.round(light).astype(np.uint8).tobytes()
    order = np.argsort(triangles.min(axis=1))
    return out + triangles[order].astype("<u2").T.tobytes()


def there():
    """What the file holds now, by name."""
    raw, at, kept = zlib.decompress(TO.read_bytes(), -15), 0, {}
    while at < len(raw):
        long = raw[at]
        points, triangles = struct.unpack_from("<HH", raw, at + 9 + long)
        end = at + 13 + long + points * 10 + triangles * 6
        kept[raw[at + 1 : at + 1 + long].decode()] = raw[at:end]
        at = end
    return kept


def main():
    names = sys.argv[2:]
    kept = there() if names else {}
    raw = b"".join(shape(*one) if one[0] in names or not names else kept[one[0]] for one in SHAPES)
    squeeze = zlib.compressobj(9, zlib.DEFLATED, -15, 9)
    packed = squeeze.compress(raw) + squeeze.flush()
    TO.write_bytes(packed)
    print(len(raw), len(packed))


if __name__ == "__main__":
    main()
