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
- `deep-stars.bin.gz` (`build_deep_stars.py`): the 527,354 stars of magnitude 6.5 to 10.5,
  for the sky drawn nearer, from AT-HYG 3.2 (<https://github.com/astronexus/ATHYG-Database>,
  David Nash, from Gaia, Tycho-2 and HYG), **CC BY-SA 4.0**, as is this table. Six bytes a
  star, in cells of four degrees.
- `deep-sky.tsv.gz` (`build_deep_sky.py`): 1,581 galaxies, nebulae and star clusters, from
  OpenNGC (<https://github.com/mattiaverga/OpenNGC>, Mattia Verga), **CC BY-SA 4.0**, as is
  this table. One a line: designation, kind, right ascension and declination, magnitude,
  length and breadth (arcminutes), which way it lies (degrees from north to east), distance
  (light-years; Wikidata, CC0), common name, the titles of its Wikipedia articles (Wikidata,
  CC0), key.
- `sky-pictures.tsv` (`build_sky_pictures.py`): the pictures of 176 of them, which the phone
  has in `mobile/android/app/src/main/assets/sky` by their keys and the desktop in one file, `sky-pictures.bin`: name in its archive, how
  wide it is cut (arcminutes), credit, page. From the archives of ESO, ESA/Hubble and
  NOIRLab, all **CC BY 4.0**; turned north up, cut, their background taken off and their
  edges faded. None is from the Digitized Sky Survey.
