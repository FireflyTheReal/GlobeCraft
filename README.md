<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/branding/globecraft/logo/globecraft-lockup-horizontal-dark.svg">
    <img src="assets/branding/globecraft/logo/globecraft-lockup-horizontal-light.svg" alt="GlobeCraft" width="420">
  </picture>
</p>

**A small, fast 3D globe for your desktop and phone.** Fly anywhere on Earth, look at satellite
imagery, borders and names, follow live aircraft, ships and weather, and measure
distances. Free and open source, for Windows, macOS, Linux and Android.

![GlobeCraft showing Europe and the Middle East on the globe, with country borders, the Layers ribbon and the navigator](assets/repository/globecraft-app.png)

## Get it

1. Open the [latest release](https://github.com/FireflyTheReal/GlobeCraft/releases/latest).
2. Download the file for your device:
   - **Windows:** the `.msi` installer (or the portable `.zip`)
   - **Mac (Apple Silicon):** the `.dmg`. Drag GlobeCraft to Applications. The first
     time, macOS may block it: open it once, then choose **System Settings → Privacy &
     Security → Open Anyway**.
   - **Linux:** the `.AppImage`, or the `.deb` / `.rpm` / Flatpak / Snap package
   - **Android** (11 or later, 64-bit ARM): the `.apk`. Allow your browser to install
     apps when Android asks.
3. Start GlobeCraft. It needs an internet connection to load maps.

On a computer, GlobeCraft updates itself when a new release is out (you can turn this off
in Settings). On Android, install the new `.apk` over the old one.

## Use it

| To… | Do this |
| --- | --- |
| Turn the globe | Drag with the mouse, or use the arrow keys |
| Zoom | Mouse wheel, or `+` / `−` |
| Tilt or rotate the view | Right-drag, or Shift + drag |
| Fly to a place | Type it in the search box, or double-click the globe |
| Point north again | Press `N` |
| Find any command | `Ctrl/⌘ + K` (Command Search) |
| Ask in plain words | Open the **Assistant** pane (needs your own AI provider key) |
| See which services the app contacts | **Settings → Network** |

The tabs at the top hold everything else: **Layers** (borders, names, grid, terrain),
**Live** (aircraft, ships, satellites, rain radar, clouds, traffic), **Places**
(your placemarks and KML files), **View** and **Settings**.

## What it can do

- Satellite, street and topographic maps, historical imagery by date (with a swipe
  compare), and 3D terrain you can tilt to the horizon
- Country, state and municipal borders with names, streamed in as you zoom
- Live aircraft, ships, satellites, rain radar, clouds and traffic
- Street view: free 360° photos from Panoramax and Mapillary to walk through, with names,
  the same spot on other days, driving along, measuring, your own photos, and a VR headset
  on Windows and Linux (OpenXR)
- Placemarks and KML/KMZ files, Shapefiles, a distance ruler, coordinates in many formats
- The night sky over any place at any time: 9,000 stars (and those a telescope shows),
  1,581 galaxies, nebulae and clusters, the Moon, the planets and their moons up close,
  passes of the ISS, the land's outline and the place's light pollution
- 29 other worlds as full globes, from the Moon at 10 m and Mars at 5 m to Pluto and
  Charon: relief on nine of them, 15,800 names and every landing site, and air on Venus,
  Titan, Pluto and Mars with its blue sunset
- The solar system from the Sun to Pluto at any time: planets and their moons, 11,500
  asteroids, comets as bright as they are now, asteroids passing the Earth, and the true
  shapes of 28 small worlds, such as Phobos, Bennu, Eros and comet 67P
- The Sun today in six lights, sunspots and the aurora forecast; every eclipse from 1900
  to 2100 with the Moon's shadow on the globe
- Real sunlight, atmosphere, night lights, stars, the Milky Way and your own planet images
- National terrain and 3D building models, webcams, weather and offline regions
- Screenshots without the interface (up to 8× the screen), game controllers
- English, Brazilian Portuguese, German, Spanish, French and Japanese

## Build it yourself

Install [Rust](https://rustup.rs) (1.95 or newer), then:

```sh
git clone https://github.com/FireflyTheReal/GlobeCraft
cd GlobeCraft
cargo run --release
```

On Linux you may first need `sudo apt install build-essential pkg-config libgtk-3-dev libxkbcommon-dev libwayland-dev libx11-dev`.

Coming from Google Earth Pro? [Where everything is](docs/FROM_GOOGLE_EARTH_PRO.md), and how to bring
your places.

Developers: start with [the architecture](docs/ARCHITECTURE.md),
[CONTRIBUTING.md](CONTRIBUTING.md) and the [roadmap](docs/ROADMAP.md).
The [network policy](docs/NETWORK_POLICY.md) lists every built-in host, cadence and
user agent.

## When something goes wrong

GlobeCraft writes problems and a short session summary to `globecraft.log` in its cache
folder (`~/Library/Caches/GlobeCraft` on macOS, `~/.cache/globecraft` on Linux,
`%LOCALAPPDATA%\GlobeCraft` on Windows). Settings are kept apart from the caches, in
`~/Library/Application Support/GlobeCraft` (macOS), `%APPDATA%\GlobeCraft` (Windows) or
`~/.config/globecraft` (Linux). Attach it when you [report an issue](https://github.com/FireflyTheReal/GlobeCraft/issues/new/choose).

## Credits

GlobeCraft stands on open maps, data and code from many people and organisations:
Esri, OpenStreetMap contributors, OpenFreeMap, OpenMapTiles, OpenTopoMap,
Mapterhorn, NASA, Natural Earth, OpenSky Network, ADSB.lol, CelesTrak,
RainViewer and more. The full list, with licences, is in **[CREDITS.md](CREDITS.md)**.

Based on [EarthCraft](https://github.com/therichronicles/EarthCraft) by
@therichronicles and @PixelSoftwareStudios. The interface and AI assistant are adapted
from [RustGIS](https://github.com/opengeos/RustGIS) (Apache-2.0).

## Licence

MIT — see [LICENSE](LICENSE).
