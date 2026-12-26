"""Makes the maps of `crates/globecraft-render/assets/planets`: see its README.

Run: python3 scripts/planet_maps.py FOLDER

FOLDER holds what the README names: moon.tif, moon-heights.tif, mars.jpg, jupiter.jpg and
saturn.jpg. Needs numpy and OpenCV."""
import os, sys
import cv2
import numpy as np

FROM = sys.argv[1]
TO = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../crates/globecraft-render/assets/planets")
MOON_RADIUS_M = 1_737_400
# The steepest slope told, and the gentle ones more finely: its root is kept.
STEEPEST = 0.6


def write(name, image, quality):
    cv2.imwrite(os.path.join(TO, name), image, [cv2.IMWRITE_WEBP_QUALITY, quality])


def smaller(image, wide):
    return cv2.resize(image, (wide, wide // 2), interpolation=cv2.INTER_AREA)


read = lambda name: cv2.imread(os.path.join(FROM, name), cv2.IMREAD_UNCHANGED)
write("moon.webp", smaller((read("moon.tif") / 257).astype(np.uint8), 4096), 78)

# Half metres; how steep the ground is towards the east (red) and the north (green).
heights = smaller(read("moon-heights.tif").astype(np.float32), 4096) * 0.5
rows = heights.shape[0]
latitude = np.radians(90 - (np.arange(rows) + 0.5) * 180 / rows)[:, None]
step = np.pi / rows * MOON_RADIUS_M
east = (np.roll(heights, -1, 1) - np.roll(heights, 1, 1)) / (2 * step * np.maximum(np.cos(latitude), 0.02))
north = np.zeros_like(heights)
north[1:-1] = (heights[:-2] - heights[2:]) / (2 * step)
told = lambda slope: np.clip(128 + 127 * np.sign(slope) * np.sqrt(np.minimum(abs(slope) / STEEPEST, 1)), 0, 255)
slopes = np.dstack([np.full_like(east, 128), told(north), told(east)]).astype(np.uint8)
write("moon-slopes.webp", slopes, 60)

write("jupiter.webp", smaller(read("jupiter.jpg"), 2048), 80)
# The mosaic of violet and red pictures, nearer to what the eye sees.
mars = read("mars.jpg").astype(np.float32) * np.array([0.72, 0.98, 1.22])
write("mars.webp", np.clip(mars, 0, 255).astype(np.uint8), 82)
# Saturn's bands are the same all round.
bands = cv2.GaussianBlur(read("saturn.jpg").astype(np.float32).mean(1, keepdims=True), (1, 9), 0)
write("saturn.webp", cv2.resize(bands.astype(np.uint8), (8, 512), interpolation=cv2.INTER_AREA), 95)
