# Network policy (roadmap 10.6)

**Status:** implemented 2026-11-05.

GlobeCraft has no analytics, telemetry or crash-reporting endpoint. It contacts a
service only for the map, data or action the user is using. This document is the
reference for which hosts those are, how often the app asks them and what identity
it sends.

The table is data: `globecraft_data::network::SERVICES` lists the static services,
and `network::tile_services()` derives the basemap rows from
`crates/globecraft-data/src/tiles/sources.json`. The Settings page renders that table
instead of keeping its own copy, so a new tile source appears there automatically.

## What the app may contact

| When | What is contacted |
| --- | --- |
| The globe is visible | The selected basemap's tile host; OpenStreetMap vectors for borders and names come from GlobeCraft's map-data release on GitHub |
| Buildings are on and the camera is below 4 km | Overture Maps' tile bucket on Amazon S3: its folder list once, to find the newest monthly release, then that release's `buildings.pmtiles` |
| The user searches | Nominatim for results; Photon for suggestions while typing |
| A live layer is on | Its provider: OpenSky/ADSB.lol, Open Waters AIS (Digitraffic while it fails), NOAA SWPC, GDACS, NOAA GOES (AWS), OpenAQ (with a key), NOAA GFS, CelesTrak, RainViewer, Matt Eason's clouds or TomTom |
| Sunlight is on (live builds) | Matt Eason's water map, for the sun's glint on the sea |
| The user opens historical imagery | Esri Wayback's tile service and its release list |
| A release build checks for updates | GitHub's release API and asset hosts (one check at startup; disabled for development builds and installs the updater cannot replace) |
| The user adds a layer with an address | That address; local files never leave the computer |
| The user sends an assistant message | Only the selected assistant provider, with the user's key |

**Work offline** (File menu, Settings › Network) stops all of the above: every HTTP
client in `globecraft-data` and the assistant's model client return
`Error::Offline` before connecting, and the update check waits until it is turned
off. Tiles, vector sets and data already in the disk caches still show. The status
bar says "Offline" while it is on.

Links that open in the operating system's browser (Wikimedia Commons, a provider's
credit page, the Releases page) are not requests made by GlobeCraft.

## Built-in map and imagery sources

These rows are generated from `sources.json`. `max_parallel` is enforced per source by
the tile downloader, and per host as well: sources on one host (NASA GIBS serves the
night lights and both polar caps) share the largest of their limits, and a 429 or 503
answer to one of them pauses all of them for its `Retry-After`. Stored tiles older than
their source's `revalidate_days` (OpenStreetMap and OpenTopoMap 30 days, Esri imagery
180) are shown at once and asked for again in the background, one at a time and only
while no other tile waits, with `If-None-Match` or `If-Modified-Since`: an unchanged
tile costs a 304 answer without a body. "Prefetch" means tiles just outside the view may be requested
ahead; "visible only" means the source's policy forbids it.

`<version>` is the running version (`0.4.0` at the time of writing).

| Source | Host | Requests in flight | Prefetch | User agent |
| --- | --- | --- | --- | --- |
| Satellite (Esri World Imagery) | `server.arcgisonline.com` | up to 6 at once | prefetch | `GlobeCraft/<version> (educational 3D globe viewer; +https://github.com/FireflyTheReal/GlobeCraft)` |
| Open satellite (Sentinel-2 cloudless 2016) | `tiles.maps.eox.at` | up to 6 at once | prefetch | same as above |
| Historical imagery (Esri Wayback) | `wayback.maptiles.arcgis.com` | up to 6 at once | prefetch | same as above |
| Other worlds (NASA Solar System Treks; Mars also Esri's planetary services; archives of our own in the map-data release) | `trek.nasa.gov`, `astro.arcgis.com`, `github.com`, `release-assets.githubusercontent.com` | up to 6 at once | prefetch; only while another world is shown | same as above |
| Streets (OpenStreetMap) | `tile.openstreetmap.org` | up to 2 at once | visible only | same as above |
| Terrain/Topography (OpenTopoMap) | `tile.opentopomap.org` | up to 2 at once | visible only | same as above |
| Mapterhorn DEM | `tiles.mapterhorn.com` | up to 6 at once | prefetch | same as above |
| Netherlands 0.5 m terrain (AHN4) | `service.pdok.nl` | up to 2 at once | with the elevation tile it refines | same as above |
| Poland 1 m terrain (GUGiK NMT) | `mapy.geoportal.gov.pl` | up to 2 at once | with the elevation tile it refines | same as above |
| Czechia 2 m terrain (ČÚZK DMR 5G) | `ags.cuzk.gov.cz` | up to 2 at once | with the elevation tile it refines | same as above |
| South Tyrol 0.5 m terrain | `geoservices9.civis.bz.it` | up to 2 at once | with the elevation tile it refines | same as above |
| Emilia-Romagna 0.5 m terrain (four models, 2 at once each) | `servizigis.regione.emilia-romagna.it` | up to 2 at once | with the elevation tile it refines | same as above |
| Queensland 1 m terrain (QldDem) | `spatial-img.information.qld.gov.au` | up to 2 at once | with the elevation tile it refines | same as above |
| USA terrain (USGS 3DEP) | `elevation.nationalmap.gov` | up to 2 at once | with the elevation tile it refines | same as above |
| France 1 m terrain (IGN RGE ALTI) | `data.geopf.fr` | up to 2 at once | with the elevation tile it refines | same as above |
| Canada 1–2 m terrain (NRCan HRDEM) | `datacube.services.geo.ca` | up to 2 at once | with the elevation tile it refines | same as above |
| New Zealand 1 m terrain (LINZ) | `nz-elevation.s3-ap-southeast-2.amazonaws.com` (HTTP range reads of COG sheets) | up to 4 tiles at once, 6 range reads each | with the elevation tile it refines | same as above |
| Seafloor (Open Waters) | `tiles.openwaters.io` | up to 4 at once | with the elevation tile it lays depths into, only while the Seafloor is shown | same as above |
| Arctic and Antarctic 2 m terrain (ArcticDEM, REMA) and the EGM2008 geoid | `di-pgc.img.arcgis.com` | up to 2 at once | with the elevation tile it refines | same as above |
| Earth at Night (NASA Black Marble) | `gibs.earthdata.nasa.gov` | up to 4 at once | prefetch | same as above |
| Arctic imagery (NASA Blue Marble, polar) | `gibs.earthdata.nasa.gov` | up to 4 at once | prefetch | same as above |
| Antarctic imagery (NASA MODIS Terra, polar) | `gibs.earthdata.nasa.gov` | up to 4 at once | prefetch | same as above |

The regional terrain models (`tiles/regional.rs`) are asked only for elevation tiles of
zoom 13 to 17 inside their coverage, once per tile and kept on disk; each answer may take up
to 60 s (ČÚZK took 13 to 24 s on 2026-12-08), so an elevation tile is shown from Mapterhorn
first and replaced when they arrive. Data Sources › Earth switches each off (`data.terrain`).

## Built-in services

"Cadence" is the app's normal pacing, not a guarantee from the provider. The app can
retry sooner after a failure and live layers pause while hidden. Provider terms remain
the authority; `CREDITS.md` links to them.

| Service | Hosts | Cadence | User agent |
| --- | --- | --- | --- |
| Esri Wayback release list | `s3-us-west-2.amazonaws.com` | once per session | `GlobeCraft/<version> (wayback release list)` |
| GlobeCraft map data | `github.com`, `objects.githubusercontent.com`, `release-assets.githubusercontent.com` | on demand; manifest reused for 10 min | `GlobeCraft/<version> (map boundary overlay)` |
| NOAA ETOPO 2022 global heights (ERDDAP) | `oceanwatch.pifsc.noaa.gov` | once, with the first elevation tile, while not on disk (about 37 MB, kept as a 19 MB file); again 10 min after a failure; 10 min at most for the download | `GlobeCraft/<version> (educational 3D globe viewer; +https://github.com/FireflyTheReal/GlobeCraft)` |
| OpenStreetMap Nominatim | `nominatim.openstreetmap.org` | on demand | `GlobeCraft/<version> (educational 3D globe viewer; +https://github.com/FireflyTheReal/GlobeCraft)` |
| NASA/JPL Small-Body Database | `ssd-api.jpl.nasa.gov` | while the solar system or the night sky is shown: the comets near the Sun and the asteroids passing the Earth, every 6 hours; the orbit of one of them when it is picked | same as the imagery's |
| Wikipedia | `<language>.wikipedia.org` | when something in the night sky, another world or one of its places is picked: the first three sentences of its article | same as Nominatim |
| Photon (komoot) | `photon.komoot.io` | on demand while typing | `GlobeCraft/<version> (search suggestions)` |
| OpenSky Network | `opensky-network.org` | normally one request every 17 min | `GlobeCraft/<version> (live aircraft viewer; OpenSky / ADSB.lol)` |
| ADSB.lol | `api.adsb.lol`, `globe.adsb.lol`, `vrs-standing-data.adsb.lol` | normally one request every 10 s while the layer is visible (a wide view: up to 8 more circles every 15 s), up to 8 times slower as the 500 a day allowed without a key run out; a picked flight's track once, then every 30 s (from the API every 5 min); routes in one request, or one published file per callsign (CC0, 8 at once) while that service is down | same as OpenSky |
| Digitraffic AIS (fallback) | `meri.digitraffic.fi` | while Open Waters fails: normally one request every 2 min | `GlobeCraft/<version> (live vessel viewer; Digitraffic)` |
| EUMETSAT Data Store (MTG lightning, with the user's key) | `api.eumetsat.int` | while Lightning shows: a token, a search and the new ten-minute products (about 200 KB each) every 150 s | `GlobeCraft/<version> (lightning; NOAA GOES GLM)` |
| Open Waters AIS (no account) | `ais.openwaters.io` | while Ships show: the world as 16 vector tiles, then 64 finer ones (about 0.8 MB, every 2 min), and the view's own tiles (up to about 25, every 30 s); 16 at once, 400 a minute at most of the 600 allowed; a picked ship's own record every 15 s, and its track (up to 30 days) every 10 min; waits as long as a 429 asks | `GlobeCraft/<version> (live vessel viewer; Open Waters AIS; +https://github.com/FireflyTheReal/GlobeCraft)` |
| NASA Solar Dynamics Observatory | `sdo.gsfc.nasa.gov` | while the Sun's tab or the solar system is shown: the newest picture in the light chosen (1,024 px), again every 15 min; 4,096 px when the large picture is opened | same as the imagery's |
| NOAA SWPC aurora and the Sun | `services.swpc.noaa.gov` | normally one request every 10 min; with the Sun's tab open also three small files: sunspots, the last flare, Kp and its forecast | `GlobeCraft/<version> (aurora forecast; NOAA SWPC)` |
| GDACS tropical cyclones | `www.gdacs.org` | the RSS feed and each active storm's GeoJSON every 30 min while Cyclones is on | `GlobeCraft/<version> (tropical cyclones; GDACS)` |
| NOAA GOES lightning | `noaa-goes19.s3.amazonaws.com`, `noaa-goes18.s3.amazonaws.com` | the listing of the hour's GLM files and each new file (~350 KB, one per satellite every 20 s) while Lightning is on | `GlobeCraft/<version> (lightning; NOAA GOES GLM)` |
| IGN LiDAR HD point clouds | `data.geopf.fr` | the block index once, then for the circle round the view below 3 km: a block's `ept.json`, up to 8 hierarchy files and up to 64 point nodes (~300 KB each, six at a time), again when the view moves on, while Point clouds is on | `GlobeCraft/<version> (point clouds; IGN LiDAR HD)` |
| 3D building models | `data.3dbag.nl`, `sgx.geodatenzentrum.de`, `3d.geo.admin.ch`, `api.plateauview.mlit.go.jp`, `assets.cms.plateau.reearth.io`, `tiles.arcgis.com` (Estonia) | while Buildings is on below 6 km over the Netherlands, Germany, Switzerland, Estonia or a Japanese city with PLATEAU data: the country's tileset (basemap.de 0.7 MB, swisstopo's parts up to 9 MB each, Estonia's 72 node pages, 0.7 MB), the parts of it round the view, and the building tiles in range (up to about 160 at once, nearest first, six at a time per country); kept decoded in memory (256 MB) and as downloaded on disk (`building_models.sqlite`, four times the map data limit, least recently used dropped); the countries' roots are asked again each session, the rest each quarter, and the disk copy is used when offline | `GlobeCraft/<version> (3D buildings; 3D BAG, basemap.de, swisstopo, PLATEAU, Maa- ja Ruumiamet)` |
| OpenAQ air quality | `api.openaq.org` | the newest PM2.5 values (about nine pages of 1,000) every 30 min while Air quality is on and a key is set; the key in `X-API-Key` | `GlobeCraft/<version> (air quality; OpenAQ)` |
| CelesTrak | `celestrak.org` | normally one request every 6 h | `GlobeCraft/<version> (satellite orbits; CelesTrak)` |
| RainViewer | `api.rainviewer.com`, `tilecache.rainviewer.com` | normally one request every 10 min for the metadata, then visible radar tiles | `GlobeCraft/<version> (radar viewer)` |
| Live Cloud Maps (Matt Eason, EUMETSAT) | `clouds.matteason.co.uk` | normally one request every 3 h for the clouds, and one for the water map while Sunlight is on | `GlobeCraft/<version> (attribution: Matt Eason, EUMETSAT)` |
| Cloud map archive (Joshua Binswanger, CC0) | `github.com` release downloads (redirected to GitHub's asset hosts) | only with the clouds on and the app's time set back: one map (about 5 MB) or two ranges of a week's zip (64 KB and about 600 KB) per three-hour moment shown, one at a time | same as the live clouds |
| TomTom Traffic | `api.tomtom.com` | normally one request every 2 min; camera movement may request a new tile grid sooner | `GlobeCraft/<version> (traffic; TomTom)` |
| Panoramax | `api.panoramax.xyz`, then the instance holding a picked photo (for example `panoramax.openstreetmap.fr`) | with the Street-level photos layer, or while the street figure is held (on the phone while a road is chosen): below 300 km the tiles of the drives' tracks (zoom 8 to 13, at most 9, asked for again after a week); below 2 km the zoom-15 tiles around the view (at most 16, asked for again after a week); below 1 km where those hold no photos (too dense: Paris, Lyon), also the 25 zoom-17 tiles nearest the view; one photo when it is picked, stepped or walked to (Mapillary's list of the photos of the same drive with it), and the one straight ahead before it is asked for; shown large, its sharp pieces in view (a flat photo's or Mapillary's original when zoomed into or looked at for longer); the photos within 12 m when the list of other days is opened; while the figure is held over the map, the zoom-11 tiles of where photos are (at most 12, below 60 km, kept like the others); when it is let go, or with "Street View Here", the photos within 30 m of that place, then within 400 m, unless one in memory is within 40 m; the same for "View at Street Level" and where a drive along a line begins or crosses a gap; while a drive runs, a photo every one to four seconds | `GlobeCraft/<version> (street-level photos; +https://github.com/FireflyTheReal/GlobeCraft)` |
| Panoramax, one's own photos | `panoramax.openstreetmap.fr` | only from the "My own photos" window: which account is connected (when the window opens and a token is kept), a new token ("Connect an account…"; the user allows it on the service's page in the browser), and the photos not sent yet, after the user has ticked that they are theirs and are published under CC BY-SA 4.0. The file goes as it is, with everything the camera wrote into it; a place given by hand goes with it. Nothing is sent by itself | `GlobeCraft/<version> (street-level photos; +https://github.com/FireflyTheReal/GlobeCraft)` |
| Wikimedia Commons | `commons.wikimedia.org`, then `upload.wikimedia.org` for a picked photo | with the Photos of places layer below 2 km: the wiki's search by coordinates for the zoom-15 tiles around the view (at most 9, asked for again after a week); one photo, 1,920 px wide, with its author and licence when it is picked | same as Panoramax |
| Mapillary | `tiles.mapillary.com`, `graph.mapillary.com`, then Meta's image servers for a picked photo | only with a key set, as Panoramax (tracks in the zoom 8 to 13 tiles, photos in the zoom-14 ones, at most 9 each); with a picked photo also the photos within 40 m of it, and the places of the ones before and after it | same as Panoramax |
| Live webcams | camera lists: `api.panomax.com`, `www.foto-webcam.eu`, `tie.digitraffic.fi`, `nap.dgt.es`, `trafficnz.info`, `api.tfl.gov.uk`, `volcview.wr.usgs.gov`, `images.geonet.org.nz`, `api.waterdata.usgs.gov`, `cwwp2.dot.ca.gov`, `511.vdot.virginia.gov`, `tmc.deldot.gov`, `tourism.api.opendatahub.com`, `chart.maryland.gov`, `webcams.nyctmc.org`, `gis.toronto.ca`, `data.calgary.ca`, `catalogue.data.gov.bc.ca`, `static.data.gov.hk`, `api.data.gov.sg`, `meteo.arso.gov.si`, `obs-view.met.no`, `api.aviationwx.org`, `gagnaveita.vegagerdin.is`, `services.arcgis.com` (Iowa DOT), `services2.arcgis.com` (Illinois DOT, up to 10 pages of 1,000), `data.austintexas.gov`, `opendata.vancouver.ca`, `www.ndbc.noaa.gov` (KML), `www.data.jma.go.jp`; when turned on: `api-511x-{co,mn,nysdot}.carsprogram.org`, `{sd,mt,sc}.cdn.iteris-atis.com`, `its.txdot.gov` (25 district lists), `travelfiles.dot.nd.gov`, `traveler.modot.org`, `web.seattle.gov`, `services2.arcgis.com` (Kentucky's GoKY layer), `servicev5.nmroads.com`; NOAA GML, Montenegro and the polar stations are listed by the app; `www.usap.gov` (each camera's current-picture answer when it is shown), `www.antarctica.gov.au` (AAD's station pages, when turned on), `files.bas.ac.uk` (BAS's month archive listing for the timeline, when turned on); with the user's key for that service only: `api.trafikinfo.trafikverket.se` (key in the POST body), `www.manitoba511.ca`, `hotline.gov.sk.ca`, `511.novascotia.ca`, `www.i-traffic.co.za`, `weathercams.faa.gov` (Bearer token), `developer.nps.gov` (`X-Api-Key`), `partner-api.onthesnow.com` (`x-api-key`; resort profiles, then webcams, and a resort's webcams again for a shown picture), `traffic.ottawa.ca` (its list keyless; the certificate only in a picture's query), `www.drivenc.gov`, `datex-server-get-v3-1.atlas.vegvesen.no` (HTTP Basic), `wsdot.wa.gov`, `publicapi.ohgo.com`, `api.odot.state.or.us`, `api.transport.nsw.gov.au`, `api.qldtraffic.qld.gov.au`, `openapi.its.go.kr:9443` and the IBI "511" sites (`511on.ca`, `511.alberta.ca`, `511yukon.ca`, `511.gnb.ca`, `511nl.ca`, `511ga.org`, `az511.gov`, `www.nvroads.com`, `udottraffic.utah.gov`, `511wi.gov`, `511.idaho.gov`, `511la.org`, `511pa.com`, `fl511.com`, `ctroads.org`, `newengland511.org`, `511.alaska.gov`); `eismoinfo.lt` and Roundshot camera pages `*.roundshot.com/{camera}/settings.json` (when turned on; crawled at most weekly, 4 at a time, up to 1,200 pages), `api.windy.com` (with the user's key, around the view); pictures: `live-image.panomax.com` and `panodata{N}.panomax.com` (archive), `www.foto-webcam.eu` and its partners' sites (`www.foto-webcam.net`, `foto-webcam.ch`, `terra-hd.com`, `sauerland.camera`, `www.megacam.at`, `www.stwo.biz`, `www.jens-oerter.de`), `weathercam.digitraffic.fi`, `etraffic.dgt.es`, `www.trafficnz.info`, `s3-eu-west-1.amazonaws.com` (TfL), `volcview.wr.usgs.gov`, `images.geonet.org.nz`, `usgs-nims-images.s3.amazonaws.com`, `cwwp2.dot.ca.gov`, `snapshot.vdotcameras.com`, `eismoinfo.lt`, `webcams.nyctmc.org`, `opendata.toronto.ca`, `trafficcam.calgary.ca`, `www.drivebc.ca`, `tdcctv.data.one.gov.hk`, `images.data.gov.sg`, `meteo.arso.gov.si`, `obs-view.met.no`, `api.aviationwx.org` (also its 24-hour history), `www.vegagerdin.is`, `cocam.carsprogram.org`, `public.carsprogram.org`, `sd`/`mt.cdn.iteris-atis.com`, `scdotsnap.us-east-1.skyvdn.com`, `its.txdot.gov` (snapshot JSON), `api.trafikinfo.trafikverket.se`, `*.faa.gov`, `kamera.atlas.vegvesen.no`, `atmsqf.iowadot.gov`, `cctv.travelmidwest.com`, `www.lakecountypassage.com`, `cctv.austinmobility.io`, `trafficcams.vancouver.ca` (its 221 camera pages, four at a time, when the list is read; then the pictures), `www.ndbc.noaa.gov`, `www.data.jma.go.jp` (each camera's page, then its newest picture or the last hour's), `gml.noaa.gov`, `www.usap.gov`, `amrdc.ssec.wisc.edu`; when turned on `files.bas.ac.uk`, `images.antarctica.gov.au`, `www.dot.nd.gov`, `www.seattle.gov`, `www.trimarc.org`, `servicev5.nmroads.com`, `ipcamlive.com` and `s{N}.ipcamlive.com`; with a key `www.nps.gov`, `traffic.ottawa.ca`, `ots-webcams.s3.amazonaws.com`; the keyed services' picture hosts (`*.wsdot.wa.gov`, `*.dot.state.oh.us`, `*.ohgo.com`, `tripcheck.com`, `webcams.transport.nsw.gov.au`, `*.qldtraffic.qld.gov.au`, the "511" sites themselves), the Open Data Hub cameras' own hosts (`www.autobrennero.it` and the South Tyrol ski areas' sites listed in `WebcamSource::image_hosts`), `imgproxy.windy.com`, Roundshot `{camera}/structure.json` and `storage{N}.roundshot.com`; live video (HLS playlists and segments, only while the picked camera's video plays): `*.vdotcameras.com`, `wzmedia.dot.ca.gov`, `video.deldot.gov` (DelDOT's still too: one segment of its stream), `*.sha.maryland.gov` (Maryland CHART, its still alike), `*.ktict.co.kr` and `*.its.go.kr` (Korea ITS, its still alike), `video.dot.state.mn.us`, `*.nysdot.skyvdn.com`, `*.us-east-1.skyvdn.com` (CARS and Iteris streams), `*.cotrip.org` (Colorado), `video.iowadot.gov` (Iowa; fragmented MP4 with its initialization section), `*.modot.mo.gov` and `*.ozarkstrafficoneview.com` (MoDOT, its still alike) | with the Live webcams layer on: each service's list once, then every 6 h (after a failure again in 5 min, then longer); Windy at most every 3 s while the view moves, else every 10 min; pictures only for the camera picked, again every 2 to 15 min while its card is open, and its archive pictures when picked on the timeline, only from that service's own picture hosts | `GlobeCraft/<version> (live webcams)`; Digitraffic also gets `Digitraffic-User: GlobeCraft`; Windy gets the user's key in `x-windy-api-key`; OHGO in `Authorization: APIKEY`, NSW in `Authorization: apikey`, TripCheck in `Ocp-Apim-Subscription-Key`; WSDOT, QLDTraffic, Korea ITS and the "511" sites in their list's query; the NPS in `X-Api-Key`, OnTheSnow in `x-api-key`; Ottawa's certificate in its picture's query |
| NOAA GFS wind | `noaa-gfs-bdp-pds.s3.amazonaws.com` | with the Wind layer on: two forecast hours of one run (an index of about 30 KB and a 160 KB byte range each), again when the app's time passes into another three hours; while an older run stands in for the newest, looked for again every 15 min | `GlobeCraft/<version> (wind; NOAA GFS)` |
| GlobeCraft updates | `api.github.com`, `github.com`, `objects.githubusercontent.com`, `release-assets.githubusercontent.com` | once per session | `self-update/<crate version>` from the updater library |

Nominatim's usage policy asks for an identifying User-Agent and at most one request per
second, which all the app's searches keep together; searches are user-triggered, not a
background poll. A table of addresses (`places.addAddresses`) is asked for row by row after a
press on Look Up, at most 1,000 rows, and its answers are kept on this computer. OpenStreetMap's tile policy
asks for at most two downloads at once and visible tiles only. The table records those
policies where the app can apply them.

Checked 2026-11-06 with the agents above: NOAA SWPC, CelesTrak and
Digitraffic accepted them. Digitraffic requires gzip encoding, which the app's client
sends. On 2026-11-07 a user-supplied TomTom key returned an authenticated 256×256 PNG
tile with the app's exact URL, header and `GlobeCraft/<version> (traffic; TomTom)` agent; the
key was not stored.

## Offline regions

A region the user saves (File › Offline Regions, `offline.save`) downloads the tiles of
one place and keeps them until they remove it: Sentinel-2 cloudless 2016 from
`tiles.maps.eox.at` (CC BY 4.0) and Mapterhorn's terrain from `tiles.mapterhorn.com`, up
to three at once from each and 20,000 in all; and the borders, names, roads, railways,
airports and places of interest from GlobeCraft's own archives on GitHub (ODbL), up to
20,000 tiles, 64 to a batch and two batches at once; and, unless switched off, the
buildings and trees from Overture Maps' tiles (ODbL), the archives the building layer
reads anyway, for regions of up to 1,600 level-14 tiles (about 30 km from the middle in
mid-latitudes). It stops while Work Offline is on. No other
source is taken: Esri allows its basemaps offline only as its own packages in its own
software, and OpenStreetMap's and OpenTopoMap's tile servers forbid bulk downloads
(`offline` in `sources.json`; checked 2026-12-22). They live in the settings folder
(`offline/`), not the cache.

With its buildings, a region up to about 30 km from middle to side also keeps the national
3D building models there, unless they are left out (`models` in `offline.save`): the
tilesets and every level of detail, without photographs, from the hosts of "3D building
models" above, three files at a time from the middle outwards, up to 2 GB or 6,000 files.
A server that answers 429 or 503 is waited for as it asks; one that answers 403 is not asked
again. All five allow copies with credit (checked 2026-12-23): 3D BAG, basemap.de and
PLATEAU are CC BY 4.0; [swisstopo](https://www.swisstopo.admin.ch/ogd-conditions) and
[Maa- ja Ruumiamet](https://geoportaal.maaruum.ee/opendata-licence) have open licences of
their own.

## ArcGIS Living Atlas

Data Sources › Living Atlas asks `www.arcgis.com` for Esri's public list when the user
searches, without a key. A service added from it is a user-added layer (below), its host
the publisher's.

## Services and open data portals

Data Sources › Services asks the address the user enters or picks, when they press **Look**.
The nine it lists: `data.humdata.org`, `ckan.govdata.de`, `data.gov.uk`, `open.canada.ca`,
`gibs.earthdata.nasa.gov`, `wmts.geo.admin.ch`, `api.weather.gc.ca`,
`earth-search.aws.element84.com`, `mapsneu.wien.gv.at`. Nothing is asked before that. A layer
added from one is a user-added layer (below).

## User-added layers

A layer added through Data Sources (a web map or points and lines of your own) may name any HTTP(S) host. Its host is listed in
Settings → Network under "Your data", with the reload interval when it is a live URL.
A file on this computer has no host and is never uploaded. The request carries
`GlobeCraft/<version> (3D globe; user-added layer; +https://github.com/FireflyTheReal/GlobeCraft)`.

WMS capabilities can name further endpoints, and a server may redirect. GlobeCraft
lists the address the user entered; it cannot know every host a third-party service
might redirect to. The same caveat applies to any provider above that uses a CDN.

## Assistant

The assistant contacts only the selected provider. Its prompts, the commands it
proposes and the API key go to that provider. A provider on `localhost` or the local
network stays on the user's network. Preset default hosts:

| Preset | Default host |
| --- | --- |
| Anthropic | `api.anthropic.com` |
| OpenAI | `api.openai.com` |
| Google Gemini | `generativelanguage.googleapis.com` |
| OpenRouter | `openrouter.ai` |
| Ollama (local) | `localhost:11434` |
| OpenAI-compatible | `localhost:1234` |

`OLLAMA_BASE_URL`, `OPENAI_COMPATIBLE_BASE_URL` or a saved base address can change the
host and port. The Settings page shows the effective host for the provider the
assistant would use, or says that no provider is configured.

## Identity and redirects

Every client built by `globecraft_data::http` sets the user agent from
`globecraft_data::network`; the assistant's `model_http` client uses the shared
assistant agent. The updater library sends its own identity. Requests follow HTTP
redirects, so a listed host can send the app to another host; the table names the
endpoint GlobeCraft chooses, not every possible redirect target.

No other headers identify the user. There is no account, device identifier or
telemetry. API keys are sent only to the provider they belong to; see
`docs/features/ASSISTANT.md` for key storage.

## Changing the policy

- A new static service needs a `Service` row in `network.rs`, its user agent constant,
  and an HTTP policy in `http.rs` when it needs different timeouts.
- A new tile source is a `sources.json` entry. It appears in Settings and in this
  document's map table automatically; keep the two in sync if the table is edited by
  hand.
- A new user-controlled endpoint must appear in the Settings page's dynamic section.
- Tests in `network.rs` check unique service ids, non-empty valid hosts, a host for
  every tile source, the parallel limits and the URL constants used by other modules.

The network table is descriptive. It does not intercept requests. Rate-limit
enforcement remains in each service's refresh loop, and a provider can tighten its
terms at any time. Review the provider terms linked from `CREDITS.md` before changing a
host, cadence or user agent.

## Keys

Services that need a key get it from `GLOBECRAFT_<SERVICE>_KEY` in the environment or
from Settings → Keys, which saves it in `service-keys.json` in the cache folder,
readable by the user only, never in `settings.json`. A layer's address names its key as
`{key:<service>}`; the key is filled in only when a request is made, and is sent only
to that service. Keyed services: TomTom (traffic), Mapillary (street-level photos) and NASA FIRMS (active fires).

Switching on a layer that can use a key opens a window for it (`ui.key`) while there is
none: traffic and air quality show nothing without theirs, street-level photos, lightning
and webcams also have free sources, and "Use Without a Key" is kept (`without_keys` in
the settings).

The token of a connected Panoramax account is kept in the same file (`panoramax-account`) and goes to
`panoramax.openstreetmap.fr` alone; "Disconnect" takes it out.

Release downloads may carry GlobeCraft's own Mapillary key (`keys::BUILT_IN`), put in at
build time from a secret of the repository (the phone app too). It is used only while the user has no own key,
and goes to Mapillary's two hosts alone.
