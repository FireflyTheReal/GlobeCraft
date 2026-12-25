# The light pollution map

`build.py` makes `globecraft-light-pollution-2024.pmtiles` (35 MB, zoom 0 to 6, 512 px
WebP): how much light cities add to the night sky straight up on a clear night without a
moon. The workflow *Light pollution* runs it and publishes the file into the `map-data`
release. The desktop and the phone show it as the library's light pollution layer; the
phone's night sky reads the brightness over a place from it.

- **Source:** the yearly mean of the lights VIIRS saw in 2024 (Earth Observation Group's
  V2.1 annual composite as Hengl et al. publish it, CC BY 4.0,
  <https://zenodo.org/records/17294744>), nW/cm²/sr on a grid of 15″.
- **Method:** each km² of light is scattered once by air and haze over every place within
  250 km (`scattering.py`, after Garstang 1986) and added up by Fourier transform on a
  grid of 30″. This is our own computation: Falchi's World Atlas (2016) is CC BY-NC and
  not used.
- **Measured against:** 23 stations in Upper Austria, Lake Stechlin and Zagreb
  (`calibrate.py`): one factor and the natural sky's 21.9 mag/arcsec² are fitted. Typically
  it is 0.1 magnitudes off, at worst 0.9 (Steyregg, beside Linz's steelworks).
- **Colours are values:** 142 colours, the first for less than 1 % of the natural sky,
  then eight to a doubling. `build.py --scale` writes them for
  `crates/globecraft-data/assets/light-pollution-scale.rgb`; a changed scale needs a new
  file name, or an older app would read the wrong brightness.

What it leaves out: mountains between a city and the place, snow, clouds, the season, and
lamps that shine mostly to the side or in the blue, which VIIRS does not see.
