# What GlobeCraft has, and what is left

Checked against the code on 2026-12-29 (0.8.2). One place for the whole picture: first what is
left, then what is there. A line moves from the first part to the second when it is on
`main`. How each feature works is in [features/](features/), every command in
[COMMANDS.md](COMMANDS.md), older plans and measurements in the
[history](plans/2026-12-27-roadmap-history.md).

Sizes: **S** hours, **M** a day or two, **L** a week or more.

# What is left

The releases below are a proposal of 2026-12-29 (Julien has not confirmed the order).

## 0.9 Street view

Panoramax is the main source (no key); Mapillary stays with the user's own key.

| Item | How | Size |
| --- | --- | --- |
| Sharp 360° photos (now 2,048 pixels) | The pieces of `asset_templates.tiles` in view over the `sd` picture, on the mesh of `panorama.rs`; a piece's size can be a fraction (687.5) | M |
| Level horizon | Turn the sphere by `pers:pitch` and `pers:roll`, which are ignored now | S |
| Arrows on the ground | Neighbours from the photo tiles in memory and the item's `prev`, `next`, `related` links (`/collections/{id}/items/{id}` only, not in `/search`) | M |
| Click to go there | The click on ground or building, the nearest photo, the same bearing | S |
| A figure to drop on the map | Lines where photos are while it is held; the camera flies to eye height | M |
| Smooth steps | Zoom and cross-fade (S); then both photos projected onto terrain and buildings (L) | S, L |
| Older and newer photos of a spot | A row of dates | S |
| Street photos on the phone | The shared engine, a new screen, the turning sensor | M |
| Markers hidden by buildings | As by ridges now | S |
| Walking where there is no photo | Eye height, terrain and buildings, collision | M |
| Amsterdam's panoramas (CC BY 4.0, no key); Wikimedia Commons as a layer | | S each |
| "Open in Google Maps" | Maps URL, opens the browser; nothing of Google's in the app | S |

Panoramax answers 429 to many searches in a row: ask rarely, keep the answers.

## 0.10 Coming from Google Earth Pro

Google ends its downloads on 2027-06-25.

| Item | How | Size |
| --- | --- | --- |
| Take over My Places | Find Google Earth's `myplaces.kml`, import, list what could not be read | S |
| 3D models in KML (left out now) | COLLADA with `quick-xml`, glTF with `gltf` | M |
| PhotoOverlay and ScreenOverlay (left out now) | The street view viewer; a picture over the globe | S |
| Shapefile, GeoPackage | `shapefile`, `rusqlite`, `proj4rs` | M |
| CSV with addresses | Nominatim, one a second, answers kept | S |
| Flight simulator | Fixed-step model, cockpit view, controllers | M |
| Volume over a measured area | From the terrain | S |
| A help page for the move | | S |

## 0.11 Newer and sharper pictures

| Item | How | Size |
| --- | --- | --- |
| Landsat and Sentinel-2 of the last days, 30 m | GIBS `HLS_L30_…`, `HLS_S30_Nadir_BRDF_Adjusted_Reflectance`; gaps filled with the days before | S |
| Sentinel-2 at 10 m; the user's own Cloud-optimised GeoTIFF | Earth Search (STAC); `tiles/cog.rs` reads heights so far and has to learn colour | M |
| Countries' own aerial photos over the base map | A registry like the regional terrain's. Answered without a key on 2026-12-29: Switzerland, Netherlands, France, Austria, Spain, Thuringia, USA; terms to read for each | M |
| OpenAerialMap | Outlines, tiles where offered (CC BY 4.0) | S |

## 0.12 Getting around

| Item | How | Size |
| --- | --- | --- |
| Directions by car, bicycle, on foot | FOSSGIS' servers: at most one request a second, no heavy use, credit and "fix the map" link | M |
| How far in 15 minutes | Valhalla's isochrone | S |
| Buses and trains | Transitous; tell its team before release | M |
| Opening hours, phone, website of a place | OpenStreetMap | M |

## 0.13 The same everywhere

| Item | How | Size |
| --- | --- | --- |
| The same places on computer and phone | A folder the user shares already; both versions kept on a conflict | L |
| The user's photos by their GPS position | `kamadak-exif`; nothing uploaded | S |
| Control by AI assistants | A local MCP server over the commands (`rmcp`), off at first | M |
| Phone: Wayback compare | | M |
| Phone: own files | | M |
| Phone: flat map, posters, making tours and their movies | | L |
| Phone: assistant | | M |
| Phone: point clouds and the LiDAR view | | L |

## Between the releases

| Item | Size |
| --- | --- |
| Borders as each country sees them (needs another source) | M |
| Land cover (WorldCover; now through the Living Atlas search) | M |
| Historic maps and Earth Timelapse on the timeline | M |
| GeoParquet; WMTS in other projections | L |
| Waves on the ocean | M |
| Small worlds throw shadows on themselves | M |
| 120 Hz screens looked at; the building mesh kept on the graphics chip | M |
| Pane presets: Explore, Measure, Present | S |
| Native readers for Spanish, French and Japanese | (needs people) |
| Phone: passing asteroids and the Sun's picture of the day in the solar system | S |
| Play Store: terms of the maps, privacy page, testing | L |

## Collected data not in the app yet

[DATA_SOURCES.md](DATA_SOURCES.md) lists 205 sources. Compared with the app on 2026-12-29:
75 are in it or replaced by something better, 60 could be added without hosting, 32 need
preparing and a place to host the result, 9 need the user's key, 18 are not usable, 11 are
only for reading. The 60, by subject:

| Subject | What is left | Size |
| --- | --- | --- |
| Aerial photos, national maps | Topographic maps of Switzerland, the Netherlands, Norway; Poland, Denmark, Sweden, Finland, Italy's regions | M |
| Weather and sea, live | Tides, buoys, airport weather, US and German warnings, floods, ECMWF beside GFS | S each |
| Volcanoes and storms | All volcanoes with eruptions; past hurricanes on the timeline | S each |
| Energy | US wind turbines, power lines, solar yield at a place, mines and plants, emitters | S each |
| History | Pleiades, Wikidata sites, World Heritage, wrecks, geoglyphs; a LiDAR showcase (Stonehenge, Maya, Acre); old maps of Scotland and the Netherlands (terms open) | M |
| Nature | Species (GBIF) and fossils at the cursor, animal tracks, magnetic anomalies | S each |
| Land and trade | Field parcels (France first), port traffic | M |

Heights ([research](research/ELEVATION_SOURCES.md)): Japan, Portugal and Spain come with
Mapterhorn. Left are Hong Kong at 0.5 m, the seabed along the US coasts, surfaces for the
USA and Poland, and point clouds beyond France.

**Bigger ideas**, none begun: story maps, a classroom kit with quizzes, a field notebook
with photos and notes, an audio globe for blind users, ambient sound, a view shared by two
people, virtual reality, a version for the browser.

## Known faults and limits

- The other worlds once froze a phone (Pixel 10 Pro, preview 17). The cause in the graphics
  chip's programs is suspected, not proven, so the processor draws them there. A switch in
  the phone's settings, off at first, gives them to the chip in small, watched pieces; it
  worked on one Pixel 10 Pro (2026-12-29).
- A faint step where fine relief begins at 85.05° seen from past it.
- Posters and the screenshots above Normal leave out borders, names, buildings and planes.
- Offline regions of other worlds leave out the poles past 85°, and Mars' finest map (its
  terms forbid copies).
- Starlink trains are found from CelesTrak's list of the last 30 days; seen in the app once,
  not yet compared with a real pass.
- Ryugu has no true shape: the terms of its model are not checked.
- The weekly check of the webcam sources is refused by some of them (403 for GitHub's
  machines); the app is not affected.

## Not planned

- Google's 3D tiles, Street View inside the app, or taking Google's or Apple's maps: their
  terms forbid it.
- Reviews and star ratings (no free source); directions without internet for now.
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
