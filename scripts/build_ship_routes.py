#!/usr/bin/env python3
"""Builds the two bundled files the selected ship's voyage is worked out with
(`crates/globecraft-data/src/vessels/`):

* `sea.bin.gz`: a tenth-of-a-degree map of where ships can sail (one bit a cell, rows
  from the north, columns from 180° W), from Natural Earth's 1:10m land and 1:50m lakes
  (public domain), with the straits, rivers and locks too narrow for it opened. Canals
  with a size limit (Panama, Suez, Kiel) are opened in `sea_route.rs` instead.
* `ports.tsv.gz`: places with a UN/LOCODE by the sea or with a port: code, whether it is
  a port, how many Wikipedias and such tell of it (how well known it is), latitude, longitude, and the name in English, German, Spanish, French,
  Portuguese and Japanese (empty: as in English). From Wikidata (CC0).

    python3 scripts/build_ship_routes.py land.geojson lakes.geojson ports.geojson

`land` and `lakes` are nvkelso/natural-earth-vector's ne_10m_land and ne_50m_lakes,
`ports` its ne_10m_ports. Needs Pillow, numpy and the network (query.wikidata.org).
"""
import csv, gzip, io, json, math, pathlib, sys, time, urllib.parse, urllib.request
from collections import deque

import numpy as np
from PIL import Image, ImageDraw

OUT = pathlib.Path(__file__).parent.parent / "crates/globecraft-data/src/vessels"
COLUMNS, ROWS, FINE = 3600, 1800, 4
AGENT = "GlobeCraft/0.6.0 (https://github.com/FireflyTheReal/GlobeCraft)"
LAKES = {"Lake Superior", "Lake Michigan", "Lake Huron", "Lake Erie", "Lake Ontario",
         "Lake Saint Clair", "Lake St. Clair"}

# Ways too narrow for a cell of 11 km, as (latitude, longitude) corners.
OPEN = {
    "Bosphorus": [(41.35, 29.2), (41.1, 29.07), (40.85, 28.95)],
    "Dardanelles": [(40.55, 27.1), (40.4, 26.7), (40.2, 26.4), (40.0, 26.1)],
    "Gibraltar": [(35.95, -6.2), (35.95, -5.5), (36.05, -5.0)],
    "Oresund": [(56.3, 12.4), (56.05, 12.65), (55.7, 12.75), (55.4, 12.7), (55.2, 12.6)],
    "Great Belt": [(56.2, 11.1), (55.7, 10.85), (55.35, 10.98), (54.9, 10.8), (54.5, 10.9), (54.5, 11.6), (54.6, 12.3)],
    "Little Belt": [(55.7, 10.1), (55.5, 9.75), (55.2, 9.8), (54.9, 10.1)],
    "Messina": [(38.45, 15.75), (38.25, 15.63), (38.0, 15.5)],
    "Bonifacio": [(41.3, 8.8), (41.3, 9.3), (41.3, 9.7)],
    "Singapore": [(1.45, 103.0), (1.2, 103.5), (1.18, 103.8), (1.28, 104.2), (1.4, 104.7)],
    "Malacca": [(5.5, 98.0), (3.0, 100.7), (2.0, 102.0), (1.45, 103.0)],
    "Sunda": [(-6.6, 104.8), (-6.0, 105.7), (-5.6, 106.1)],
    "Lombok": [(-9.2, 115.7), (-8.5, 115.8), (-8.0, 115.9)],
    "Bab el Mandeb": [(13.3, 43.0), (12.65, 43.3), (12.3, 43.8)],
    "Hormuz": [(26.2, 55.6), (26.6, 56.5), (25.8, 56.9)],
    "Torres": [(-10.6, 141.5), (-10.55, 142.1), (-10.4, 142.7), (-9.9, 143.4)],
    "Kanmon": [(33.95, 130.6), (33.95, 130.95), (33.9, 131.3)],
    "Naruto and Kii": [(33.7, 134.9), (34.3, 135.0), (34.5, 135.2)],
    "Akashi": [(34.5, 135.2), (34.62, 135.0), (34.6, 134.6), (34.4, 134.1), (34.3, 133.6), (34.15, 133.1), (34.0, 132.6), (33.8, 132.2), (33.8, 131.5), (33.9, 131.3)],
    "Korea south": [(34.2, 126.0), (34.2, 127.5), (34.8, 128.8)],
    "Magellan": [(-52.4, -68.4), (-52.6, -69.8), (-52.9, -70.6), (-53.6, -70.9), (-53.85, -71.6), (-53.5, -72.6), (-53.1, -73.4), (-52.7, -74.8)],
    "Kerch": [(45.6, 36.6), (45.3, 36.55), (44.9, 36.5)],
    "Skagerrak": [(57.9, 10.7), (57.3, 11.3), (56.6, 11.6), (56.2, 11.1)],
    "Turku": [(60.0, 21.0), (60.2, 21.8), (60.4, 22.2)],
    "Stockholm": [(59.6, 19.4), (59.4, 18.8), (59.35, 18.2)],
    "Elbe": [(54.0, 8.3), (53.9, 8.7), (53.87, 9.1), (53.65, 9.5), (53.55, 9.9)],
    "Weser": [(53.9, 8.0), (53.6, 8.5), (53.3, 8.5), (53.12, 8.7)],
    "Jade": [(53.9, 7.9), (53.55, 8.15)],
    "Ems": [(53.65, 6.4), (53.4, 6.95), (53.35, 7.2)],
    "Scheldt": [(51.5, 3.2), (51.4, 3.6), (51.38, 4.0), (51.35, 4.25), (51.25, 4.35)],
    "Ghent": [(51.4, 3.8), (51.2, 3.8), (51.08, 3.75)],
    "Maas": [(52.0, 3.8), (51.98, 4.1), (51.9, 4.45)],
    "IJ": [(52.47, 4.4), (52.42, 4.8)],
    "Thames": [(51.6, 1.4), (51.5, 0.9), (51.48, 0.4), (51.5, 0.05)],
    "Medway": [(51.45, 0.75), (51.4, 0.55)],
    "Humber": [(53.55, 0.3), (53.65, -0.15), (53.72, -0.35), (53.7, -0.85)],
    "Tees": [(54.7, -1.0), (54.6, -1.2)],
    "Southampton": [(50.5, -1.2), (50.75, -1.2), (50.9, -1.42)],
    "Bristol": [(51.35, -3.6), (51.5, -2.75)],
    "Mersey": [(53.5, -3.4), (53.42, -3.0), (53.32, -2.8)],
    "Clyde": [(55.4, -5.0), (55.75, -4.95), (55.95, -4.75)],
    "Forth": [(56.1, -2.6), (56.03, -3.4)],
    "Shannon": [(52.6, -9.9), (52.6, -9.2), (52.68, -8.7)],
    "Cork": [(51.7, -8.2), (51.87, -8.3)],
    "Seine": [(49.5, -0.1), (49.45, 0.3), (49.42, 0.7), (49.45, 1.05)],
    "Gironde": [(45.65, -1.3), (45.45, -0.85), (45.0, -0.58), (44.88, -0.55)],
    "Loire": [(47.15, -2.4), (47.28, -2.1), (47.2, -1.6)],
    "Tagus": [(38.65, -9.4), (38.68, -9.1)],
    "Guadalquivir": [(36.75, -6.5), (36.9, -6.3), (37.35, -6.0)],
    "Venice": [(45.3, 12.6), (45.42, 12.3)],
    "Danube": [(45.15, 29.9), (45.2, 28.9), (45.43, 28.05), (45.27, 27.97)],
    "Dnieper": [(46.5, 31.2), (46.6, 31.6), (46.62, 32.55)],
    "Bug": [(46.55, 31.5), (46.75, 31.9), (46.97, 31.98)],
    "Don": [(47.05, 38.5), (47.15, 39.3), (47.2, 39.7)],
    "Neva": [(60.0, 28.8), (59.95, 29.6), (59.92, 30.2)],
    "Trondheim": [(63.6, 8.2), (63.5, 9.8), (63.45, 10.4)],
    "Oslo": [(58.9, 10.5), (59.4, 10.6), (59.85, 10.65)],
    "White Sea": [(66.8, 41.5), (65.6, 39.5), (64.9, 40.2), (64.55, 40.5)],
    "Kola": [(69.5, 33.6), (69.1, 33.4), (68.98, 33.05)],
    "Ob": [(73.2, 73.0), (71.3, 72.6), (69.0, 73.4)],
    "Yenisei": [(73.0, 80.3), (71.8, 82.8), (69.4, 86.1)],
    "Shatt al Arab": [(29.6, 48.8), (30.0, 48.5), (30.5, 47.85)],
    "Umm Qasr": [(29.6, 48.8), (29.8, 48.3), (30.05, 47.95)],
    "Hooghly": [(21.3, 88.2), (22.0, 88.1), (22.55, 88.3)],
    "Chittagong and Mongla": [(21.4, 89.5), (22.0, 89.55), (22.5, 89.6)],
    "Yangon": [(16.1, 96.4), (16.5, 96.3), (16.77, 96.17)],
    "Chao Phraya": [(13.2, 100.6), (13.55, 100.58), (13.7, 100.57)],
    "Saigon": [(10.2, 107.1), (10.5, 107.0), (10.75, 106.75)],
    "Haiphong": [(20.6, 107.1), (20.85, 106.75)],
    "Pearl": [(21.9, 113.8), (22.4, 113.75), (22.8, 113.6), (23.08, 113.45)],
    "Yangtze": [(31.1, 122.6), (31.35, 121.7), (31.8, 121.0), (31.97, 120.3), (32.2, 119.5), (32.15, 118.8), (31.3, 118.3), (30.5, 117.0), (29.75, 116.0), (30.55, 114.3)],
    "Hangzhou": [(30.4, 121.9), (30.5, 121.2)],
    "Tianjin": [(38.9, 118.2), (38.98, 117.75)],
    "Amur": [(52.5, 141.4), (53.0, 141.2), (53.14, 140.75)],
    "Mississippi": [(28.8, -89.4), (29.2, -89.3), (29.6, -89.85), (29.95, -90.05), (30.0, -90.5), (30.1, -90.95), (30.45, -91.2)],
    "Calcasieu": [(29.6, -93.3), (30.2, -93.25)],
    "Sabine": [(29.5, -93.8), (29.9, -93.9), (30.08, -94.08)],
    "Houston": [(29.2, -94.5), (29.35, -94.75), (29.7, -95.0), (29.75, -95.25)],
    "Corpus Christi": [(27.75, -96.9), (27.82, -97.4)],
    "Mobile": [(30.1, -88.05), (30.7, -88.03)],
    "Tampa": [(27.55, -82.9), (27.9, -82.45)],
    "Jacksonville": [(30.4, -81.3), (30.38, -81.6)],
    "Savannah": [(32.0, -80.75), (32.12, -81.13)],
    "Delaware": [(38.8, -74.9), (39.3, -75.35), (39.6, -75.58), (39.9, -75.13)],
    "Chesapeake": [(36.95, -75.8), (37.0, -76.2), (38.0, -76.2), (38.9, -76.4), (39.22, -76.5)],
    "Norfolk": [(37.0, -76.2), (36.9, -76.35)],
    "New York": [(40.4, -73.8), (40.6, -74.05), (40.7, -74.1)],
    "Hudson": [(40.7, -74.0), (41.5, -74.0), (42.6, -73.75)],
    "Boston": [(42.35, -70.7), (42.35, -71.0)],
    "St Lawrence": [(49.6, -65.5), (48.8, -68.0), (47.9, -69.7), (47.1, -70.6), (46.85, -71.1), (46.65, -71.8), (46.35, -72.5), (46.05, -73.15), (45.5, -73.52)],
    "St Lawrence Seaway": [(45.5, -73.52), (45.3, -73.9), (45.2, -74.3), (45.0, -74.75), (44.7, -75.5), (44.3, -76.1), (44.1, -76.5)],
    "Welland": [(43.3, -79.2), (42.9, -79.25), (42.8, -79.25)],
    "Detroit": [(41.9, -83.1), (42.3, -83.1), (42.4, -82.7), (42.6, -82.5), (43.0, -82.42), (43.2, -82.3)],
    "Mackinac": [(45.8, -85.3), (45.8, -84.7), (45.8, -84.2), (45.8, -83.5)],
    "Soo": [(45.9, -83.7), (46.2, -84.1), (46.5, -84.4), (46.6, -84.9)],
    "Columbia": [(46.2, -124.2), (46.2, -123.4), (46.05, -122.9), (45.65, -122.77)],
    "Juan de Fuca": [(48.45, -124.9), (48.2, -123.3), (48.15, -122.75), (47.6, -122.4), (47.28, -122.42)],
    "Vancouver": [(48.25, -123.2), (48.6, -123.2), (48.95, -123.3), (49.29, -123.15)],
    "San Francisco": [(37.75, -122.8), (37.8, -122.4), (38.05, -122.2)],
    "Inside Passage": [(48.95, -123.3), (49.5, -124.3), (50.2, -125.3), (50.7, -126.9), (51.0, -128.0)],
    "Plate": [(-35.3, -56.2), (-34.75, -57.5), (-34.55, -58.3), (-33.9, -59.1), (-33.0, -60.6), (-32.65, -60.75)],
    "Santos": [(-24.1, -46.3), (-23.95, -46.3)],
    "Rio Grande": [(-32.2, -52.0), (-32.05, -52.1), (-31.0, -51.2), (-30.05, -51.23)],
    "Para": [(-0.5, -47.8), (-1.2, -48.45), (-1.45, -48.5)],
    "Amazon": [(1.2, -49.6), (0.0, -50.9), (-1.5, -52.2), (-2.4, -54.7), (-3.1, -58.3), (-3.13, -60.0)],
    "Guayaquil": [(-3.0, -80.3), (-2.3, -79.9)],
    "Orinoco": [(9.0, -60.5), (8.55, -61.5), (8.3, -62.7)],
    "Maracaibo": [(11.6, -71.4), (10.65, -71.6)],
    "Magdalena": [(11.2, -74.9), (10.95, -74.77)],
    "Lagos": [(6.3, 3.4), (6.43, 3.37)],
    "Bonny": [(4.2, 7.1), (4.75, 7.0)],
    "Wouri": [(3.6, 9.4), (4.05, 9.68)],
    "Congo": [(-6.0, 12.1), (-5.85, 13.0), (-5.82, 13.45)],
    "Maputo": [(-25.9, 33.0), (-25.97, 32.55)],
    "Melbourne": [(-38.4, 144.6), (-38.1, 144.85), (-37.85, 144.9)],
    "Spencer Gulf": [(-34.5, 136.8), (-33.1, 137.6)],
    "Brisbane": [(-27.0, 153.3), (-27.4, 153.15)],
}
# Land the mask would leave open, or that only locks for small craft cross.
CLOSED = {"Corinth": [(37.95, 22.9), (37.95, 23.05)]}


def cell(lat, lon):
    return min(int((90 - lat) * 10), ROWS - 1), int((lon + 180) * 10) % COLUMNS


def along(corners):
    for (a, b), (c, d) in zip(corners, corners[1:]):
        steps = max(1, int(max(abs(c - a), abs(d - b)) * 40))
        for i in range(steps + 1):
            yield cell(a + (c - a) * i / steps, b + (d - b) * i / steps)


def polygons(path, keep=lambda p: True):
    for feature in json.load(open(path))["features"]:
        if keep(feature["properties"]):
            shape = feature["geometry"]
            yield from [shape["coordinates"]] if shape["type"] == "Polygon" else shape["coordinates"]


def sea(land_path, lakes_path):
    image = Image.new("L", (COLUMNS * FINE, ROWS * FINE), 0)
    draw = ImageDraw.Draw(image)
    ring = lambda r: [((x + 180) * 10 * FINE, (90 - y) * 10 * FINE) for x, y, *_ in r]
    for shape in polygons(land_path):
        draw.polygon(ring(shape[0]), fill=1)
        for hole in shape[1:]:
            draw.polygon(ring(hole), fill=0)
    for shape in polygons(lakes_path, lambda p: p.get("name") in LAKES):
        draw.polygon(ring(shape[0]), fill=0)
    fine = np.asarray(image).reshape(ROWS, FINE, COLUMNS, FINE).sum(axis=(1, 3))
    water = fine <= FINE * FINE // 2
    for name, corners in OPEN.items():
        cells = list(along(corners))
        for (r, c), (r2, c2) in zip(cells, cells[1:]):
            water[r, c] = water[r2, c2] = True
            # Ships turn corners only past water: a diagonal step opens one beside it.
            if r != r2 and c != c2:
                water[r, c2] = True
    for corners in CLOSED.values():
        for r, c in along(corners):
            water[r, c] = False
    # Only what the open ocean reaches: ponds and the Caspian lead nowhere.
    reached = np.zeros_like(water)
    queue = deque([cell(0, -30)])
    reached[queue[0]] = True
    while queue:
        r, c = queue.popleft()
        for r2, c2 in ((r - 1, c), (r + 1, c), (r, (c - 1) % COLUMNS), (r, (c + 1) % COLUMNS)):
            if 0 <= r2 < ROWS and water[r2, c2] and not reached[r2, c2]:
                reached[r2, c2] = True
                queue.append((r2, c2))
    return reached


def ask(query):
    body = urllib.parse.urlencode({"query": query}).encode()
    request = urllib.request.Request("https://query.wikidata.org/sparql", body,
                                     {"User-Agent": AGENT, "Accept": "text/csv"})
    for attempt in range(5):
        try:
            text = urllib.request.urlopen(request, timeout=120).read().decode()
            return list(csv.DictReader(io.StringIO(text)))
        except OSError as error:
            print("again:", error, file=sys.stderr)
            time.sleep(10 * (attempt + 1))
    raise SystemExit("Wikidata does not answer")


def kilometres(a, b):
    la, lb = math.radians(a[0]), math.radians(b[0])
    h = math.sin((lb - la) / 2) ** 2 + math.cos(la) * math.cos(lb) * math.sin(math.radians(b[1] - a[1]) / 2) ** 2
    return 12742 * math.asin(math.sqrt(h))


def ports(water, ports_path):
    places, harbours = {}, set()
    for row in ask("SELECT DISTINCT ?i WHERE { ?i wdt:P1937 ?c ; wdt:P31/wdt:P279* wd:Q44782 . }"):
        harbours.add(row["i"].rsplit("/", 1)[-1])
    for row in ask("SELECT ?i ?c ?p ?l WHERE { ?i wdt:P1937 ?c ; wdt:P625 ?p ; wikibase:sitelinks ?l . }"):
        code = row["c"].replace(" ", "").upper()
        if len(code) != 5 or not row["p"].startswith("Point("):
            continue
        lon, lat = map(float, row["p"][6:-1].split())
        entry = (row["i"].rsplit("/", 1)[-1], int(row["l"]), lat, lon)
        if entry not in places.setdefault(code, []):
            places[code].append(entry)
    known = [(f["geometry"]["coordinates"][1], f["geometry"]["coordinates"][0])
             for f in json.load(open(ports_path))["features"]]
    rows = []
    for code, entries in places.items():
        named = max(entries, key=lambda e: e[1])
        harbour = [e for e in entries if e[0] in harbours]
        # The harbour's own place, unless it is off by more than a city's width.
        spot = max(harbour, key=lambda e: e[1]) if harbour else named
        if kilometres(spot[2:], named[2:]) > 60:
            spot = named
        lat, lon = spot[2:]
        r, c = cell(lat, lon)
        near = water[max(r - 2, 0):r + 3, [(c + i) % COLUMNS for i in range(-2, 3)]].any()
        port = bool(harbour) or any(abs(p[0] - lat) < 0.2 and kilometres(p, (lat, lon)) < 12 for p in known)
        if near or port:
            rows.append((code, port, lat, lon, named[0], named[1]))
    names = {}
    ids = sorted({row[4] for row in rows})
    for start in range(0, len(ids), 400):
        values = " ".join("wd:" + i for i in ids[start:start + 400])
        for row in ask("SELECT ?i ?n (LANG(?n) AS ?l) WHERE { VALUES ?i { " + values + " } ?i rdfs:label ?n . "
                       'FILTER(LANG(?n) IN ("en","mul","de","es","fr","pt","pt-br","ja")) }'):
            names.setdefault(row["i"].rsplit("/", 1)[-1], {})[row["l"]] = " ".join(row["n"].split())
    lines = []
    for code, port, lat, lon, item, known_in in sorted(rows):
        name = names.get(item, {})
        english = name.get("en") or name.get("mul") or next(iter(name.values()), None)
        if not english:
            continue
        others = [name.get("de"), name.get("es"), name.get("fr"), name.get("pt-br") or name.get("pt"), name.get("ja")]
        others = [n if n and n != english else "" for n in others]
        lines.append("\t".join([code, "1" if port else "", str(known_in), f"{lat:.3f}", f"{lon:.3f}", english, *others]).rstrip("\t"))
    return lines


def main():
    land, lakes, harbours = sys.argv[1:4]
    water = sea(land, lakes)
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / "sea.bin.gz").write_bytes(gzip.compress(np.packbits(water).tobytes(), 9, mtime=0))
    lines = ports(water, harbours)
    (OUT / "ports.tsv.gz").write_bytes(gzip.compress(("\n".join(lines) + "\n").encode(), 9, mtime=0))
    print(f"{water.mean():.1%} sea, {len(lines)} places, {sum(l.split(chr(9))[1] == '1' for l in lines)} ports")


if __name__ == "__main__":
    main()
