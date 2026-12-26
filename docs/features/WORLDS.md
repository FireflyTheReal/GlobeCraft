# Other worlds

The Moon, Mars, Mercury, Venus, Ceres, Vesta, Jupiter, Saturn and 11 of their moons as
globes one can fly over, with the camera, the ruler and the timeline of the Earth's
(desktop plan, steps 2 and 6).

## Going there

- Ribbon → Space → **Worlds**, the World tab of the side pane, the Explorer, Command
  Search, or the assistant (`world.body`, `world.find`).
- Each world is found again as it was left: its camera and what was measured on it.
- View links carry the world (`&world=mars`).

## What it shows

| What | From |
| --- | --- |
| Imagery: the Moon 100 m, Mars 5 m (coloured by Viking), Mercury 166 m, Ceres, Vesta and the moons 100 m to 4 km a pixel | NASA Solar System Treks, Esri's planetary services |
| Relief: the Moon 330 m, Mars 160 m between heights | NASA LOLA, MOLA and HRSC |
| 15,543 names in the size of what they name | IAU, USGS |
| 44 landing sites, from Luna 9 to Blue Ghost and Athena | the missions' publications |
| Saturn's rings | `core::rings`, from Cassini's UVIS |
| The Sun, and the Earth in the Moon's sky | `core::body::WorldSky` |

A name clicked is told in the World tab: what it is, how large, after whom it is named,
how high the Sun stands there and the beginning of its Wikipedia article. The tab also
finds places by name, as the search box does while another world is shown.

**Names of places** and **Landing sites** (World tab, `world.show`) take either off.

**Day and night** (World tab) lights the world as the Sun does at the timeline's time.
It is off at first: without cities and air a night side is black.

Without a network the Moon and Mars show the coarse maps that come with the app.

## How it works

Every world is drawn by the Earth's renderer as a globe of the Earth's size
(`core::body`): distances are told times `Body::scale`, heights are handed over divided
by it. `data::tiles::worlds` makes the Web Mercator and polar tiles the renderer asks for
from maps in latitude and longitude, once, and keeps them in the tile cache; the tile
key's release is the world. Layers that belong to the Earth stay off
(`app::worlds::shows`).

The Moon's heights are an archive of our own in the `map-data` release
(`scripts/moon_heights.py`); while it is not there the Moon is smooth.
`GLOBECRAFT_MOON_HEIGHTS` names another address to try one. Names and landing sites come
from `scripts/world_names.py`.

## Not there

Uranus, Neptune, Pluto and their moons have no globes; Jupiter and Saturn show the clouds
of one day. Placemarks, tours and offline regions are the Earth's.
