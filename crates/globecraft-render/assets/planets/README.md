# Maps of the Moon and the planets

For their discs drawn near (`src/close_up.rs`). Made by `scripts/planet_maps.py` on
2026-12-26; longitude 0 in the middle, north up.

| File | From | Terms |
|---|---|---|
| `moon.webp` | [CGI Moon Kit](https://svs.gsfc.nasa.gov/4720/), `lroc_color_16bit_srgb_4k.tif`: NASA's Scientific Visualization Studio, LRO (Arizona State University) | Public domain (NASA) |
| `moon-slopes.webp` | The same, `ldem_16_uint.tif` (LOLA heights): slopes to the east in red, to the north in green, as signed square roots of up to 0.6 | Public domain (NASA) |
| `mars.webp` | Tianwen-1 MoRIC, "Mars Global Color Orthomosaic 76 m v1" (Liu et al. 2024, doi 10.1016/j.scib.2024.04.045; CNSA/CLEP, NAOC/GRAS), as the [CDS](https://alasky.cds.unistra.fr/) serves it | Open data of the CLPDS, free with the credit; the CDS's tiles ODbL 1.0 |
| `jupiter.webp` | [Cassini and Juno, merged by Björn Jónsson](https://www.planetary.org/space-images/merged-cassini-and-juno): NASA/JPL-Caltech/SSI/SwRI/MSSS/ASI/INAF/JIRAM/Björn Jónsson. Turned so that the Great Red Spot is where it is now; the other clouds are those of then | CC BY 3.0 |
| `saturn.webp` | [Solar System Scope](https://www.solarsystemscope.com/textures/), from Cassini's pictures | CC BY 4.0 |

Saturn's rings are drawn from how much of a star's light Cassini saw through them
(`globecraft-core/src/rings.rs`, `scripts/saturn_rings.py`).

## `globes/`

Every other world in one picture, 1,024 to 2,048 pixels across, longitude 0 in the middle,
made by `scripts/world_pictures.py` on 2026-12-26.

| Worlds | From | Terms |
|---|---|---|
| Earth | [NASA GIBS](https://earthdata.nasa.gov/gibs) (Blue Marble) | Public domain |
| Mercury, Venus (radar), Ceres, Vesta, Io, Europa, Ganymede, Callisto, Titan | [NASA Solar System Treks](https://trek.nasa.gov/) | Free with the credit |
| Mimas, Enceladus, Tethys, Dione, Rhea, Iapetus | PIA18434 to PIA18439: NASA/JPL-Caltech/SSI/Lunar and Planetary Institute; colours drawn paler | JPL's image policy: free with the credit |
| Pluto | PIA11707: NASA/JHUAPL/SwRI | The same |
| Charon | New Horizons MVIC colour mosaic (PDS, `plutosystem_composition`) | Public domain |
| Triton | Voyager 2 colour mosaic by P. Schenk (LPI), USGS Astrogeology | Public domain |
| Miranda, Ariel, Umbriel, Titania, Oberon | Voyager 2, USGS, [JPL Solar System Simulator](https://maps.jpl.nasa.gov/) | JPL's image policy |
| Uranus, Neptune | Bands from Hubble's [OPAL](https://archive.stsci.edu/hlsp/opal) (doi 10.17909/T9G593) in the true colours of Irwin et al. 2024 | CC BY 4.0 |
