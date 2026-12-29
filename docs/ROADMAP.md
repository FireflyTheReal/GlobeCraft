# GlobeCraft roadmap

The plan from 0.8.2 on, agreed with Julien on 2026-12-29, and what the app has. First what is
left, then what is there. A line moves from the first part to the second when it is on `main`.
How each feature works is in [features/](features/), every command in
[COMMANDS.md](COMMANDS.md), older plans and measurements in the
[history](plans/2026-12-27-roadmap-history.md).

| Release | What people get | Why in this place |
| --- | --- | --- |
| [0.9](#09-street-view) Street view | Sharp 360° photos, arrows on the ground, a figure to drop on the map, on computer and phone | The most asked for, and half of it is there |
| [0.10](#010-coming-from-google-earth-pro) Coming from Google Earth Pro | My Places taken over, 3D models, Shapefile, GeoPackage, flight simulator | Out before **2027-06-25**, when Google ends its downloads |
| [0.11](#011-newer-and-sharper-pictures) Newer and sharper pictures | Satellite pictures days old, countries' own aerial photos, pictures after disasters | Free, no key |
| [0.12](#012-getting-around) Getting around | Directions, how far in 15 minutes, buses and trains | Rests on free servers of others |
| [0.13](#013-the-same-everywhere) The same everywhere | The same places on computer and phone, the phone's missing features | Many screens, little risk |
| [0.14](#014-the-collected-data) The collected data | Weather, sea, energy, history and nature from the 60 sources left | Small pieces; some may come earlier |

Sizes: **S** one part of the code, **M** several parts, **L** a new subsystem or many screens.

## Decided

- The order of 0.9 to 0.13 (Julien, 2026-12-29). 0.14 gathers the data that belongs to none of them.
- "Open in Google Maps" comes: a link into the browser, nothing of Google's in the app.
- New libraries: `shapefile`, `proj4rs`, `kamadak-exif`, `rmcp`.
- Transitous is used without asking first; the app's traffic is small (0.12 has the limits).
- Mapillary: one key for the whole app is what its terms describe (0.9, step 11).

## Rules for every item

- Desktop and phone get it together where the engine is shared; otherwise the phone's part
  stands in 0.13.
- Every action is a command, every text is in all six languages, every layer has a legend.
- A source's terms are read again before it is built, and it goes into `CREDITS.md` and the
  [network policy](NETWORK_POLICY.md). No published terms: off until switched on.
- No key in the repository. No hosting of large data; small files of our own go into the
  `map-data` release.
- Shared free servers are asked only when the user does something, answers are kept, and a
  refusal is told in plain words.
- Done means: checks green, looked at on screen, tried by Julien.

# What is left

## 0.9 Street view

Today: Panoramax without a key and Mapillary with the user's, on the desktop. Three faults:
360° photos are loaded 2,048 pixels wide (originals mostly 5,760, some 12,288), the camera's
pitch and roll are ignored, and ◀ ▶ follow one recording only, so one cannot turn at a crossing.

| # | Item | How | Size |
| --- | --- | --- | --- |
| 1 | Sharp 360° photos | Show the `sd` picture at once, then only the pieces in view (`asset_templates.tiles`, `tiles:tile_matrix_sets`: 8 × 4 of 720 pixels, or 16 × 8) over it, on the mesh of `panorama.rs`. About 12 pieces, 25 MB instead of 66 MB. A piece's size can be a fraction (687.5): place it by fractions of the picture | M |
| 2 | Level horizon | Turn the sphere by `pers:pitch` and `pers:roll` | S |
| 3 | Arrows on the ground | Neighbours from the photo tiles in memory, and the links `prev`, `next`, `related` of the photo's own address (`/collections/{id}/items/{id}`; `/search` has no `related`). The nearest per direction gets an arrow, flat on the street | M |
| 4 | Click to go there | The click's line meets ground or building; the nearest photo opens, turned the same way | S |
| 5 | The figure | Dragged from the navigator; while held, blue lines show where photos are and it snaps to the nearest. On letting go the camera flies to eye height and the photo fades in | M |
| 6 | Smooth steps | First zoom and cross-fade (S). Then both photos projected onto terrain and buildings with the camera moving between, as MapillaryJS (MIT) does (L) | S, L |
| 7 | Time | Older and newer photos of a spot as a row of dates | S |
| 8 | On the phone | Steps 1 to 4 come with the engine; new are the screen and turning the phone to look (the night sky's camera mode reads that sensor) | M |
| 9 | Markers hidden by houses | Tested against buildings as against ridges | S |
| 10 | Walking where there is no photo | Eye height through terrain and buildings, with collision, along streets; says that it is a model | M |
| 11 | Mapillary without typing a key | One key for the app, put in at build time from a secret of the release workflow, never in the repository. The user's own key goes first. Show Mapillary's logo with a link | S |
| 12 | Amsterdam's panoramas | No key, 8,000 pixels, `adjacencies` gives the neighbours; CC BY 4.0 | S |
| 13 | Wikimedia Commons photos | A layer of its own, the licence with each photo | S |
| 14 | "Open in Google Maps" | `google.com/maps/@?api=1&map_action=pano&viewpoint=…` in the browser; on the phone the Maps app | S |

**Order:** 1, 2, 14, 3, 4, 7, 11, 5, 6 (fade), 8, 9, 12, 13, 10, 6 (projection).

**Coverage** decides how it feels. Photos in a box about 1.5 km wide in the centre, 360° ones in
brackets (an answer holds 1,000 at most): Amsterdam 1,000+ (999), Lyon 1,000+ (865), Brussels
1,000+ (747), Paris 1,000+ (499), Taipei 1,000+ (343), Munich 774 (17), Tokyo 377 (56), Madrid 68
(48), London 51 (0), Berlin 19 (1), New York 4 (0). Step 11 matters most outside France, Belgium
and the Netherlands.

**Terms**

- Panoramax: open licences, also offline. It answers 429 to many searches in a row.
- Mapillary: [its terms](https://www.mapillary.com/terms) (§ 11.1) ask that each *app* is
  registered and has its own ID; they do not speak of a key per user. OpenStreetMap's editor iD
  and Meta's own Rapid carry theirs in public code. Limits per app: 50,000 map tiles a day,
  10,000 searches a minute. A key in a program can be read out; Mapillary can then block it and
  the next release carries a new one. Not allowed: use for live navigation (§ 5.1), so its photos
  stay out of 0.12's directions. Picture addresses expire: keep the photo's number, not the address.
- Google: its [terms](https://cloud.google.com/maps-platform/terms) (3.2.3 e) forbid Street View on
  one screen with another map. [Links](https://developers.google.com/maps/documentation/urls/get-started)
  need no key and no permission.
- Not used: Vienna (download only, would need hosting), KartaView (unreliable since October 2026),
  Apple Look Around (paid membership, own map), Bing Streetside (gone).

## 0.10 Coming from Google Earth Pro

[Google ends the downloads](https://support.google.com/earth/answer/168344) on 2027-06-25;
installed copies keep working. People miss measuring, overlays, the flight simulator and the speed
of a desktop app in the web version.

| Item | How | Size |
| --- | --- | --- |
| Take over My Places | Find Google Earth's `myplaces.kml` in its usual folder on each system, show what is in it, import it whole, then list by name what could not be read | S |
| 3D models in KML (left out now) | COLLADA with `quick-xml`, glTF with `gltf`; drawn by the building pass with position, heading, scale | M |
| Photo and screen overlays (left out now) | PhotoOverlay opens in the street view viewer; ScreenOverlay lies over the globe | S |
| Shapefile, GeoPackage | `shapefile`, `rusqlite`; `proj4rs` for other projections; then drawn as GeoJSON is | M |
| Tables with addresses | Nominatim, one a second, with progress and stop, answers kept | S |
| Flight simulator | Lift, drag, thrust, stall at a fixed step over our terrain; cockpit view and controllers are there; starts on a runway or in the air | M |
| Volume | Earth to add or remove in a measured area, against a level or a plane through its edge, with the terrain's resolution | S |
| "Coming from Google Earth Pro" | A help page: where each thing is, what differs | S |

## 0.11 Newer and sharper pictures

| Item | How | Size |
| --- | --- | --- |
| This week from space, 30 m | GIBS `HLS_L30_…` and `HLS_S30_Nadir_BRDF_Adjusted_Reflectance`, two days old when tried; gaps filled with the days before, the timeline picks the date | S |
| Countries' own aerial photos | Over the base map where they exist, a registry like the regional terrain's, each with its date. Answered without a key: Switzerland, Netherlands, France, Austria, Spain, Thuringia, USA. No answer from the workspace: Poland, North Rhine-Westphalia | M |
| Sentinel-2 at 10 m | The least cloudy recent picture from Earth Search (STAC). `tiles/cog.rs` reads heights so far and has to learn colour; the user's own Cloud-optimised GeoTIFF opens with it | M |
| Drone and disaster pictures | OpenAerialMap (21,492 pictures, CC BY 4.0): outlines, a click shows it where it is offered as tiles | S |

## 0.12 Getting around

| Item | How | Size |
| --- | --- | --- |
| Directions: car, bicycle, on foot | FOSSGIS' [routing servers](https://routing.openstreetmap.de/about.html). One request per finished route, never while dragging. The line lies on the terrain with its height profile; fly it as a tour, save it as a path | M |
| How far in 15 minutes | Valhalla's isochrone, drawn like the viewshed | S |
| Buses and trains | [Transitous](https://transitous.org/api/): departures at a clicked stop, journeys from A to B | M |
| About a place | Opening hours, phone and website from OpenStreetMap on a click | M |

**Limits:** the routing servers allow one request a second, no heavy use, and want credit and a link
to correct the map. Transitous wants the app's name, version and contact in the user agent and a
link to its sources, and asks to hear from apps above about 720 journey searches a day, all users
together. So journeys are searched on a click only, and if GlobeCraft grows past that, we write to
them. A setting takes the address of one's own server for both.

## 0.13 The same everywhere

| Item | How | Size |
| --- | --- | --- |
| The same places on computer and phone | Both write to a folder the user shares already (Nextcloud, Dropbox, Syncthing). Each place has a number and the time of its last change, deleted ones are remembered; changed on both sides, both versions stay | L |
| Your photos on the map | Position and direction from each file (`kamadak-exif`), shown like street photos; nothing is uploaded. First step to the field notebook | S |
| Control by AI assistants | A local MCP server (`rmcp`) over the commands; off at first, this computer only, with a password; deleting asks in the app | M |
| Phone: Wayback compare | The slider over the shared engine | M |
| Phone: own files | GeoJSON, GPX, MBTiles, PMTiles through Android's file picker | M |
| Phone: flat map, posters, making tours and their movies | As on the desktop, simpler screens | L |
| Phone: assistant | The user's own key | M |
| Phone: point clouds and the LiDAR view | With care for memory | L |

## 0.14 The collected data

[DATA_SOURCES.md](DATA_SOURCES.md) lists 205 sources. Compared with the app on 2026-12-29: 75 are in
it or replaced by something better, **60 can be added without hosting**, 32 need preparing and a
place for the result, 9 need the user's key, 18 are not usable, 11 are only for reading. About 20 of
the services were asked that day and answered.

| Subject | What is left | Size |
| --- | --- | --- |
| Weather and sea, live | Tides, buoys, airport weather, US and German warnings, flood forecast, ECMWF beside GFS | S each |
| Volcanoes and storms | All volcanoes with their eruptions; past hurricanes on the timeline | S each |
| History | Ancient places (Pleiades, 41,000), Wikidata sites, World Heritage, wrecks, geoglyphs; a LiDAR showcase (Stonehenge, Maya, Acre); old maps of Scotland and the Netherlands on the timeline (terms open) | M |
| Energy | US wind turbines, power lines, solar yield at a place, mines and plants, large emitters | S each |
| Nature | Species (GBIF) and fossils at the cursor, animal tracks, magnetic anomalies | S each |
| National maps | Topographic maps of Switzerland, the Netherlands, Norway; Poland, Denmark, Sweden, Finland, Italy's regions | M |
| Land and trade | Field parcels (France first), port traffic | M |

- **Need preparing (32):** ocean currents, wind and solar atlas, land cover, soil, crops and
  irrigation, climate, rivers, population, glaciers, US wrecks and old maps, satellite embeddings.
  Coarse world maps of some fit into `map-data` (ask Julien for each file). Land cover and soil open
  today through the Living Atlas search.
- **With the user's key (9):** fishing vessels, airspace, Korean and Chinese maps, Europe's power
  grid, US wind and solar data, OpenTopography.
- **Heights** ([research](research/ELEVATION_SOURCES.md)): Hong Kong at 0.5 m, the seabed along the
  US coasts, surfaces for the USA and Poland, point clouds beyond France (USA, Netherlands, Spain,
  Switzerland). Japan, Portugal and Spain come with Mapterhorn.

## Between the releases

| Item | Size |
| --- | --- |
| Waves on the ocean | M |
| Small worlds throw shadows on themselves | M |
| 120 Hz screens looked at; the building mesh kept on the graphics chip | M |
| Earth Timelapse and more historic maps on the timeline | M |
| Borders as each country sees them (needs another source) | M |
| GeoParquet; WMTS in other projections | L |
| Pane presets: Explore, Measure, Present | S |
| Phone: passing asteroids and the Sun's picture of the day in the solar system | S |
| Play Store: terms of the maps, privacy page, testing | L |
| Native readers for Spanish, French and Japanese | (needs people) |

**Bigger ideas**, none begun: story maps, a classroom kit with quizzes, a field notebook with photos
and notes, an audio globe for blind users, ambient sound, a view shared by two people, virtual
reality (360° photos would suit it best), a version for the browser.

## Waiting for Julien

- For 0.9, step 11: register "GlobeCraft" at Mapillary's developer page (free) and store the client
  token as a secret of this repository named `MAPILLARY_APP_TOKEN`. Until then the user's key works
  as before.
- Whether other worlds are drawn by the phone's graphics chip for everybody; it is a switch, off at
  first.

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
- Mapillary's ◀ ▶ were never tried with a key.
- The weekly check of the webcam sources is refused by some of them (403 for GitHub's
  machines); the app is not affected.

## Not planned

- Google's 3D tiles, Street View inside the app, or taking Google's or Apple's maps: their
  terms forbid it.
- Reviews and star ratings (no free source); directions without internet for now.
- Streets as gaussian splats: nobody publishes them openly at that scale.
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
