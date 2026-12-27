# The night sky

Looks up from a place of the Earth at the time the app shows, with the engine the phone's
star view has (desktop plan, step 1).

## Opening it

- Ribbon → Space → **Night Sky** (from the middle of the view), right-click on the
  globe → **Night sky from here**, Command Search, or the assistant (`world.sky`,
  `sky.find`).
- **Back to the globe** in its tab or Escape closes it. Without its tab the view stays
  open and shows two buttons: back to the globe, and to the tab.

## What it shows

| What | From |
| --- | --- |
| Stars the eye sees there, and those a glass that enlarges as much would show (down to magnitude 10.5) | HYG 4.1, AT-HYG 3.2 |
| 1,581 galaxies, nebulae and star clusters: a soft light at first, 176 of them as pictures when looked at closer | OpenNGC; ESO, ESA/Hubble, NOIRLab |
| The Sun, the Moon, the planets with their faces, and 17 of their moons | `core::celestial`, `core::planets`, `render::close_up` |
| Space stations and bright satellites, and the next pass of the one picked | CelesTrak, SGP4 |
| Trains: satellites launched together in the last 30 days that still fly in line, as one thing with their number | CelesTrak, SGP4 |
| Comets near the Sun and the brighter asteroids (Ceres, Vesta …), as bright as they stand to the Sun and to us | NASA/JPL Small-Body Database, `data::small_bodies` |
| The air's colours by day, in twilight and in moonlight, the light of cities, the Milky Way | `render::night_sky`, `data::light_pollution` |
| The land's outline | the globe's elevation, `render::horizon` |

Drag looks around, the wheel or a pinch looks closer at what is under the pointer, arrow
keys and + − do the same. Closer than 30° the view goes along with the sky, or stays on
what was found. A click picks, a second one lets go, a double click goes there.

Below the horizon the ground is drawn as if it were glass: the sky on the other side of
the Earth, always as dark as can be (`sky.ground`, **See through the ground**). What
stands out now and how many stars are seen count only what is up.

The tab holds the search, what is known of what is picked (with the beginning of its
Wikipedia article in the interface's language), how dark the sky is (as it is here, or a
class of the Bortle scale) and the field of view. The timeline moves the sky.

## Code

`apps/globecraft/src/app/night.rs` holds the view (input, movement, commands); in `night/`,
`reckon` works things out beside the interface, `sky_painter` draws, `facts` words the
cards, `names` finds things, `pane` is the tab and the legend. Projection and the sky's
turning are in `globecraft_render::sky_view`, satellites in `globecraft_render::sky_craft`.

`night_sky_screenshots` (manual) takes pictures of it all.
