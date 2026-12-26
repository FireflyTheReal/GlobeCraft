#!/usr/bin/env python3
"""Makes crates/globecraft-data/src/small-bodies.bin: the orbits of the larger asteroids,
of the dwarf planets, of asteroids people know, and of comets, from NASA/JPL's Small-Body
Database and Horizons (public domain).

    python3 -I scripts/small_bodies.py

Deflated text, one body a line, tabs between: kind (a, c), designation, name, class, q
(au), e, i, node, peri (degrees), Tp (days from J2000, TDB), the magnitude's two numbers
(H and G for asteroids, M1 and K1 for comets), diameter (km), and the titles of its
Wikipedia articles in en, de, es, fr, ja and pt ("=": as in English; only bodies one can
pick by name).
"""
import json
import re
import time
import urllib.parse
import urllib.request
import zlib
from pathlib import Path

API = "https://ssd-api.jpl.nasa.gov/sbdb_query.api?"
AGENT = {"User-Agent": "GlobeCraft/1.0 (github.com/FireflyTheReal/GlobeCraft)"}
LANGUAGES = ["en", "de", "es", "fr", "ja", "pt"]
TARGET = Path(__file__).resolve().parent.parent / "crates/globecraft-data/src/small-bodies.bin"
# Every asteroid at least as bright as this, for the belt and Jupiter's Trojans.
BRIGHT_H = 11.6
# And these.
KNOWN = """433 1862 1866 2060 2062 3122 3200 3753 4179 4769 5261 11351 21 243 253 951 2867 4015 5535 9969
25143 52246 65803 99942 101955 136108 136199 136472 134340 50000 90377 90482 28978 20000 162173 469219
152830 98943 486958 617 3548 16 87 225088""".split() + ["2017 U1"]


def get(url):
    for wait in (2, 10, 30, 0):
        try:
            asked = urllib.request.Request(url, headers=AGENT)
            return urllib.request.urlopen(asked, timeout=300).read().decode()
        except OSError:
            if not wait:
                raise
            time.sleep(wait)


def ask(**fields):
    url = API + urllib.parse.urlencode(fields, quote_via=urllib.parse.quote)
    answer = json.loads(get(url))
    if "data" not in answer:
        raise SystemExit(answer)
    return [dict(zip(answer["fields"], row)) for row in answer["data"]]


FIELDS = "pdes,name,full_name,class,q,e,i,om,w,tp,H,G,M1,K1,diameter"


def titles(names):
    """Articles by the Minor Planet Center's number of a body (Wikidata's P5736)."""
    out = {}
    numbers = " ".join(json.dumps(name) for name in names)
    wikis = " ".join(f"<https://{language}.wikipedia.org/>" for language in LANGUAGES)
    query = (
        "SELECT ?n ?l ?t WHERE { VALUES ?n { " + numbers + " } VALUES ?w { " + wikis + " } "
        "?i wdt:P5736 ?n . ?a schema:about ?i ; schema:isPartOf ?w ; schema:name ?t ; schema:inLanguage ?l }"
    )
    for _ in range(5):
        time.sleep(65)
        try:
            asked = urllib.request.Request(
                "https://query.wikidata.org/sparql",
                data=urllib.parse.urlencode({"query": query}).encode(),
                headers={**AGENT, "Accept": "application/sparql-results+json"},
            )
            rows = json.load(urllib.request.urlopen(asked, timeout=120))["results"]["bindings"]
            for row in rows:
                out.setdefault(row["n"]["value"], {})[row["l"]["value"]] = row["t"]["value"]
            return out
        except Exception as error:
            print("again:", error)
    raise SystemExit("Wikidata does not answer")


def of_now(designation, comet):
    """A body's orbit as it is now (JPL Horizons): the database's may be decades old, and
    Jupiter has moved a comet since."""
    command = f"DES={designation};CAP" if comet else f"{designation};"
    fields = {
        "format": "text", "COMMAND": f"'{command}'", "OBJ_DATA": "'NO'", "EPHEM_TYPE": "'ELEMENTS'",
        "CENTER": "'@10'", "TLIST": f"'{time.time() / 86400.0 + 2440587.5:.1f}'", "OUT_UNITS": "'AU-D'",
    }
    url = "https://ssd.jpl.nasa.gov/api/horizons.api?" + urllib.parse.urlencode(fields)
    text = get(url)
    if "$$SOE" not in text:
        print("no orbit of now:", designation)
        return {}
    told = dict(re.findall(r"\b(EC|QR|IN|OM|W|Tp)\s*=\s*(-?[\d.E+-]+)", text.split("$$SOE")[1]))
    names = {"EC": "e", "QR": "q", "IN": "i", "OM": "om", "W": "w", "Tp": "tp"}
    return {names[key]: value for key, value in told.items()}


def cells(kind, body, articles):
    number = lambda key: body.get(key) or ""
    comet = kind == "c"
    name = body["name"] or ""
    if comet:
        # "1P/Halley", "C/2023 A3 (Tsuchinshan-ATLAS)".
        name = body["full_name"].strip()
    tp = f"{float(body['tp']) - 2451545.0:.3f}"
    first, second = (number("M1"), number("K1")) if comet else (number("H"), number("G"))
    english = articles.get("en", "")
    told = [english] + ["=" if english and articles.get(l) == english else articles.get(l, "") for l in LANGUAGES[1:]]
    short = lambda key, digits: f"{float(body[key]):.{digits}f}".rstrip("0").rstrip(".")
    orbit = [short("q", 6), short("e", 6), short("i", 3), short("om", 3), short("w", 3), tp]
    return [kind, body["pdes"], name, body["class"], *orbit, first, second, number("diameter"), *told]


def main():
    bright = ask(fields=FIELDS, **{"sb-kind": "a", "full-prec": "true", "sb-cdata": json.dumps({"AND": [f"H|LT|{BRIGHT_H}"]})})
    known = {body["pdes"] for body in bright}
    for number in KNOWN:
        if number not in known:
            found = ask(fields=FIELDS, **{"sb-kind": "a", "full-prec": "true", "sb-cdata": json.dumps({"AND": [f"pdes|RE|^{number}$"]})})
            bright += found
            print(number, [body["full_name"].strip() for body in found])
    now = time.time() / 86400.0 + 2440587.5
    near = ask(fields=FIELDS, **{"sb-kind": "c", "full-prec": "true", "sb-cdata": json.dumps({"AND": [f"tp|RG|{now - 1100:.0f}|{now + 1100:.0f}", "M1|DF"]})})
    periodic = ask(fields=FIELDS, **{"sb-kind": "c", "full-prec": "true", "sb-cdata": json.dumps({"AND": ["class|EQ|HTC", "M1|DF"]})})
    famous = []
    for name in ["1995 O1", "1996 B2", "2006 P1", "2020 F3", "2023 A3", "2024 G3", "2019 Q4", "2025 N1", "67P", "81P", "9P", "103P", "19P"]:
        found = ask(fields=FIELDS, **{"sb-kind": "c", "full-prec": "true", "sb-cdata": json.dumps({"AND": [f"pdes|RE|^{name}$"]})})
        print(name, [body["full_name"].strip() for body in found])
        famous += found
    comets = {body["pdes"]: body for body in near + periodic + famous}
    print(len(bright), "asteroids", len(comets), "comets")
    first = lambda body: body["pdes"].isdigit() and int(body["pdes"]) < 1_000 and float(body["H"]) < 7.2
    named = [body["pdes"] for body in bright if body["pdes"] in KNOWN or first(body)]
    periodic_comets = [name for name in comets if name[-1] == "P"]
    articles = titles(named + periodic_comets)
    for body in bright:
        if body["pdes"] in named and body["pdes"].isdigit():
            body.update(of_now(body["pdes"], False))
    for name in [*periodic_comets, "1995 O1", "2025 N1"]:
        comets[name].update(of_now(name, True))
    print(len(named), "to pick,", len(articles), "with articles")
    bright.sort(key=lambda body: float(body["H"] or 99))
    lines = [cells("a", body, articles.get(body["pdes"], {})) for body in bright]
    lines += [cells("c", body, articles.get(body["pdes"], {})) for body in comets.values()]
    text = "\n".join("\t".join(str(cell) for cell in line).rstrip("\t") for line in lines)
    packer = zlib.compressobj(9, zlib.DEFLATED, -15)
    packed = packer.compress(text.encode()) + packer.flush()
    TARGET.write_bytes(packed)
    print(len(lines), "lines", len(packed), "bytes")


if __name__ == "__main__":
    main()
