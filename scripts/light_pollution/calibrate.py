"""Fits build.py's CALIBRATION: the map's model against the sky measured on clear nights
without a moon. Run: python3 calibrate.py nightlights.tif"""
import sys

import numpy as np
import rasterio
from rasterio.windows import Window
from scattering import brightness, lambert
from scipy.optimize import least_squares

# Magnitudes a square arcsecond straight up. The Austrian ones: the state of Upper
# Austria's stations (Posch, Binder and Puschnig 2018, JQSRT 211, 144-165).
MEASURED = """LSM 48.3053 14.2828 19.2
LGO 48.3053 14.3083 19.0
LSW 48.2933 14.2683 19.5
STY 48.0492 14.4422 20.3
STW 48.2886 14.3536 19.7
TRA 48.2356 14.2531 19.8
WEL 48.1564 14.0247 19.4
BRA 48.2611 13.0447 20.2
GRI 48.2344 13.8258 20.2
FRE 48.5092 14.5019 20.2
MAT 48.0972 13.1517 20.8
PAS 48.2586 14.2100 20.1
VOE 48.0058 13.6453 20.4
BOD 47.7919 14.3939 21.8
FEU 47.8158 13.7208 21.8
GIS 48.3842 14.2531 21.3
GRU 48.5306 14.5750 21.6
KID 48.4419 14.2739 21.6
KRI 47.5231 13.6933 21.9
LOS 47.9061 14.4111 21.8
MUN 48.4792 13.5581 21.2
ULI 48.7056 13.9456 21.6
ZOE 47.8383 14.4411 21.9
STECHLIN 53.143 13.028 21.6
ZAGREB 45.829 15.98 18.2"""
MCD_AT_ZERO = 1.08e8
KM_PER_DEG, REACH_KM = 111.195, 250.0


def light_over(lights, latitude, longitude):
    """The model's brightness there, not yet calibrated: every light within reach."""
    cell = abs(lights.transform.e)
    row, column = lights.index(longitude, latitude)
    down = int(REACH_KM / KM_PER_DEG / cell)
    aside = int(down / np.cos(np.radians(latitude)))
    window = Window(column - aside, row - down, 2 * aside + 1, 2 * down + 1)
    seen = np.maximum(lights.read(1, window=window).astype(float), 0)
    latitudes = lights.transform.f - (np.arange(row - down, row + down + 1) + 0.5) * cell
    longitudes = lights.transform.c + (np.arange(column - aside, column + aside + 1) + 0.5) * cell
    y = (latitudes - latitude)[:, None] * KM_PER_DEG
    narrow = np.cos(np.radians((latitudes + latitude) / 2))[:, None]
    x = (longitudes - longitude)[None] * KM_PER_DEG * narrow
    away = np.hypot(x, y)
    areas = (cell * KM_PER_DEG) ** 2 * np.cos(np.radians(latitudes))[:, None]
    known = np.geomspace(0.05, 260, 400)
    logs = np.log(known), np.log(brightness(known, lambert) + 1e-30)
    weights = np.exp(np.interp(np.log(np.maximum(away, 0.05)), *logs)) * (away < REACH_KM)
    points = (np.arange(9) - 4) / 9 * cell * KM_PER_DEG
    for i, j in np.argwhere(away < 1.2):
        near = np.hypot(x[i, j] + points[None] * narrow[i, 0], y[i, 0] + points[:, None])
        weights[i, j] = np.exp(np.interp(np.log(np.maximum(near, 0.05)), *logs)).mean()
    return (seen * weights * areas).sum()


lights = rasterio.open(sys.argv[1])
places = [line.split() for line in MEASURED.splitlines()]
light = np.array([light_over(lights, float(place[1]), float(place[2])) for place in places])
measured = np.array([float(place[3]) for place in places])
natural = lambda magnitudes: MCD_AT_ZERO * 10 ** (-0.4 * magnitudes)
model = lambda p: -2.5 * np.log10((np.exp(p[0]) * light + natural(p[1])) / MCD_AT_ZERO)
fit = least_squares(lambda p: model(p) - measured, [np.log(10), 21.95], loss="soft_l1", f_scale=0.2)
off = model(fit.x) - measured
for place, is_so, says in zip(places, measured, model(fit.x)):
    print(f"{place[0]:9} measured {is_so:.1f}  model {says:.2f}  {says - is_so:+.2f}")
print(f"CALIBRATION {np.exp(fit.x[0]):.3f}, natural sky {fit.x[1]:.2f} mag, rms {off.std():.2f}, median off {np.median(abs(off)):.2f}")
