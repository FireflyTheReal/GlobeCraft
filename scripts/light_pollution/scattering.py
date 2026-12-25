"""How bright a light on the ground makes the sky straight up over a place `d` km away
(Garstang 1986): what it sends up is scattered once, by the air's molecules and its
haze, over the place looked up from. A clear night: 0.33 magnitudes of extinction."""
import numpy as np

EARTH_KM = 6371.0
AIR_DEPTH, AIR_SCALE_KM = 0.095, 8.0
HAZE_DEPTH, HAZE_SCALE_KM = 0.21, 1.4
HAZE_FORWARD, HAZE_SCATTERED = 0.7, 0.95


def lambert(up):
    """An even glow, less to the side: `up` is the sine of the ray's height."""
    return up / np.pi


def brightness(distances_km, emission):
    """For each km² of ground sending up one unit (nW/cm²/sr), in units of its own:
    `CALIBRATION` in build.py makes them mcd/m²."""
    heights = np.geomspace(0.005, 40, 500)
    steps = np.gradient(heights)
    away = np.atleast_1d(distances_km)[:, None]
    # The light stands this far under the watcher's level: the Earth is round.
    drop = away**2 / (2 * EARTH_KM)
    rise = heights + drop
    ray = np.sqrt(away**2 + rise**2)
    up = rise / ray
    seen = heights > drop
    depth = lambda whole, scale: whole * (1 - np.exp(-heights / scale))
    down = depth(AIR_DEPTH, AIR_SCALE_KM) + depth(HAZE_DEPTH, HAZE_SCALE_KM)
    slant = down / np.maximum(up, 1e-3)
    # Scattered from its way up into the way down.
    turned = -up
    g = HAZE_FORWARD
    by_air = 3 / (16 * np.pi) * (1 + turned**2)
    by_haze = (1 - g * g) / (4 * np.pi * (1 + g * g - 2 * g * turned) ** 1.5)
    scattered = AIR_DEPTH / AIR_SCALE_KM * np.exp(-heights / AIR_SCALE_KM) * by_air
    scattered = scattered + HAZE_SCATTERED * HAZE_DEPTH / HAZE_SCALE_KM * np.exp(-heights / HAZE_SCALE_KM) * by_haze
    through = np.exp(-np.minimum(slant, 50) - down)
    return (seen * emission(up) / ray**2 * through * scattered * steps).sum(1)
