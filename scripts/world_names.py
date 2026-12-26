#!/usr/bin/env python3
"""Makes crates/globecraft-data/src/world-names.bin: the names of the places on the Moon,
Mars and the other worlds, and where spacecraft landed.

Names: Gazetteer of Planetary Nomenclature (IAU, USGS Astrogeology), public domain.
Titles of their Wikipedia articles: Wikidata (CC0), by the gazetteer's own numbers.
Landing sites: the table below, from the missions' publications (NASA NSSDCA, LROC).

    python3 -I scripts/world_names.py

Deflated text, one place a line, tabs between: name, type, latitude and longitude
(thousandths of a degree), diameter (hundreds of metres), what it is named after or the
day of the landing, and the titles in en, de, es, fr, ja and pt ("=": as in English).
A line "#code" begins a world.
"""
import html
import json
import re
import time
import urllib.parse
import urllib.request
import zipfile
import io
import zlib
from pathlib import Path

WORLDS = """moon mars mercury venus ceres vesta io europa ganymede callisto mimas enceladus
tethys dione rhea titan iapetus miranda ariel umbriel titania oberon triton pluto charon""".split()
SOURCE = "https://asc-planetarynames-data.s3.us-west-2.amazonaws.com/%s_nomenclature_center_pts.kmz"
AGENT = "GlobeCraft/1.0 (github.com/FireflyTheReal/GlobeCraft)"
LANGUAGES = ["en", "de", "es", "fr", "ja", "pt"]
# Wikidata may take one question a minute.
BETWEEN_SECS = 65
TARGET = Path(__file__).resolve().parent.parent / "crates/globecraft-data/src/world-names.bin"

# World, name, latitude, longitude, day, with people, article.
LANDINGS = [
    ("moon", "Luna 9", 7.13, -64.37, "1966-02-03", False, "Luna 9"),
    ("moon", "Surveyor 1", -2.4745, -43.3398, "1966-06-02", False, "Surveyor 1"),
    ("moon", "Luna 13", 18.87, -62.05, "1966-12-24", False, "Luna 13"),
    ("moon", "Surveyor 3", -3.0162, -23.4180, "1967-04-20", False, "Surveyor 3"),
    ("moon", "Surveyor 5", 1.4551, 23.1943, "1967-09-11", False, "Surveyor 5"),
    ("moon", "Surveyor 6", 0.4742, -1.4275, "1967-11-10", False, "Surveyor 6"),
    ("moon", "Surveyor 7", -40.9812, -11.5127, "1968-01-10", False, "Surveyor 7"),
    ("moon", "Apollo 11", 0.6742, 23.4731, "1969-07-20", True, "Apollo 11"),
    ("moon", "Apollo 12", -3.0128, -23.4219, "1969-11-19", True, "Apollo 12"),
    ("moon", "Luna 16", -0.5137, 56.3638, "1970-09-20", False, "Luna 16"),
    ("moon", "Lunokhod 1", 38.2378, -34.9970, "1970-11-17", False, "Lunokhod 1"),
    ("moon", "Apollo 14", -3.6459, -17.4719, "1971-02-05", True, "Apollo 14"),
    ("moon", "Apollo 15", 26.1322, 3.6339, "1971-07-30", True, "Apollo 15"),
    ("moon", "Luna 20", 3.7863, 56.6242, "1972-02-21", False, "Luna 20"),
    ("moon", "Apollo 16", -8.9734, 15.5011, "1972-04-21", True, "Apollo 16"),
    ("moon", "Apollo 17", 20.1911, 30.7723, "1972-12-11", True, "Apollo 17"),
    ("moon", "Lunokhod 2", 25.9994, 30.4076, "1973-01-15", False, "Lunokhod 2"),
    ("moon", "Luna 24", 12.7145, 62.2129, "1976-08-18", False, "Luna 24"),
    ("moon", "Chang’e 3", 44.1214, -19.5117, "2013-12-14", False, "Chang'e 3"),
    ("moon", "Chang’e 4", -45.4446, 177.5991, "2019-01-03", False, "Chang'e 4"),
    ("moon", "Chang’e 5", 43.0576, -51.9161, "2020-12-01", False, "Chang'e 5"),
    ("moon", "Chandrayaan-3", -69.373, 32.319, "2023-08-23", False, "Chandrayaan-3"),
    ("moon", "SLIM", -13.3155, 25.2489, "2024-01-19", False, "Smart Lander for Investigating Moon"),
    ("moon", "Odysseus (IM-1)", -80.13, 1.44, "2024-02-22", False, "IM-1"),
    ("moon", "Chang’e 6", -41.6385, -153.9852, "2024-06-01", False, "Chang'e 6"),
    ("moon", "Blue Ghost 1", 18.5623, 61.8103, "2025-03-02", False, "Blue Ghost Mission 1"),
    ("moon", "Athena (IM-2)", -84.7906, 29.1957, "2025-03-06", False, "IM-2"),
    ("mars", "Viking 1", 22.27, -47.95, "1976-07-20", False, "Viking 1"),
    ("mars", "Viking 2", 47.64, 134.29, "1976-09-03", False, "Viking 2"),
    ("mars", "Pathfinder", 19.13, -33.22, "1997-07-04", False, "Mars Pathfinder"),
    ("mars", "Spirit", -14.5692, 175.4729, "2004-01-04", False, "Spirit (rover)"),
    ("mars", "Opportunity", -1.9462, -5.5266, "2004-01-25", False, "Opportunity (rover)"),
    ("mars", "Phoenix", 68.2188, -125.7492, "2008-05-25", False, "Phoenix (spacecraft)"),
    ("mars", "Curiosity", -4.5895, 137.4417, "2012-08-06", False, "Curiosity (rover)"),
    ("mars", "InSight", 4.5024, 135.6234, "2018-11-26", False, "InSight"),
    ("mars", "Perseverance", 18.4446, 77.4509, "2021-02-18", False, "Perseverance (rover)"),
    ("mars", "Zhurong", 25.066, 109.925, "2021-05-14", False, "Zhurong (rover)"),
    ("venus", "Venera 7", -5.0, -9.0, "1970-12-15", False, "Venera 7"),
    ("venus", "Venera 8", -10.7, -24.75, "1972-07-22", False, "Venera 8"),
    ("venus", "Venera 9", 31.01, -68.36, "1975-10-22", False, "Venera 9"),
    ("venus", "Venera 10", 15.42, -68.49, "1975-10-25", False, "Venera 10"),
    ("venus", "Venera 13", -7.55, -56.5, "1982-03-01", False, "Venera 13"),
    ("venus", "Venera 14", -13.055, -49.81, "1982-03-05", False, "Venera 14"),
    ("titan", "Huygens", -10.573, 167.665, "2005-01-14", False, "Huygens (spacecraft)"),
]


def ask(query):
    for _ in range(5):
        time.sleep(BETWEEN_SECS)
        try:
            asked = urllib.request.Request(
                "https://query.wikidata.org/sparql?query=" + urllib.parse.quote(query),
                headers={"User-Agent": AGENT, "Accept": "application/sparql-results+json"},
            )
            return json.load(urllib.request.urlopen(asked, timeout=120))["results"]["bindings"]
        except Exception as error:
            print("again:", error)
    raise SystemExit("Wikidata does not answer")


def titles():
    """The articles by the gazetteer's number, and the missions' by their English title."""
    wikis = " ".join(f"<https://{language}.wikipedia.org/>" for language in LANGUAGES)
    features = {}
    rows = ask(
        "SELECT ?g ?l ?t WHERE { VALUES ?w { " + wikis + " } ?i wdt:P2824 ?g . "
        "?a schema:about ?i ; schema:isPartOf ?w ; schema:name ?t ; schema:inLanguage ?l }"
    )
    for row in rows:
        features.setdefault(row["g"]["value"], {})[row["l"]["value"]] = row["t"]["value"]
    names = " ".join(json.dumps(article) + "@en" for *_, article in LANDINGS)
    rows = ask(
        "SELECT ?en ?l ?t WHERE { VALUES ?en { " + names + " } ?e schema:name ?en ; "
        "schema:isPartOf <https://en.wikipedia.org/> ; schema:about ?i . "
        "?a schema:about ?i ; schema:isPartOf ?w ; schema:name ?t ; schema:inLanguage ?l . "
        "VALUES ?w { " + wikis + " } }"
    )
    missions = {}
    for row in rows:
        missions.setdefault(row["en"]["value"], {})[row["l"]["value"]] = row["t"]["value"]
    return features, missions


def places(world):
    asked = urllib.request.Request(SOURCE % world.upper(), headers={"User-Agent": AGENT})
    archive = zipfile.ZipFile(io.BytesIO(urllib.request.urlopen(asked, timeout=300).read()))
    kml = next(name for name in archive.namelist() if name.endswith(".kml"))
    text = archive.read(kml).decode("utf8")
    for mark in text.split("<Placemark")[1:]:
        field = dict(re.findall(r'<SimpleData name="(\w+)">(.*?)</SimpleData>', mark, re.S))
        field = {key: " ".join(html.unescape(value).split()) for key, value in field.items()}
        name = html.unescape(re.search(r"<name>(.*?)</name>", mark, re.S).group(1)).strip()
        yield name, field


def line(name, kind, lat, lon, diameter, origin, articles):
    lon = (lon + 180.0) % 360.0 - 180.0
    english = articles.get("en", "")
    told = [english] + [
        "=" if articles.get(l) and articles.get(l) == english else articles.get(l, "")
        for l in LANGUAGES[1:]
    ]
    cells = [name, kind, round(lat * 1000), round(lon * 1000), round(diameter * 10), origin, *told]
    return "\t".join(str(cell).replace("\t", " ") for cell in cells).rstrip("\t")


def main():
    features, missions = titles()
    lines = []
    for world in WORLDS:
        lines.append("#" + world)
        for where, name, lat, lon, day, people, article in LANDINGS:
            if where == world:
                if article not in missions:
                    print("no article:", article)
                kind = "@P" if people else "@"
                lines.append(line(name, kind, lat, lon, 0, day, missions.get(article, {})))
        found = sorted(places(world), key=lambda place: -float(place[1]["diameter"] or 0))
        for name, field in found:
            lettered = field["code"] == "SF"
            lines.append(
                line(
                    name,
                    field["code"],
                    float(field["center_lat"]),
                    float(field["center_lon"]),
                    float(field["diameter"] or 0),
                    "" if lettered else field.get("origin", ""),
                    {} if lettered else features.get(field["link"].rsplit("/", 1)[-1], {}),
                )
            )
        print(world, len(found))
    packer = zlib.compressobj(9, zlib.DEFLATED, -15)
    packed = packer.compress("\n".join(lines).encode()) + packer.flush()
    TARGET.write_bytes(packed)
    print(len(lines), "lines,", len(packed), "bytes")


if __name__ == "__main__":
    main()
