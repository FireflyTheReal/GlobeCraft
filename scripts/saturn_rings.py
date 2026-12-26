#!/usr/bin/env python3
"""How dense Saturn's rings are, from the inside out: crates/globecraft-core/src/saturn-rings.bin.

The middle of six occultations of the star Beta Centauri which Cassini's ultraviolet
spectrograph watched (NASA PDS Ring-Moon Systems Node, volume COUVIS_8001: Colwell et al.;
public domain), each a normal optical depth every 10 km. Written: SAMPLES values from FROM
to TO km, each the mean transparency of its width as an optical depth in thousandths (u16).

    python3 scripts/saturn_rings.py
"""
import io, pathlib, urllib.request
import numpy as np

FOLDER = "https://pds-rings.seti.org/holdings/volumes/COUVIS_8xxx/COUVIS_8001/data"
SEEN = ["2008_231_BETCEN_I", "2008_260_BETCEN_I", "2008_290_BETCEN_I", "2008_343_BETCEN_I",
        "2009_031_BETCEN_I", "2009_065_BETCEN_E"]
AGENT = "GlobeCraft-build (+https://github.com/FireflyTheReal/GlobeCraft)"
FROM, TO, SAMPLES = 74_400.0, 140_600.0, 2_048
# What the star's light still showed: beyond it only "opaque" is known.
MOST = 6.0

step = 10.0
fine = np.arange(FROM + step / 2, TO, step)
seen = []
for name in SEEN:
    ask = urllib.request.Request(f"{FOLDER}/UVIS_HSP_{name}_TAU10KM.TAB", headers={"User-Agent": AGENT})
    table = np.genfromtxt(io.BytesIO(urllib.request.urlopen(ask, timeout=120).read()), delimiter=",")
    known = table[:, 3] > -1  # the signal; -1 where there is none
    seen.append(np.interp(fine, table[known, 0], table[known, 4], left=np.nan, right=np.nan))
depth = np.clip(np.nanmedian(np.stack(seen), axis=0), 0.0, MOST)
# The noise of the empty places is not a ring.
depth[depth < 0.004] = 0.0
edges = np.linspace(FROM, TO, SAMPLES + 1)
through = np.concatenate([[0.0], np.cumsum(np.exp(-depth))])
at = np.interp(edges, np.arange(len(through)) * step + FROM, through)
mean = -np.log(np.clip(np.diff(at) / (np.diff(edges) / step), 1e-9, 1.0))
to = pathlib.Path(__file__).resolve().parent.parent / "crates/globecraft-core/src/saturn-rings.bin"
to.write_bytes(np.round(np.clip(mean, 0, MOST) * 1000).astype("<u2").tobytes())
print(to.stat().st_size, "bytes; optical depth", {km: round(float(np.interp(km, edges[:-1], mean)), 2) for km in (80_000, 95_000, 105_000, 114_000, 120_000, 128_000, 133_580, 135_000, 138_000, 140_220)})
