# The solar system

The Sun, the planets and their moons, asteroids and comets in the globe's place, as they
stand at the app's time (desktop plan, steps 3 and 4).

## Getting there and about

- Ribbon → Space → **Solar System**, Command Search, or the assistant
  (`world.solarSystem`, `space.find`), or zooming out on where the globe goes no
  farther (half as far again, without a pause). The view draws back from the world shown, over the
  point one was over.
- Drag turns the view, the wheel and + − go nearer or farther, a click picks, a double
  click flies there. Going down to a world with maps lands on its globe.
- Ribbon → Space → **Small Worlds**, or the list in the tab, flies to a body whose true
  shape is known.
- The tab has the search, two views of the whole, what is known of what is picked, the
  brightest comets, the asteroids passing the Earth in the next 60 days (a click shows the
  pass), and how fast the time runs. Escape or **Back to the globe** leads
  back; without the tab the view stays open.

## What it shows

| What | From |
| --- | --- |
| The Sun, the Moon and the planets | SOFA (`core::celestial`): planets to 1′ |
| 31 moons on their ways, Charon and Dimorphos | `core::planets`, `core::body` |
| 28 true shapes: Phobos, Deimos, Hyperion, Phoebe, ten small moons of Saturn (Janus, Epimetheus, Prometheus, Pandora, Helene, Atlas, Pan, Telesto, Calypso, Daphnis), Eros, Bennu, Itokawa, Lutetia, Psyche, Didymos and Dimorphos, Donaldjohanson, Steins, Apophis, Arrokoth, the comets 67P, Tempel 1 and Hartley 2 | `data::shapes`, `render::shape_view`: `scripts/shapes.py` from the missions' models |
| Orbits as they are on that day | `core::orbits`, by place and speed |
| 11,507 asteroids (all brighter than H 11.6, and known ones) and 341 comets | `small-bodies.bin` (`scripts/small_bodies.py`): JPL's Small-Body Database; the known ones and the periodic comets with their orbits of today from Horizons |
| Comets near the Sun now, asteroids passing the Earth | JPL's services, every 6 hours |
| Globes with maps, lit by the Sun, flattened as they are | `render::space_view`, `scripts/world_pictures.py` |
| Saturn's rings, 2,048 steps from the innermost to the outermost, lit and unlit side, with the planet's shadow | `core::rings`: a star seen through them by Cassini's UVIS (`scripts/saturn_rings.py`) |

Everything is in true size and at its true distance: from afar the planets are dots.

## How exact it is

Small bodies move on the ellipse (or hyperbola) they are on now: within months of today to
some thousandths of an au, but decades away Jupiter's pull makes them drift from it. A
comet's brightness follows JPL's formula and can be off by a magnitude or two. An
asteroid's size, where it is not measured, is guessed from its brightness.

The moons stand within a quarter of a degree of where JPL has them, seen from their
planet; Hyperion, which Titan drives to and fro, within 2, Phoebe within 1 (2005 to 2045).
The small ones at Saturn's rings pull at each other: Prometheus is within 1 degree,
Pandora and Janus within 2, Atlas within 3, Epimetheus within 5. JPL tells Daphnis' way
until January 2018 only: later it is a guess.

The shapes turn as fast as they were measured to; how they stood at a given hour is known
only for those the IAU lists (Phoebe, Eros, Bennu, 67P, Lutetia, Steins). Hyperion
tumbles: nobody can tell how it stands. They throw no shadows on
themselves; their hollows are darker because less of the sky is open to them. Psyche and
Apophis are from radar and are smoother than they really are.
