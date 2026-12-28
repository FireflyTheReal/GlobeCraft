# Other worlds

29 worlds as globes one can fly over, with the camera, the ruler and the timeline of the
Earth's: the Moon, the planets, Pluto and Charon, Ceres and Vesta, and the large moons of
Jupiter, Saturn, Uranus and Neptune (desktop plan, steps 2 and 6). Worlds that are no balls
(Phobos, Bennu, comet 67P) have their true shapes in the [solar system](SOLAR_SYSTEM.md).

## Going there

- Ribbon → Space → **Worlds**, the World tab of the side pane, the Explorer, Command
  Search, or the assistant (`world.body`, `world.find`).
- Each world is found again as it was left: its camera and what was measured on it.
- View links carry the world (`&world=mars`).

## One's own places, tours and offline regions there

- **Placemarks, paths and areas** belong to the world they were made on and show only
  there; My Places names it, and a double click flies to that world. KML keeps it as
  Google Earth does (`hint="target=mars"`); GeoJSON and GPX take the Earth's places only.
- **Tours** may go from world to world and out into the solar system. The picture fades to
  black between two worlds; the whole is saved as one movie.
- **Offline regions** hold the maps and heights of the world shown, up to 5,000 tiles.
  Mars' finest map (CTX, Esri) is left out: its terms forbid copies. The polar tiles are
  not in a region.

## The maps

| World | Imagery, metres a pixel | Heights, metres between two |
| --- | --- | --- |
| Moon | 100 (LRO), then 10 (Chang'e 2) | 330 (LOLA) |
| Mars | 330 in true colour (Tianwen-1), then 5 (CTX) | 160 (MOLA, HRSC) |
| Venus | 4,600, then 75 (Magellan's radar, both looks) | 4,600 |
| Mercury | 940 in colour, then 230 (MESSENGER) | 940 |
| Ceres | 45 (Dawn) | 180 |
| Vesta | 25 (Dawn) | 100 |
| Jupiter | 27 km (Cassini, the poles from Juno) | |
| Io, Europa, Ganymede, Callisto | 700, 600, 500, 900 (Galileo, Voyager, Juno) | |
| Mimas, Enceladus, Tethys, Dione, Rhea, Iapetus | 100 to 600, in colour (Cassini) | Enceladus 1,500 |
| Titan | 500 (Cassini, near infrared) | |
| Triton | 520 (Voyager 2) | |
| Pluto, Charon | 230 (New Horizons) | 460, 230 |
| Uranus' moons | 1 to 3 km (Voyager 2) | |
| Saturn, Uranus, Neptune | a picture that comes with the app | |

What no spacecraft has seen (the north of Uranus' moons and of Triton, the south of Pluto
and Charon) is one plain, darker tone, and flat. The colours of Saturn's moons, Io, Mercury
and Pluto reach into violet or infrared light and are drawn paler than their maps have
them; those of Venus are a scale for how strongly the ground sends the radar back.

Also there: 15,735 names in the size of what they name (IAU, USGS), 44 landing sites from
Luna 9 to Blue Ghost and Athena, Saturn's rings (`core::rings`), the Sun, and the Earth in
the Moon's sky (`core::body::WorldSky`).

A name clicked is told in the World tab: what it is, how large, after whom it is named,
how high the Sun stands there and the beginning of its Wikipedia article. The tab also
finds places by name, as the search box does while another world is shown.

**Names of places** and **Landing sites** (World tab, `world.show`) take either off.

**Day and night** (World tab) lights the world as the Sun does at the timeline's time.
It is off at first: without cities and air a night side is black. The light band on the
timeline is day and night at the place in view, by the world's own Sun.

**LiDAR view** (World tab, Space → Worlds, `layer.lidarView`), on the nine worlds with
heights and with 3D Terrain on: the ground without its pictures, coloured by height and lit
by a steep hillshade, beside a split or over the whole view. Near the ground the colours
span the heights round what is looked at, from far up all the world has; the Legend tells
them.

Without a network every world shows the coarse picture that comes with the app.

## How it works

Every world is drawn by the Earth's renderer as a globe of the Earth's size
(`core::body`): distances are told times `Body::scale`, heights are handed over divided
by it. `data::tiles::worlds` makes the Web Mercator and polar tiles the renderer asks for
from maps in latitude and longitude, once, and keeps them in the tile cache; the tile
key's release is the world. Layers that belong to the Earth stay off
(`app::worlds::shows`).

`tiles/worlds/maps.rs` is the table of the maps. Where a finer map is laid over a coarse
one it tells only what is finer: how bright the ground is on the whole, and its colour,
stay the coarse map's, so that the edges between pictures do not show. Where it has gaps
the next one is asked.

Relief is drawn from as far away as the mountains are high against their world: from
200 km over the Earth, and from up to twelve times as far (in the Earth's measure) over
Vesta. The LiDAR view keeps it at its full height from any distance.

The air before the ground is integrated along the view (`atmosphere::aerial`) up to nearly
its top over other worlds, not up to 30 km as on the Earth: Mars' volcanoes stand 40 km high
in the globe's measure, and the air tables drew a hatched band over them.

A mountain the sun sets behind shades the air before it (`sun_ridge::SunRidge`: the skyline
toward the sun, measured once a frame from the loaded heights): the sun's glow fades as the
sun nears the skyline. On the Earth too. Rays of light between summits are not drawn.

What nobody serves as tiles comes from archives of our own in the `map-data` release:
`scripts/moon_heights.py` and `scripts/world_maps.py` make them, the workflows "Moon
heights" and "World maps" publish them. While one is not there, the next best map is
drawn. `GLOBECRAFT_WORLD_MAPS` names a folder to take them from instead. The pictures that
come with the app are from `scripts/world_pictures.py` and `scripts/planet_maps.py`, names
and landing sites from `scripts/world_names.py`.

## Not there

Heights of the moons but for ours, Enceladus and Charon; Saturn's small moons. Jupiter,
Saturn, Uranus and Neptune show the clouds of one time.
