"""Builds `deep-sky.tsv.gz`: the galaxies, nebulae and star clusters of the night sky.

Run: python3 build_deep_sky.py NGC.csv addendum.csv names.json

NGC.csv and addendum.csv are OpenNGC's database_files. names.json keeps what Wikidata
answered (article titles and distances); without it, it is asked anew."""
import csv, gzip, json, os, re, sys, time, urllib.parse, urllib.request

LANGUAGES = ["en", "de", "es", "fr", "ja", "pt"]
METRES_A_LIGHT_YEAR = 9.4607304725808e15
KINDS = {
    "G": "galaxy", "GPair": "galaxy", "GTrpl": "galaxy", "GGroup": "galaxy",
    "OCl": "cluster", "*Ass": "cluster", "GCl": "globular", "PN": "planetary",
    "HII": "nebula", "EmN": "nebula", "RfN": "nebula", "Neb": "nebula", "Cl+N": "nebula",
    "SNR": "remnant", "DrkN": "dark",
}
# As bright as this an object is kept though it has no name (and is an arcminute wide).
FAINTEST = {"galaxy": 12, "cluster": 9, "globular": 10.5, "planetary": 12, "nebula": 10, "remnant": 12, "dark": 0}
# Where OpenNGC has no magnitude: as in the Caldwell catalogue and common lists.
MAGNITUDES = {
    "IC0348": 7.3, "IC2602": 1.9, "NGC1851": 7.1, "NGC2362": 4.1, "NGC3201": 6.9, "NGC4755": 4.2,
    "NGC4833": 8.4, "NGC5286": 7.4, "NGC5694": 10.2, "NGC6101": 9.2, "NGC6193": 5.2, "NGC6352": 8.0,
    "NGC6541": 6.3, "NGC6934": 8.8, "Mel111": 1.8, "C041": 0.5, "C014": 3.7, "NGC2237": 5.5,
}
# The same thing twice, or no such thing: the Double Cluster is NGC 869 and 884.
LEFT_OUT = {"C014", "IC4703", "MWSC3171", "NGC2238", "NGC2246", "NGC6995"}
# Known by another name than its number's article: a part that stands for the whole.
TITLES = {
    "NGC2237": {
        "en": "Rosette Nebula", "de": "Rosettennebel", "es": "Nebulosa Roseta",
        "fr": "Nébuleuse de la Rosette", "ja": "ばら星雲", "pt": "Nebulosa Roseta",
    },
}
# Distances, light-years, where Wikidata has none or an old one.
LIGHT_YEARS = {
    "ESO056-115": 1.63e5, "HCG079": 1.9e8, "IC0443": 5e3, "NGC0205": 2.7e6, "NGC0221": 2.5e6,
    "NGC0224": 2.5e6, "NGC0628": 3.2e7, "NGC1976": 1344, "NGC2070": 1.6e5, "NGC2237": 5e3,
    "NGC2573": None, "NGC3372": 8.5e3, "NGC4321": 5.5e7, "NGC5194": 2.8e7, "NGC6715": 8.7e4,
    "NGC6888": 5e3, "NGC6960": 2.4e3, "NGC6992": 2.4e3,
}
# Objects of the addendum, by their English articles.
ARTICLES = {
    "B033": "Horsehead Nebula", "C009": "Sh2-155", "C014": "Double Cluster",
    "C041": "Hyades (star cluster)", "C099": "Coalsack Nebula", "Cl399": "Brocchi's Cluster",
    "HCG092": "Stephan's Quintet", "HCG079": "Seyfert's Sextet", "Mel111": "Coma Star Cluster",
    "Mel022": "Pleiades", "ESO097-013": "Circinus Galaxy", "ESO056-115": "Large Magellanic Cloud",
    "ESO351-030": "Sculptor Dwarf Galaxy", "ESO356-004": "Fornax Dwarf", "UGC05470": "Leo I (dwarf galaxy)",
    "PGC000143": "Wolf–Lundmark–Melotte",
}


def number(text):
    return float(text) if text else None


def degrees(sexagesimal):
    sign = -1 if sexagesimal.startswith("-") else 1
    whole, minutes, seconds = (float(part) for part in sexagesimal.lstrip("+-").split(":"))
    return sign * (whole + minutes / 60 + seconds / 3600)


def code(name):
    found = re.match(r"(NGC|IC)0*(\d+)", name)
    return f"{found[1]} {found[2]}" if found else None


def designation(name):
    """"NGC0224" as it is written: "NGC 224", "ESO 107-4", "Mel 71"."""
    found = re.match(r"([A-Za-z]+)0*(\d+)(?:-0*(\d+))?", name)
    letters = "Harvard" if found[1] == "H" else found[1]
    return f"{letters} {found[2]}" + (f"-{found[3]}" if found[3] else "")


def chosen(paths):
    for path in paths:
        for row in csv.DictReader(open(path), delimiter=";"):
            kind = KINDS.get(row["Type"])
            if not kind or not row["RA"] or row["Name"] in LEFT_OUT:
                continue
            magnitude = number(row["V-Mag"]) or MAGNITUDES.get(row["Name"])
            if magnitude is None and row["B-Mag"]:
                magnitude = number(row["B-Mag"]) - (0.8 if kind == "galaxy" else 0.3)
            wide = number(row["MajAx"])
            messier = (row["M"] or "").lstrip("0")
            caldwell = re.search(r"\bC 0*(\d+)", row["Identifiers"] or "") or re.match(r"C0*(\d+)$", row["Name"])
            bright = magnitude is not None and magnitude <= FAINTEST[kind] and wide and wide >= 1
            if not (messier or caldwell or row["Common names"] or bright):
                continue
            yield {
                "name": row["Name"], "kind": kind, "ascension": degrees(row["RA"]) * 15,
                "declination": degrees(row["Dec"]), "magnitude": magnitude, "wide": wide,
                "narrow": number(row["MinAx"]) or wide, "turned": number(row["PosAng"]),
                "messier": messier, "common": (row["Common names"] or "").split(",")[0],
            }


def ask(query):
    url = "https://query.wikidata.org/sparql?format=json&query=" + urllib.parse.quote(query)
    agent = "GlobeCraft data build (https://github.com/FireflyTheReal/GlobeCraft)"
    for wait in (5, 20, 60, 0):
        try:
            request = urllib.request.Request(url, headers={"User-Agent": agent})
            answer = json.load(urllib.request.urlopen(request, timeout=90))
            time.sleep(1.5)
            return [{key: value["value"] for key, value in row.items()} for row in answer["results"]["bindings"]]
        except OSError as error:
            print(error, "- once more in", wait, "s")
            time.sleep(wait)
    raise SystemExit("Wikidata does not answer")


def wikidata(objects):
    """What each object is called where: {name: {"en": title, …, "ly": distance}}."""
    wikis = ",".join(f"<https://{language}.wikipedia.org/>" for language in LANGUAGES)
    body = f"""?a schema:about ?i; schema:isPartOf ?w; schema:name ?n; schema:inLanguage ?l .
        OPTIONAL {{ ?i p:P2583 ?s . ?s psn:P2583/wikibase:quantityAmount ?m ; wikibase:rank ?r }}
        FILTER(?w IN ({wikis}))"""
    by_key = {code(one["name"]): one["name"] for one in objects if code(one["name"])}
    by_title = {title: name for name, title in ARTICLES.items()}
    found = {}

    def take(rows, names):
        for row in rows:
            item = found.setdefault(names[row["k"]], {}).setdefault(row["i"], {"far": {}})
            item[row["l"][:2]] = row["n"]
            if "m" in row and not row["r"].endswith("DeprecatedRank"):
                item["far"][float(row["m"]) / METRES_A_LIGHT_YEAR] = row["r"].endswith("PreferredRank")

    keys = list(by_key)
    for start in range(0, len(keys), 120):
        values = " ".join(f'"{key}"' for key in keys[start : start + 120])
        take(ask(f"SELECT * WHERE {{ VALUES ?k {{ {values} }} ?i wdt:P528 ?k . {body} }}"), by_key)
        print(start + 120, "of", len(keys))
    values = " ".join(f'"{title}"@en' for title in by_title)
    take(ask(f"""SELECT * WHERE {{ VALUES ?k {{ {values} }}
        ?b schema:about ?i; schema:isPartOf <https://en.wikipedia.org/>; schema:name ?k . {body} }}"""), by_title)
    names = {}
    for name, items in found.items():
        # Of several things of this number, the one known in most languages.
        best = max(items.values(), key=lambda item: (len(item), item.get("en", "") == code(name)))
        far = best.pop("far")
        preferred = sorted(value for value, is_preferred in far.items() if is_preferred) or sorted(far)
        if preferred:
            best["ly"] = preferred[len(preferred) // 2]
        names[name] = best
    return names


def main():
    objects = list(chosen(sys.argv[1:3]))
    if not os.path.exists(sys.argv[3]):
        json.dump(wikidata(objects), open(sys.argv[3], "w"), ensure_ascii=False, indent=0, sort_keys=True)
    names = json.load(open(sys.argv[3]))
    # The brightest first; those of unknown brightness last.
    objects.sort(key=lambda one: one["magnitude"] if one["magnitude"] is not None else 99)
    lines = []
    for one in objects:
        told = TITLES.get(one["name"]) or names.get(one["name"], {})
        far = LIGHT_YEARS.get(one["name"], told.get("ly"))
        if one["name"] in TITLES:
            one["common"] = told.get("en", one["common"])
        # German writes the letter of "h Persei" small.
        titles = [told.get(language, "").replace("H Persei", "h Persei") for language in LANGUAGES]
        text = lambda value, digits: "" if value is None else f"{round(value, digits):g}"
        lines.append("\t".join([
            f"M{one['messier']}" if one["messier"] else designation(one["name"]),
            one["kind"], f"{one['ascension']:.4f}", f"{one['declination']:.4f}", text(one["magnitude"], 1),
            text(one["wide"], 1), text(one["narrow"], 1), text(one["turned"], 0),
            f"{far:.3g}" if far else "", one["common"], "|".join(titles),
            one["name"],
        ]))
    with open("deep-sky.tsv.gz", "wb") as file:
        file.write(gzip.compress(("\n".join(lines) + "\n").encode(), 9, mtime=0))
    print(len(lines), "objects,", sum(name in names for name in (one["name"] for one in objects)), "with an article")


main()
