#!/usr/bin/env python3
"""Makes crates/globecraft-render/assets/planets/globes/*.webp: every world but the Moon
and Mars (scripts/planet_maps.py) in one picture, longitude 0 in the middle, north up.

The solar system view draws its globes with them, a world's globe takes them where its maps
cannot be had, and the colours of Saturn's moons and Pluto are theirs. All free to use with
the credit (assets/planets/README.md has the sources).

    python3 scripts/world_pictures.py FOLDER [NAME ...]     (needs numpy and OpenCV)

FOLDER keeps what is downloaded.
"""
import concurrent.futures, os, sys, time, urllib.request
from pathlib import Path

os.environ["OPENCV_IO_MAX_IMAGE_PIXELS"] = str(1 << 40)
import cv2
import numpy as np

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "crates/globecraft-render/assets/planets/globes"
AGENT = {"User-Agent": "GlobeCraft-build (+https://github.com/FireflyTheReal/GlobeCraft)"}
FROM = Path(sys.argv[1])
ONLY = set(sys.argv[2:])
PIA = "https://assets.science.nasa.gov/content/dam/science/psd/photojournal/pia/pia"
JPL = "https://maps.jpl.nasa.gov/tmaps/pix/"
OPAL = "https://archive.stsci.edu/missions/hlsp/opal/cycle33/"
USGS = "https://asc-pds-services.s3.us-west-2.amazonaws.com/mosaic/"
CHARON = "https://pdssbn.astro.umd.edu/holdings/pds4-nh_derived-v4.0/plutosystem_composition/mosaic/nh_charon_color_mosaic.img"
EARTH = (
    "https://gibs.earthdata.nasa.gov/wms/epsg4326/best/wms.cgi?SERVICE=WMS&REQUEST=GetMap&VERSION=1.3.0"
    "&LAYERS=BlueMarble_NextGeneration&CRS=EPSG:4326&BBOX=-90,-180,90,180&WIDTH=2048&HEIGHT=1024&FORMAT=image/jpeg"
)
# What no spacecraft has seen, next to the mean of what is known.
UNSEEN = 0.62


def get(url, name=None):
    path = FROM / (name or url.rsplit("/", 1)[1])
    for wait in (2, 10, 30, 0):
        if path.exists() and path.stat().st_size:
            return path
        try:
            asked = urllib.request.Request(url, headers=AGENT)
            path.write_bytes(urllib.request.urlopen(asked, timeout=300).read())
        except OSError:
            if not wait:
                raise
            time.sleep(wait)
    return path


def read(path):
    picture = cv2.imread(str(path), cv2.IMREAD_COLOR)
    assert picture is not None, path
    return picture


def small(picture, wide=2048):
    return cv2.resize(picture, (wide, wide // 2), interpolation=cv2.INTER_AREA)


def half_turned(picture):
    return np.roll(picture, picture.shape[1] // 2, axis=1)


def save(name, picture, quality=70):
    if ONLY and name not in ONLY:
        return
    path = OUT / f"{name}.webp"
    cv2.imwrite(str(path), np.clip(np.round(picture), 0, 255).astype(np.uint8), [cv2.IMWRITE_WEBP_QUALITY, quality])
    print(name, picture.shape[1], path.stat().st_size, flush=True)


def wanted(name):
    return not ONLY or name in ONLY


def toned(picture, rgb):
    """A grey picture in one tone, as bright as it is."""
    light = picture.astype(np.float32) @ np.array([0.11, 0.59, 0.30], np.float32)
    tone = np.array(rgb[::-1], np.float32)
    return light[..., None] * tone / (tone @ np.array([0.11, 0.59, 0.30], np.float32))


def softened(picture, share):
    """Colours that reach into violet and infrared light, nearer to what the eye sees."""
    grey = picture.astype(np.float32).mean(axis=2, keepdims=True)
    return np.clip(grey + (picture - grey) * share, 0, 255).astype(np.uint8)


def with_unseen(picture, wide=2048):
    """The black of a map where nothing was seen in one plain tone."""
    seen = (picture.max(axis=2) > 6).astype(np.uint8)
    # Shadows are black too: only what hangs together over a wide stretch was not seen.
    count, parts, about, _ = cv2.connectedComponentsWithStats(1 - seen, connectivity=8)
    large = np.flatnonzero(about[:, cv2.CC_STAT_AREA] > picture.size / 3 / 300)
    dark = np.isin(parts, [part for part in large if part])
    colour = picture[~dark].mean(axis=0) * UNSEEN
    out = picture.astype(np.float32)
    out[dark] = colour
    return small(out, wide)


def trek(world, chart, kind, level=3):
    """A map of NASA's Solar System Treks put together from its tiles."""
    def tile(at):
        x, y = at
        url = f"https://trek.nasa.gov/tiles/{world}/EQ/{chart}/1.0.0/default/default028mm/{level}/{y}/{x}.{kind}"
        return at, read(get(url, f"{chart}-{level}-{y}-{x}.{kind}"))

    whole = np.zeros((256 << level, 512 << level, 3), np.uint8)
    places = [(x, y) for y in range(1 << level) for x in range(2 << level)]
    with concurrent.futures.ThreadPoolExecutor(4) as pool:
        for (x, y), picture in pool.map(tile, places):
            whole[y * 256 : (y + 1) * 256, x * 256 : (x + 1) * 256] = picture
    return whole


def clouds(path, rgb, contrast):
    """A planet of clouds in its true colour (Irwin et al. 2024) with Hubble's bands: those
    pictures are of near infrared light, and what lies in the dark is as its neighbours."""
    light = read(path).astype(np.float32).mean(axis=2)
    known = light > 0.55 * np.median(light[light > 8])
    rows = np.array([row[seen].mean() if seen.mean() > 0.97 else np.nan for row, seen in zip(light, known)])
    # The rims of what was seen are uneven.
    good = np.flatnonzero(~np.isnan(rows))
    good = good[(good > good[0] + 14 * (good[0] > 0)) & (good < good[-1] - 14 * (good[-1] < len(rows) - 1))]
    rows = np.interp(np.arange(len(rows)), good, rows[good])
    whole = ~np.isnan(np.where(known, 1, np.nan)) & np.isin(np.arange(len(rows)), good)[:, None]
    share = cv2.GaussianBlur(cv2.erode(whole.astype(np.float32), np.ones((25, 1))), (0, 0), 5)
    light = np.where(whole, light * share + rows[:, None] * (1 - share), rows[:, None])
    light = cv2.resize(light, (1024, 512), interpolation=cv2.INTER_CUBIC)
    light = cv2.GaussianBlur(light, (0, 0), 1.5)
    share = 1 + (light / light.mean() - 1) * contrast
    return share[..., None] * np.array(rgb[::-1], np.float32)


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    if wanted("earth"):
        save("earth", small(read(get(EARTH, "earth.jpg")), 1024), 66)

    for name, world, chart, kind, tone in (
        ("mercury", "Mercury", "Mercury_MESSENGER_MDIS_Basemap_MD3Color_Mosaic_Global_665m", "jpg", None),
        ("venus-radar", "Venus", "Venus_Magellan_C3-MDIR_Colorized_Global_Mosaic_4641m", "png", None),
        ("ceres", "Ceres", "CE_LAMO_G_00N_180E_EQU_CLR_scale.eq", "jpg", None),
        ("vesta", "Vesta", "VestaHAMOLAMOBlend.eq", "png", (134, 128, 122)),
        ("io", "Io", "Io_GalileoSSI_Voyager_Global_Mosaic_ClrMerge_1km", "png", None),
        ("europa", "Europa", "20150218_europa_global_map_20000x10000", "png", None),
        ("ganymede", "Ganymede", "Ganymede_Voyager_GalileoSSI_Global_ClrMosaic_1435m", "png", None),
        ("callisto", "Callisto", "Callisto_Voyager_GalileoSSI_global_mosaic_1km", "png", (134, 128, 119)),
        ("titan", "Titan", "TitanISS2018June.proj.scale", "jpg", (168, 128, 72)),
    ):
        if wanted(name):
            picture = with_unseen(trek(world, chart, kind), 1024)
            if name == "mercury":
                picture = softened(picture, 0.4)
            save(name, toned(picture, tone) if tone else picture, 72)

    # Paul Schenk's maps in violet, green and near infrared, from 0 degrees eastward.
    for name, number in (("dione", 34), ("enceladus", 35), ("iapetus", 36), ("mimas", 37), ("rhea", 38), ("tethys", 39)):
        if wanted(name):
            picture = read(get(f"{PIA}18/pia184{number}/PIA184{number}.jpg", f"{name}.jpg"))
            save(name, half_turned(softened(small(picture), 0.3)))

    if wanted("pluto"):
        save("pluto", half_turned(with_unseen(small(read(get(f"{PIA}11/pia11707/PIA11707.jpg")), 4096))))
    if wanted("triton"):
        picture = small(read(get(USGS + "Triton_Voyager2_ClrMosaic_GlobalFill_600m.tif")), 4096)
        # Its colours are stretched: a third of the way from grey is nearer to the eye.
        grey = picture.astype(np.float32).mean(axis=2, keepdims=True)
        soft = grey * np.array([0.93, 1.0, 1.05]) + (picture - grey) * 0.3
        soft[picture.max(axis=2) <= 6] = 0
        save("triton", with_unseen(np.clip(soft, 0, 255).astype(np.uint8)))
    if wanted("charon"):
        bands = np.memmap(get(CHARON, "charon.img"), "<f4", "r", shape=(4, 1904, 3808))
        # Near infrared twice, red, blue: red and blue, and green between them.
        red, blue = np.array(bands[2]), np.array(bands[3])
        known = (red > 0) & (blue > 0) & (red < 2) & (blue < 2)
        picture = np.stack([blue, 0.45 * blue + 0.55 * red, red], axis=2) * known[..., None]
        picture = np.clip((np.maximum(picture, 0) / 0.62) ** (1 / 1.6) * 255, 0, 255).astype(np.uint8)
        save("charon", with_unseen(picture))
    for name, number in (("ariel", 1), ("umbriel", 2), ("titania", 3), ("oberon", 4), ("miranda", 5)):
        if wanted(name):
            picture = read(get(f"{JPL}ura{number}vuu2.jpg"))
            # Umbriel is half as bright as Ariel; Titania and Oberon are a little red.
            light, tone = {"ariel": (1.25, (130, 128, 126)), "umbriel": (0.68, (128, 128, 128)), "titania": (1.0, (134, 128, 122)),
                           "oberon": (0.92, (136, 128, 121)), "miranda": (1.1, (128, 128, 129))}[name]
            save(name, toned(with_unseen(picture, 1440), tone) * light, 78)
    if wanted("uranus"):
        save("uranus", clouds(get(OPAL + "uranus/hlsp_opal_hst_wfc3-uvis_uranus-2025a_f657n-f547m-f467m_v1_globalmap.tif", "uranus.tif"), (176, 214, 219), 0.35), 101)
    if wanted("neptune"):
        save("neptune", clouds(get(OPAL + "neptune/hlsp_opal_hst_wfc3-uvis_neptune-2026a_f467m-f547m-f657n_v1_globalmap.tif", "neptune.tif"), (152, 190, 214), 0.5), 101)


if __name__ == "__main__":
    main()
