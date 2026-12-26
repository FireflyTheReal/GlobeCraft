"""Makes the maps of `crates/globecraft-render/assets/planets`: see its README.

Run: python3 scripts/planet_maps.py FOLDER

FOLDER holds what the README names: moon.tif, moon-heights.tif, mars.jpg,
jupiter_map_css_plus_juno_bj.png and 8k_saturn.jpg. Needs numpy and OpenCV."""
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

# Björn Jónsson's map, turned so that the Great Red Spot is where `close_up` expects it.
jupiter = smaller(read("jupiter_map_css_plus_juno_bj.png"), 2048)
write("jupiter.webp", np.roll(jupiter, -992, axis=1), 82)
# Tianwen-1's true colours: a cut of the whole (scripts/world_maps.py tells from where).
write("mars.webp", smaller(read("mars.jpg"), 2048), 80)
write("saturn.webp", smaller(read("8k_saturn.jpg"), 2048), 84)
