# Maps of the Moon and the planets

For their discs drawn near (`src/close_up.rs`). Made by `scripts/planet_maps.py` on
2026-12-26; longitude 0 in the middle, north up.

| File | From | Terms |
|---|---|---|
| `moon.webp` | [CGI Moon Kit](https://svs.gsfc.nasa.gov/4720/), `lroc_color_16bit_srgb_4k.tif`: NASA's Scientific Visualization Studio, LRO (Arizona State University) | Public domain (NASA) |
| `moon-slopes.webp` | The same, `ldem_16_uint.tif` (LOLA heights): slopes to the east in red, to the north in green, as signed square roots of up to 0.6 | Public domain (NASA) |
| `mars.webp` | [Viking MDIM 2.1 colour mosaic](https://astrogeology.usgs.gov/search/map/mars_viking_colorized_global_mosaic_232m), 1,024 px: USGS Astrogeology; colours shifted towards what the eye sees | Public domain (USGS) |
| `jupiter.webp` | [PIA07782](https://photojournal.jpl.nasa.gov/catalog/PIA07782): NASA/JPL/Space Science Institute, Cassini, December 2000. It is turned so that the Great Red Spot is where it is now; the other clouds are those of then | [JPL's image policy](https://www.jpl.nasa.gov/jpl-image-use-policy/): free with the credit |
| `saturn.webp` | The bands of [Solar System Scope](https://www.solarsystemscope.com/textures/)'s map | CC BY 4.0 |

Mercury, Venus, Uranus and Neptune have no map: small glasses show no marks on them.
Saturn's rings are drawn from how much of a star's light Cassini saw through them
(`globecraft-core/src/rings.rs`, `scripts/saturn_rings.py`).

## `globes/`

15 worlds for the solar system view, 1,024 × 512 pixels, longitude 0 in the middle, made by
`scripts/space_maps.py` on 2026-12-26: the Earth from
[NASA GIBS](https://earthdata.nasa.gov/gibs) (Blue Marble), the others from the maps their
globes are drawn from ([NASA Solar System Treks](https://trek.nasa.gov/); sources of each
in `docs/features/WORLDS.md`). Free to use with the credit.
