#!/usr/bin/env python3
"""Makes crates/globecraft-render/assets/planets/globes/*.webp: the worlds as they are
drawn in the solar system view, 1,024 by 512 pixels, longitude 0 in the middle.

From the maps the globes themselves are drawn from (crates/globecraft-data/src/tiles/
worlds.rs: NASA Solar System Treks), the Earth from NASA GIBS (Blue Marble), all free to
use with the credit. Worlds whose map is grey take the tone they have there.

    python3 scripts/space_maps.py        (needs Pillow and numpy)
"""
import io
import re
import time
import urllib.request
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "crates/globecraft-render/assets/planets/globes"
AGENT = {"User-Agent": "GlobeCraft-build (+https://github.com/FireflyTheReal/GlobeCraft)"}
EARTH = (
    "https://gibs.earthdata.nasa.gov/wms/epsg4326/best/wms.cgi?SERVICE=WMS&REQUEST=GetMap&VERSION=1.3.0"
    "&LAYERS=BlueMarble_NextGeneration&CRS=EPSG:4326&BBOX=-90,-180,90,180&WIDTH=2048&HEIGHT=1024&FORMAT=image/jpeg"
)


def get(url):
    for wait in (2, 10, 30, 0):
        try:
            asked = urllib.request.Request(url, headers=AGENT)
            return urllib.request.urlopen(asked, timeout=120).read()
        except OSError:
            if not wait:
                raise
            time.sleep(wait)


def save(name, picture, side=(1024, 512)):
    picture = picture.convert("RGB").resize(side, Image.LANCZOS)
    path = OUT / f"{name}.webp"
    picture.save(path, quality=66, method=6)
    print(name, path.stat().st_size)


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    save("earth", Image.open(io.BytesIO(get(EARTH))))
    table = (ROOT / "crates/globecraft-data/src/tiles/worlds.rs").read_text()
    table = table[table.index("static WORLDS") : table.index("fn find(")]
    pattern = re.compile(
        r'Body::(\w+),\s*map\(\s*trek!\(\s*"(\w+)",\s*"([^"]+)",\s*"(\w+)"\s*\),\s*\d+,?\s*\),\s*(GREY|\[[^\]]+\])'
    )
    for body, folder, chart, kind, tone in pattern.findall(table):
        # Those have pictures of their own; Venus is seen by its clouds there.
        if body in ("Moon", "Mars", "Venus"):
            continue
        whole = Image.new("RGB", (2048, 1024))
        for y in range(4):
            for x in range(8):
                url = f"https://trek.nasa.gov/tiles/{folder}/EQ/{chart}/1.0.0/default/default028mm/2/{y}/{x}.{kind}"
                tile = Image.open(io.BytesIO(get(url))).convert("RGB")
                whole.paste(tile, (x * 256, y * 256))
        if tone != "GREY":
            tone = np.array([int(part) for part in tone.strip("[]").split(",")], float)
            light = np.asarray(whole.convert("L"), float)[..., None]
            tone = tone / (0.299 * tone[0] + 0.587 * tone[1] + 0.114 * tone[2])
            whole = Image.fromarray(np.clip(light * tone, 0, 255).astype(np.uint8))
        save(body.lower(), whole)


if __name__ == "__main__":
    main()
