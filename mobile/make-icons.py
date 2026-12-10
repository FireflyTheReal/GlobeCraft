#!/usr/bin/env python3
"""Makes the phone apps' icons from the brand kit (assets/branding/globecraft).

Android: three adaptive icons on the brand's paper (the manifest's IconGlobe,
IconFlower and IconMac aliases, picked in Settings › App icon):
  - Globe: the Windows icon (round Limit mark), filling the launcher's mask.
  - Flower: the Bloom mark.
  - Mac: the macOS icon's tile.
iOS: the macOS icon's tile, full bleed (iOS cuts its own corners).

Needs rsvg-convert and Pillow. Run from anywhere: python3 mobile/make-icons.py
"""
import pathlib
import subprocess
import tempfile

from PIL import Image

ROOT = pathlib.Path(__file__).resolve().parent.parent
BRAND = ROOT / "assets/branding/globecraft"
RES = ROOT / "mobile/android/app/src/main/res"
IOS = ROOT / "mobile/ios/GlobeCraft/Assets.xcassets/AppIcon.appiconset/AppIcon-1024.png"
PAPER = (0xE9, 0xED, 0xF1)
DENSITIES = {"mdpi": 1, "hdpi": 1.5, "xhdpi": 2, "xxhdpi": 3, "xxxhdpi": 4}
# Adaptive layers are 108 dp; launchers show the middle 72 dp (66 dp always).
SHARES = {"round": 72 / 108, "bloom": 60 / 108, "mac": 72 / 108}


def render(svg: pathlib.Path, out: pathlib.Path) -> Image.Image:
    subprocess.run(["rsvg-convert", "-w", "1024", "-h", "1024", str(svg), "-o", str(out)], check=True)
    art = Image.open(out).convert("RGBA")
    return art.crop(art.getbbox())


def layer(art: Image.Image, share: float, px: int) -> Image.Image:
    side = round(px * share)
    scale = side / max(art.size)
    art = art.resize((max(1, round(art.width * scale)), max(1, round(art.height * scale))), Image.LANCZOS)
    out = Image.new("RGBA", (px, px), (0, 0, 0, 0))
    out.paste(art, ((px - art.width) // 2, (px - art.height) // 2), art)
    return out


def main() -> None:
    with tempfile.TemporaryDirectory() as tmp:
        tmp = pathlib.Path(tmp)
        arts = {
            "round": render(BRAND / "app-icon/globecraft-app-round-light.svg", tmp / "round.png"),
            "bloom": render(BRAND / "logo/globecraft-bloom-mark-light.svg", tmp / "bloom.png"),
            "mac": render(BRAND / "app-icon/globecraft-app-mac-light.svg", tmp / "mac.png"),
        }
    for name, share in SHARES.items():
        for folder, density in DENSITIES.items():
            px = round(108 * density)
            layer(arts[name], share, px).save(RES / f"mipmap-{folder}/ic_launcher_{name}_fg.png")
    tile = arts["mac"].resize((1024, 1024), Image.LANCZOS)
    ios = Image.new("RGB", (1024, 1024), PAPER)
    ios.paste(tile, (0, 0), tile)
    ios.save(IOS)


if __name__ == "__main__":
    main()
