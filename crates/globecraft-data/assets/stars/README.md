# The night sky's tables

Made by `build_stars.py` on 2026-12-25.

- `stars.tsv.gz`: the 9,936 stars to magnitude 6.6, from the HYG database 4.1
  (<https://github.com/astronexus/HYG-Database>, David Nash), **CC BY-SA 4.0**; this
  table is under the same licence. One star a line: Hipparcos number, right ascension
  and declination (degrees, J2000 axes, moved to 2027.0), magnitude, colour index B−V,
  distance (light-years), luminosity (suns), spectral type, constellation, Bayer letter,
  Flamsteed number, IAU name, and the titles of its Wikipedia articles (en, de, es, fr,
  ja, pt; Wikidata, CC0).
- `constellations.tsv.gz`: the 88 constellations (the Serpent in two parts): code, where
  the name stands, rank, names (Latin as the IAU has them, de, es, fr, ja, pt), the lines of the figure and the
  titles of its Wikipedia articles (Wikidata, CC0).
  Figures and names from d3-celestial (<https://github.com/ofrohn/d3-celestial>, BSD
  3-Clause, © 2015 Olaf Frohn, `d3-celestial-LICENSE.txt`); the Portuguese names are our own.
- `milky-way-180x90.gray`: brightness of the Milky Way, a texel two degrees, reduced from
  `assets/sky` (NASA SVS 4851).
