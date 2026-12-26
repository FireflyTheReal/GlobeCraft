"""Builds the pictures of galaxies, nebulae and clusters the phone's sky shows zoomed in.

Run: python3 build_sky_pictures.py FEEDS PICTURES

`sky-pictures.tsv` says which picture an object of `deep-sky.tsv.gz` has: the object's
key, the picture's name in its archive, how wide it is cut (arcminutes; empty: by the
object's size); its credit and page are filled in here. FEEDS is a folder where the
archives' lists (`eso.jsonl`, `hubble.jsonl`, `noirlab.jsonl`) and pictures are kept, and
fetched when missing. PICTURES is `mobile/android/app/src/main/assets/sky`.

The archives (ESO, ESA/Hubble, NOIRLab) publish under CC BY 4.0 and tell where on the
sky a picture lies: each is turned north up, centred on its object, its background taken
off and its edge faded, to lie on the drawn sky. `sky-pictures.bin` holds them all, in the
table's order: how long each is (u32, little-endian), then the pictures (WebP). Left out: pictures from the Digitized Sky
Survey (their rights are not clear) and those in light the eye does not see."""
import gzip, json, math, os, re, struct, subprocess, sys, time, urllib.request
import cv2
import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
FEEDS = {
    "eso": "https://www.eso.org/public/images/d2d/",
    "hubble": "https://esahubble.org/images/d2d/",
    "noirlab": "https://noirlab.edu/public/images/d2d/",
}
AGENT = "GlobeCraft data build (https://github.com/FireflyTheReal/GlobeCraft)"
WIDEST_ARCMIN = 600.0
# Pictures wider than this get twice the pixels.
LARGE_ARCMIN = 90
SMALL_PX, LARGE_PX = 512, 1024
QUALITY = 78


def fetch_feed(name, to):
    page = 1
    with open(to + ".part", "w") as out:
        while True:
            asked = urllib.request.Request(f"{FEEDS[name]}?page={page}", headers={"User-Agent": AGENT})
            answer = json.load(urllib.request.urlopen(asked, timeout=90))
            for one in answer["Collections"]:
                out.write(json.dumps(one, ensure_ascii=False) + "\n")
            if not answer.get("Next") or not answer["Collections"]:
                break
            page += 1
            time.sleep(0.6)
    os.replace(to + ".part", to)


def pictures(folder):
    """Every picture that tells where it lies: its entry, its place, its files."""
    found = {}
    for name in ("noirlab", "eso", "hubble"):
        path = os.path.join(folder, name + ".jsonl")
        if not os.path.exists(path):
            fetch_feed(name, path)
        for line in open(path):
            one = json.loads(line)
            for asset in one["Assets"]:
                place = (asset.get("ObservationData") or {}).get("Spatial") or {}
                if place.get("Scale") and place.get("ReferenceValue"):
                    found[one["ID"]] = (one, place, {file["ResourceType"]: file for file in asset["Resources"]})
    return found


def plan(entry, place, files, wide, side):
    """How wide to cut it (arcminutes), into how many pixels, and which file has enough."""
    across, down = place["ReferenceDimension"]
    pixel = abs(place["Scale"][1]) * 60
    side = side or min(max(1.6 * wide, 0.6), max(across, down) * pixel, WIDEST_ARCMIN)
    side = max(side, min(across, down) * pixel / 2)
    size = LARGE_PX if side > LARGE_ARCMIN else SMALL_PX
    for kind in ("Small", "Large"):
        file = files.get(kind)
        if file and file["Dimensions"][0] * side / (across * pixel) >= size * 0.9:
            break
    else:
        file = files.get("Large") or files["Small"]
    return side, size, file["URL"]


def north_up(image, place, right_ascension, declination, side, size):
    """The square about a place of the sky, north up and east left; and how far each of
    its pixels is from the picture's edge."""
    high, broad = image.shape[:2]
    across, down = place["ReferenceDimension"]
    middle, pole = math.radians(right_ascension), math.radians(declination)
    steps = (np.arange(size) + 0.5) / size * 2 - 1
    reach = math.tan(math.radians(side / 120))
    east, north = np.broadcast_arrays(-steps[None, :] * reach, -steps[:, None] * reach)

    def axes(a, d):
        ahead = np.array([math.cos(d) * math.cos(a), math.cos(d) * math.sin(a), math.sin(d)])
        aside = np.array([-math.sin(a), math.cos(a), 0])
        return ahead, aside, np.cross(ahead, aside)

    ahead, aside, over = axes(middle, pole)
    towards = ahead + east[..., None] * aside + north[..., None] * over
    ahead, aside, over = axes(*(math.radians(angle) for angle in place["ReferenceValue"]))
    deep = towards @ ahead
    x, y = np.degrees(towards @ aside / deep), np.degrees(towards @ over / deep)
    turn = math.radians(place.get("Rotation") or 0)
    column = (x * math.cos(turn) + y * math.sin(turn)) / place["Scale"][0] + place["ReferencePixel"][0]
    row = (y * math.cos(turn) - x * math.sin(turn)) / place["Scale"][1] + place["ReferencePixel"][1]
    column = ((column - 0.5) * broad / across - 0.5).astype(np.float32)
    row = ((down - row + 0.5) * high / down - 0.5).astype(np.float32)
    smaller = (broad / across) * (side / 60 / size) / abs(place["Scale"][1])
    if smaller > 1.3:
        image = cv2.GaussianBlur(image, (0, 0), smaller * 0.42)
    square = cv2.remap(image, column, row, cv2.INTER_LINEAR, borderMode=cv2.BORDER_CONSTANT, borderValue=0)
    edge = np.minimum(np.minimum(column, broad - 1 - column), np.minimum(row, high - 1 - row)) / smaller
    return square.astype(np.float32), edge


def laid_on_black(square, edge):
    size = square.shape[0]
    inside = edge > 2
    assert inside.sum() > 100, "the picture does not show the object"
    ground = np.array([np.percentile(square[..., colour][inside], 12) for colour in range(3)])
    square = np.clip((square - ground) * 255 / (255 - ground), 0, 255)
    steps = (np.arange(size) + 0.5) / size * 2 - 1
    out = np.hypot(steps[None, :], steps[:, None])
    fade = np.clip((1 - out) / 0.28, 0, 1) * np.clip((edge - 2) / (size * 0.07), 0, 1)
    fade = fade * fade * (3 - 2 * fade)
    return (square * fade[..., None]).astype(np.uint8)


def plain(words):
    return " ".join(re.sub(r"<[^>]*>", "", words).split())


def main(folder, to):
    with gzip.open(os.path.join(HERE, "deep-sky.tsv.gz"), "rt") as table:
        objects = {fields[11]: fields for fields in (line.rstrip("\n").split("\t") for line in table)}
    known = pictures(folder)
    os.makedirs(to, exist_ok=True)
    os.makedirs(os.path.join(folder, "pics"), exist_ok=True)
    path = os.path.join(HERE, "sky-pictures.tsv")
    chosen = [line.rstrip("\n").split("\t") for line in open(path)]
    lines = []
    for key, name, side, *_ in chosen:
        _, _, right_ascension, declination, _, wide, *_ = objects[key]
        entry, place, files = known[name]
        assert "Attribution 4.0" in entry["Rights"], name
        side, size, url = plan(entry, place, files, float(wide or 0), float(side or 0))
        file = os.path.join(folder, "pics", name + ("-l" if "/large/" in url else "-s") + ".jpg")
        if not os.path.exists(file):
            subprocess.run(["curl", "-sSf", "-o", file, url], check=True)
        square = laid_on_black(*north_up(cv2.imread(file), place, float(right_ascension), float(declination), side, size))
        cv2.imwrite(os.path.join(to, key + ".webp"), square, [cv2.IMWRITE_WEBP_QUALITY, QUALITY])
        lines.append("\t".join([key, name, f"{side:.4g}", plain(entry["Credit"]), entry["ReferenceURL"]]))
    with open(path, "w") as out:
        out.write("\n".join(lines) + "\n")
    images = [open(os.path.join(to, line.split("\t")[0] + ".webp"), "rb").read() for line in lines]
    with open(os.path.join(HERE, "sky-pictures.bin"), "wb") as out:
        out.write(b"".join(struct.pack("<I", len(image)) for image in images) + b"".join(images))
    print(len(lines), "pictures")


if __name__ == "__main__":
    main(*sys.argv[1:])
