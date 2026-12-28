# What GlobeCraft has, and what is left

Checked against the code on 2026-12-27. One place for the whole picture: first what is
left, then what is there. A line moves from the first part to the second when it is on
`main`. How each feature works is in [features/](features/), every command in
[COMMANDS.md](COMMANDS.md), older plans and measurements in the
[history](plans/2026-12-27-roadmap-history.md).

Sizes: **S** hours, **M** a day or two, **L** a week or more.

# What is left

## Next: release 0.8.0

Version, [notes](releases/v0.8.0.md) and settings fixture are in; the steps are in
[RELEASING.md](RELEASING.md). The tag is Julien's.

## Later

**Maps and data**

| Item | Size |
| --- | --- |
| Borders as each country sees them (needs another source) | M |
| Heritage: Pleiades and Wikidata sites; a LiDAR showcase (Stonehenge, Maya, Acre) | M |
| Species seen at the cursor (GBIF) | S |
| Field parcels, land cover (WorldCover) | M |
| Japan's heights from GSI; Portugal and Spain at 0.5 m would need hosting | M |
| Historic maps and Earth Timelapse on the timeline | M |
| GeoParquet and Cloud-optimised GeoTIFF from the user; WMTS in other projections | L |

**Picture and speed**

| Item | Size |
| --- | --- |
| Waves on the ocean | M |
| Small worlds throw shadows on themselves | M |
| 120 Hz screens looked at; the building mesh kept on the graphics chip | M |
| GPU in the release builds for Windows and Linux, once somebody ran it there | S |

**Interface**

| Item | Size |
| --- | --- |
| Pane presets: Explore, Measure, Present | S |
| Native readers for Spanish, French and Japanese | (needs people) |

**Phone**

| Item | Size |
| --- | --- |
| Flat map, Wayback compare, posters, making tours and their movies | L |
| Passing asteroids and the Sun's picture of the day in the solar system | S |
| Point clouds and the LiDAR view | L |
| The assistant | M |
| Store release: terms of the maps, privacy page, Play testing | L |

**Bigger ideas**, none begun: story maps, a classroom kit with quizzes, a field notebook
with photos and notes, an audio globe for blind users, ambient sound, a view shared by two
people, a version for the browser.

## Known faults and limits

- The other worlds once froze a phone (Pixel 10 Pro, preview 17). The cause in the graphics
  chip's programs is suspected, not proven, so the processor draws them there. A switch in
  the phone's settings, off at first, gives them to the chip in small, watched pieces; no
  phone has tried it yet.
- A faint step where fine relief begins at 85.05° seen from past it.
- Posters and the screenshots above Normal leave out borders, names, buildings and planes.
- Offline regions of other worlds leave out the poles past 85°, and Mars' finest map (its
  terms forbid copies).
- Starlink trains are found from CelesTrak's list of the last 30 days; seen in the app once,
  not yet compared with a real pass.
- The dependency audit is red since 2026-12-26: RUSTSEC-2026-0724 in `zbus` 5 (Linux only,
  through egui's screen reader support). The patch is in version 6, which egui does not take
  yet.
- Ryugu has no true shape: the terms of its model are not checked.
- The weekly check of the webcam sources is refused by some of them (403 for GitHub's
  machines); the app is not affected.

## Not planned

- Google's 3D tiles, or taking Google's or Apple's maps: their terms forbid it.
- Hosting big data sets of others. Small ones of our own are in the `map-data` release.
- A key in the repository, sources without published terms switched on by default.
- A notarised macOS build (Julien, 2026-12-26), an iPad app (2026-12-22).

# What is there

| Area | On the desktop | Phone |
| --- | --- | --- |
| **Globe** | Imagery to street level, historical imagery (Wayback) with compare, OpenStreetMap, topographic; WGS 84 and other Earth models; flat map; true polar maps | Imagery, look around |
| **Relief** | 3D terrain to 0.5 m from 20 national models, the seafloor, surfaces with trees and roofs, height colours and hillshade (LiDAR view), point clouds of France | 3D terrain |
| **Buildings** | 3D worldwide (Overture), national models of seven countries, Japan's with photographs, trees, shadows, lit windows | 3D worldwide and national |
| **Light and air** | The Sun, sunsets by physics, shadows, night lights, glint, aurora, clouds in 3D and of the past; air on Mars, Venus, Titan and Pluto | The same light, air on worlds |
| **Map** | Borders, disputed borders, place names in six languages, roads, rail, airports, rivers, parks, places of interest with symbols, time zones, sea areas; every line's style | Borders, names, roads |
| **Live** | Planes with route and track, ships with voyage, satellites, trains of storms, lightning, earthquakes at depth, fires, disasters, webcams with video, traffic, airport boards | Planes, ships, satellites, webcams, weather |
| **Weather and Earth** | Wind at six heights, radar, temperature, pressure, air quality, smoke, ozone, sea ice, forest loss, light pollution | Wind, radar, clouds, light pollution |
| **Time** | One timeline for sun, clouds, planes and data; loops; saved as a movie | Ruler of the day |
| **Night sky** | 527,000 stars, 1,581 galaxies and nebulae, planets, 31 moons, comets and bright asteroids, the Milky Way, satellites and Starlink trains, Bortle scale, search | The same (its names and lists are shorter), with the camera behind, red light |
| **Mountain view** | | Outlines and names of summits over the camera |
| **Solar system** | From outside in true size: planets, 31 moons, 11,848 small bodies, 28 true shapes, Saturn's rings | The same, without the passing asteroids and the Sun's picture of the day |
| **Other worlds** | 29 globes with maps, nine with relief and the LiDAR view, 15,800 names, every landing site, day and night, sunsets; one's own places, tours and offline regions there | The same without the LiDAR view; a tour is played there, not made |
| **Sun and eclipses** | The Sun today, eclipses 1900 to 2100 with path and calendar | |
| **My Places** | Placemarks, paths, areas, pictures on the ground, folders, network links, tours; KML and KMZ with icons, styles, holes, tracks and other worlds, GeoJSON, GPX; undo | Placemarks on any world; KML's places, lines and tours |
| **Measuring** | Lines, areas, height profile, line of sight, viewshed | The same; on other worlds lines, areas, profile |
| **Tours** | Recorded or built stop by stop, with the time, over several worlds and space; saved as MP4 | |
| **Your own data** | A library of 25 sources; any WMS, WMTS, XYZ, ArcGIS service or OGC API looked into by its address; nine open data portals searched (CKAN, STAC); Living Atlas; GeoJSON, CSV, GPX, MBTiles, PMTiles | |
| **Offline** | Regions with imagery, terrain, map, buildings and models | Areas with imagery, terrain, buildings; of other worlds, too |
| **Assistant** | Runs every command, answers about the data in view, sees the picture when asked to, keeps its conversations; Anthropic, OpenAI, Gemini, OpenRouter, Ollama on this computer | |
| **Out of it** | Screenshots to 8 times the screen, posters (PNG, PDF), movies, view links | Share the view |
| **Interface** | Ribbon, panes, command search, shortcuts, controllers; English, German, Spanish, French, Japanese, Portuguese; keyboard use, Reduce Motion, high contrast | The same six languages, a welcome at the first start, less motion |
| **Runs on** | Windows, macOS, Linux, FreeBSD; graphics chip or processor | Android |
