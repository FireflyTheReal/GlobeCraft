# The Sun and eclipses

Today's Sun, what it sends towards the Earth, and the eclipses to come (desktop plan,
step 5).

## Getting there

Ribbon → Space → **Sun and Eclipses**, Command Search, or the assistant (`world.sun`,
`sun.picture`, `sun.large`, `sun.eclipse`, `sun.eclipses`).

## What the tab shows

| What | From |
| --- | --- |
| The newest picture in six lights: surface, magnetic fields, loops, corona, lower air, flares | NASA's Solar Dynamics Observatory, `latest_1024_…`, again every 15 minutes |
| The same over the whole globe view, to look closer at (wheel, drag, double click) | `latest_4096_…`, asked for when it is opened |
| Sunspot number and groups, the chance of an M flare, the last flare | NOAA SWPC, every 10 minutes |
| Kp for every three hours, measured and forecast for three days, and how far from the poles aurora then reaches | NOAA SWPC |
| Every eclipse from 1900 to 2100, 455 of the Sun and 462 of the Moon | `core::eclipses` |

In the solar system view the Sun carries the newest picture of its surface for 20 days
from when it was taken, turning with it (once in 25.38 days, its axis tilted 7.25°). The
far side, which no picture shows, is plain.

## The calendar

The list can keep to the Sun, to the Moon, to total and annular eclipses, and to those
seen in the middle of the view. A year typed in, −10, +10 and Next lead through it.

## An eclipse on the globe

A click in the list sets the time to when the eclipse is greatest and flies there.

- Of the Sun: the path within which it is hidden wholly (or but for a ring), the time every
  ten minutes along it, the shadow at the time shown, and the ground the darker, the more
  of the Sun is hidden. Below: what is seen in the middle of the view, and when.
- Of the Moon: the line up to which it is up, and how high it stands in the middle of the
  view.
- **Let it pass** plays it, twelve minutes a second. ✕ takes it off and goes back to now.

## How it is worked out

`scripts/eclipses.py` makes `core/src/eclipses/table.bin` once: for each eclipse the places
of the Sun and the Moon from JPL's DE440 as polynomials (within 2 m of it), and for those
of the Sun the Moon's edge as it stands that day, with its mountains and valleys, from
LOLA's heights. The app only reads polynomials: all 917 eclipses take 63 ms, a path 45 ms.

- What is seen at a place uses the Moon's true edge, the Sun's radius of 696,000 km (its
  bright edge for totality 696,232 km) and the height of the ground.
- The path's lines are drawn for a round Moon at sea level: the true edges are up to some
  2 km off.
- The Earth's shadow on the Moon is that of a flattened Earth with 87 km of air (Herald and
  Sinnott).
- The turning of the Earth (`core::earth_turn`) is measured up to 2026 and forecast by the
  US Naval Observatory to 2033. After that nobody knows it well: 77 s are assumed for 2050
  and 100 s for 2100, and half a minute more or less moves a path by some 10 km to the
  east or the west.

Held against NASA's catalogues of 1901 to 2100, none is missing and none is too many; the
time of the greatest eclipse is within 1 s for the Sun and 3 s for the Moon. One kind
differs: 3 March 1988 is a hair penumbral here and partial there. Totality is 3 s shorter
on average than in the catalogue, which takes the Moon as round.
