"""Builds `stars.tsv.gz` and `constellations.tsv.gz` (see README.md): the stars the
naked eye sees with what is known of them, and the constellations' figures and names.
Run: python3 build_stars.py hygdata_v41.csv wikipedia.csv constellations.json constellations.lines.json constellation_articles.json"""
import csv, gzip, json, math, sys
LANGS = ["en", "de", "es", "fr", "ja", "pt"]
FAINTEST, EPOCH = 6.6, 27.0
LY = 3.26156
GREEK = dict(zip("Alp Bet Gam Del Eps Zet Eta The Iot Kap Lam Mu Nu Xi Omi Pi Rho Sig Tau Ups Phi Chi Psi Ome".split(), "αβγδεζηθικλμνξοπρστυφχψω"))
SUP = str.maketrans("0123456789", "⁰¹²³⁴⁵⁶⁷⁸⁹")
PT = dict(l.split(" ", 1) for l in """And Andrômeda
Ant Máquina Pneumática
Aps Ave do Paraíso
Aqr Aquário
Aql Águia
Ara Altar
Ari Áries
Aur Cocheiro
Boo Boieiro
Cae Buril
Cam Girafa
Cnc Câncer
CVn Cães de Caça
CMa Cão Maior
CMi Cão Menor
Cap Capricórnio
Car Carina
Cas Cassiopeia
Cen Centauro
Cep Cefeu
Cet Baleia
Cha Camaleão
Cir Compasso
Col Pomba
Com Cabeleira de Berenice
CrA Coroa Austral
CrB Coroa Boreal
Crv Corvo
Crt Taça
Cru Cruzeiro do Sul
Cyg Cisne
Del Delfim
Dor Dourado
Dra Dragão
Equ Cavalo Menor
Eri Erídano
For Forno
Gem Gêmeos
Gru Grou
Her Hércules
Hor Relógio
Hya Hidra Fêmea
Hyi Hidra Macho
Ind Índio
Lac Lagarto
Leo Leão
LMi Leão Menor
Lep Lebre
Lib Libra
Lup Lobo
Lyn Lince
Lyr Lira
Men Mesa
Mic Microscópio
Mon Unicórnio
Mus Mosca
Nor Régua
Oct Oitante
Oph Ofiúco
Ori Órion
Pav Pavão
Peg Pégaso
Per Perseu
Phe Fênix
Pic Pintor
Psc Peixes
PsA Peixe Austral
Pup Popa
Pyx Bússola
Ret Retículo
Sge Flecha
Sgr Sagitário
Sco Escorpião
Scl Escultor
Sct Escudo
Ser Serpente
Sex Sextante
Tau Touro
Tel Telescópio
Tri Triângulo
TrA Triângulo Austral
Tuc Tucano
UMa Ursa Maior
UMi Ursa Menor
Vel Vela
Vir Virgem
Vol Peixe Voador
Vul Raposa""".split("\n"))
hyg, wiki, names, lines, figures_articles = sys.argv[1:6]
article = {}
for row in csv.DictReader(open(wiki)):
    article.setdefault(row["hip"].split()[-1], {})[row["l"]] = row["t"]
out, kept = [], 0
for s in csv.DictReader(open(hyg)):
    if s["id"] == "0" or not s["mag"] or float(s["mag"]) > FAINTEST:
        continue
    # The fainter parts of a close pair stand within it.
    if s["comp"] not in ("", "1") and s["comp_primary"] != s["id"]:
        continue
    dec = float(s["dec"]) + float(s["pmdec"] or 0) / 3.6e6 * EPOCH
    ra = float(s["ra"]) * 15 + float(s["pmra"] or 0) / 3.6e6 * EPOCH / max(math.cos(math.radians(dec)), 1e-3)
    far = float(s["dist"])
    known = 0 < far < 99999
    bayer = s["bayer"].split("-")
    letter = GREEK.get(bayer[0], bayer[0]) + (bayer[1].translate(SUP) if len(bayer) > 1 else "")
    titles = article.get(s["hip"], {}) if s["proper"] else {}
    out.append([s["hip"], f"{ra % 360:.4f}", f"{dec:.4f}", f"{float(s['mag']):.2f}", s["ci"] and f"{float(s['ci']):.2f}",
        f"{far * LY:.4g}" if known else "", f"{float(s['lum']):.3g}" if known else "", s["spect"][:12], s["con"], letter, s["flam"], s["proper"],
        "|".join(titles.get(l, "") for l in LANGS) if titles else ""])
out.sort(key=lambda r: float(r[3]))
def save(name, rows):
    data = "\n".join("\t".join(r) for r in rows).encode()
    open(name, "wb").write(gzip.compress(data, 9, mtime=0)); print(name, len(rows), len(data), "->", len(gzip.compress(data, 9)))
save("stars.tsv.gz", out)
figures = {f["id"]: f["geometry"]["coordinates"] for f in json.load(open(lines))["features"]}
rows = []
# By their Latin names: {"Orion": {"en": "Orion (constellation)", …}}.
told = json.load(open(figures_articles))
for f in json.load(open(names))["features"]:
    p, (lon, lat) = f["properties"], f["geometry"]["coordinates"][:2]
    la = p["name"].replace("Austrina", "Australis")
    label = [la, p["de"], p["es"], p["fr"], p["ja"], PT.get(f["id"], la)]
    path = ";".join(" ".join(f"{x % 360:.2f},{y:.2f}" for x, y in line) for line in figures.get(f["id"], []))
    label = [(t or la).replace("\u2005", " ") for t in label]
    rows.append([f["id"], f"{lon % 360:.2f}", f"{lat:.2f}", str(p["rank"]), "|".join(label), path,
        "|".join(told.get(la.removesuffix(" Caput").removesuffix(" Cauda"), {}).get(l, "") for l in LANGS)])
save("constellations.tsv.gz", rows)
