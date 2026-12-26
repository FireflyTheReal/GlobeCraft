"""Builds `deep-stars.bin.gz`: the stars too faint for the eye that show when the night
sky is drawn nearer, by cells of the sky.

Run: python3 build_deep_stars.py athyg_v32-1.csv.gz athyg_v32-2.csv.gz

The sky is cut into bands of CELL_DEG in declination, from the south, each into as many
cells round from right ascension 0 as keep them about as wide. The file: how many stars
each cell has (u16, little-endian), then the stars, cell by cell and the brightest
first, STAR_BYTES each: how far into the cell along right ascension and declination
(u16 each, the whole cell being 65,536), the magnitude (u8, MAGNITUDE_STEP from
BRIGHTEST) and the colour index B-V (u8, COLOUR_STEP from REDDEST_BLUE)."""
import csv, gzip, math, struct, sys

CELL_DEG = 4.0
BRIGHTEST, FAINTEST = 6.5, 10.5
MAGNITUDE_STEP = 0.02
BLUEST, COLOUR_STEP = -0.5, 0.015
NO_COLOUR = 0.5

bands = int(180 / CELL_DEG)


def cells_in(band):
    middle = -90 + (band + 0.5) * CELL_DEG
    return max(1, round(360 / CELL_DEG * math.cos(math.radians(middle))))


first = [0]
for band in range(bands):
    first.append(first[-1] + cells_in(band))
cells = [[] for _ in range(first[-1])]

# The stars of `stars.tsv.gz` are told apart by being brighter there: by position here.
known = {}
with gzip.open("stars.tsv.gz", "rt") as file:
    for line in file:
        fields = line.split("\t")
        ascension, declination = float(fields[1]), float(fields[2])
        known.setdefault((round(ascension * 20), round(declination * 20)), []).append(
            (ascension, declination, float(fields[3])))


def is_known(ascension, declination, magnitude):
    column, row = round(ascension * 20), round(declination * 20)
    wide = max(math.cos(math.radians(declination)), 0.01)
    for x in range(column - 2, column + 3):
        for y in (row - 1, row, row + 1):
            for a, d, m in known.get((x, y), []):
                if math.hypot((a - ascension) * wide, d - declination) < 0.006 and abs(m - magnitude) < 0.6:
                    return True
    return False


kept = 0
header = None
for path in sys.argv[1:3]:
    with gzip.open(path, "rt") as file:
        for row in csv.reader(file):
            if row[0] == "id":
                header = {name: place for place, name in enumerate(row)}
                continue
            magnitude = row[header["mag"]]
            if not magnitude or not BRIGHTEST - 0.5 < float(magnitude) <= FAINTEST:
                continue
            magnitude = float(magnitude)
            ascension = float(row[header["ra"]]) * 15 % 360
            declination = float(row[header["dec"]])
            if magnitude < 7.5 and is_known(ascension, declination, magnitude):
                continue
            colour = row[header["ci"]]
            colour = float(colour) if colour else NO_COLOUR
            band = min(int((declination + 90) / CELL_DEG), bands - 1)
            across = ascension / 360 * cells_in(band)
            column = min(int(across), cells_in(band) - 1)
            up = (declination + 90) / CELL_DEG - band
            cells[first[band] + column].append((
                max(0, min(255, round((magnitude - BRIGHTEST) / MAGNITUDE_STEP))),
                min(65535, int((across - column) * 65536)), min(65535, int(up * 65536)),
                max(0, min(255, round((colour - BLUEST) / COLOUR_STEP)))))
            kept += 1
out = bytearray()
for cell in cells:
    out += struct.pack("<H", len(cell))
for cell in cells:
    for magnitude, x, y, colour in sorted(cell):
        out += struct.pack("<HHBB", x, y, magnitude, colour)
with open("deep-stars.bin.gz", "wb") as file:
    file.write(gzip.compress(bytes(out), 9, mtime=0))
print(kept, "stars,", len(cells), "cells,", max(map(len, cells)), "in the fullest")
