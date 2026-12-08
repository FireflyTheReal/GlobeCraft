# GlobeCraft — live imagery credits and use

**Satellite clouds:** Matt Eason, Live Cloud Maps (CC0-1.0). Latest source:
https://clouds.matteason.co.uk/images/8192x4096/clouds-alpha.png
Repository: https://github.com/matteason/live-cloud-maps

The clouds are drawn as a layer 10 km above the ground (`globecraft_render::clouds`):
over Everest and under airliners at cruise. They come from the full 8192 × 4096 map
(with 4096- and 2048-wide levels for views from far out) and are lit like the globe:
white by day, faint blue-grey at night. From above, the app draws them over the frame
and they fade out between 22 and 10.5 km; from below (under 10 km), the renderer draws
them into the sky, where relief hides them. Aircraft on the far side of the layer
fade behind thick cloud. The aurora glows in the air
(`globecraft_render::aurora`): in a shell 90 to 170 km up, faint seen straight down,
bright edge-on above the limb, and in the night sky (behind the clouds) from the ground.

With Sunlight on, the same service's water map
(https://clouds.matteason.co.uk/images/4096x2048/specular.jpg: the sea bright, land
and cloud dark) gives the sun's glint on the water, on the CPU and the GPU alike
(`globecraft_render::sun::glint`).

**Clouds of an earlier time:** with the app's time set back before the current three
hours, the clouds are those kept for it by Joshua Binswanger's archive of the same
maps (https://github.com/joshuabinswanger/matteason_live-cloud-maps_downloader, CC0):
this week's maps as releases `maps-YYYYMMDD_HHMM` (the 8192 × 4096 map), each finished
week as `archive-YYYY-Www`, whose zip of 2048 × 1024 frames is read in two ranges (its
directory, then the one frame nearest the time) rather than whole (about 30 MB). The
maps repeat where the source did not update (several days in November 2026), and a
missed run is filled by the nearest frame. Back at the present, the live map returns.
Before 9 March 2026 (the archive's first week) the status says no clouds were kept.
While the timeline plays, the next two moments in the direction it plays load ahead,
and the maps loaded last are kept (up to about 96 MB) so stepping through them shows
them at once. **Cloud Detail** (Live › Weather, `layer.cloudResolution`) keeps maps at
most 2048, 4096 or 8192 pixels wide (its menu opens from the Clouds button's label):
coarser loads, uploads and plays faster. With a loop on the timeline (`time.loop`, the
loop button and the handles under the track), the loop's moments load ahead at 2048 ×
1024, three at a time from the time shown onward, and up to about 190 MB of them are
kept (some 70 moments, eight and a half days); the status line counts them in.

**Required source attribution:** Contains modified EUMETSAT data

The provider publishes eight updates per day (one every three hours), depending on upstream satellite data availability.

**Precipitation radar:** RainViewer public Weather Maps API, https://www.rainviewer.com/
API docs: https://www.rainviewer.com/api/weather-maps-api.html
The free API, as of 2026, offers radar tiles (up to zoom 7) in color scheme 2, Universal Blue. GlobeCraft remaps colors to a green/yellow/red rain-intensity visualization. It is **not** satellite infrared temperature. Radar coverage is not global and may be unavailable in some regions. Last published observations can be delayed.

API free use is limited to personal, educational, and small-community uses. For commercial distribution arrange licensing with the provider.

**Flight markers:** observed aircraft positions from OpenSky Network
(https://opensky-network.org/) and ADSB.lol (https://www.adsb.lol/).
OpenSky supplies global samples and ADSB.lol supplies nearby aircraft. Coverage
and timestamps depend on the providers; these are not simulated routes or
complete, instantaneous global tracking. Marker extrapolation is limited to
25 seconds. The layer displays source status and attribution.

**Live webcams:** public cameras from official or operator-run lists: Panomax (360°
and wide panoramas), Foto-Webcam.eu and its partners (Alps), Fintraffic Digitraffic
(Finnish road weather), DGT (Spanish roads, DATEX II), NZTA (New Zealand roads), TfL
JamCams (London), Caltrans (California, twelve district lists), Virginia 511, DelDOT
(Delaware: live video only, so its card's picture is the first picture of the stream's
newest segment), USGS
AshCam and GeoNet (volcanoes) and USGS HIVIS (river gauges), none needing a key;
South Tyrol's Open Data Hub (Dolomites ski areas and the A22 Brenner motorway; only
cameras it releases as CC0 with a picture, not a viewer page); Lithuania's road
cameras (its website's list, off until turned on); Roundshot's 360° livecams (off until
turned on: about 1,060 cameras found by following each camera page's list of others from
75 known ones, about 660 pages read in a minute or so, kept on disk for a week); and Windy's
worldwide catalogue with the user's key (Settings → Keys), asked for the most viewed
cameras around the view as it moves. Each service can be turned off in the Layers
pane (`webcam.source`). Lists are read when the layer turns on and every six hours
after; a camera's picture is fetched when it is picked and again as often as the
camera takes one (from 2 to 15 minutes) while its card is open, only from its
service's own picture hosts. Every camera in view shows, from any altitude, grouped as
the hazards are: cameras within 26 points of a leading camera (a panorama first)
become a badge with their count, which a hover lists and a click flies four times
closer to (down to 1 km); cameras in one place (within 50 m) open the leading one,
whose card lists the others. Below 1,500 km a camera also shows the way it looks and
how wide where the service publishes it. The large view zooms up to 16 times (Panomax
and Foto-Webcam.eu load their sharpest picture behind it, a panorama split over
several textures), fills the window on request, marks the compass along a strip, looks
around inside a panorama in perspective (3D, the compass on its horizon), and has a
timeline of past pictures: day by day for Panomax and Foto-Webcam.eu, the last
day for Digitraffic and the river cameras, the last two hours for Caltrans. Cameras
with live video (Caltrans, Virginia) open it in the browser. Each service's credit
shows while its cameras are on screen. Directories of unsecured private cameras are
never used. Sources, formats and the services checked are in
`docs/research/WEBCAM_SOURCES.md`.

Since round 6 of the research (6 Dec 2026) the layer also reads, keyless: Maryland
CHART (live video, a still taken from it), NYC DOT, Toronto's RESCU cameras and
Calgary's (Open Government Licences of both cities), DriveBC (the DataBC CSV, with the
way each camera looks), Hong Kong's Transport Department, Singapore's LTA (8 cameras
since June 2026; each picture's address is asked for again), ARSO (Slovenia: a camera
for each way a station looks) and MET Norway's station cameras. HVO's Hawaiian
cameras, which USGS AshCam lists at 0, 0, are shown at Kīlauea's or Mauna Loa's
summit without a heading. With a free key in Settings → Keys: WSDOT, OHGO, TripCheck,
Live Traffic NSW, QLDTraffic (road and flood cameras), Korea ITS (live video) and 17
"511" sites on IBI's platform (Ontario, Alberta, Yukon, New Brunswick, Newfoundland,
Georgia, Arizona, Nevada, Utah, Wisconsin, Idaho, Louisiana, Pennsylvania, Florida,
Connecticut, New England, Alaska), one key each; a list is read only with its key,
which goes only to that service's list host. Until then they wait, folded under "More
services with a free key" in the Layers pane. Feratel pictures from the Open Data Hub
are left out: the hub's licence does not reach its records' pictures.

Round 7 (6 Dec 2026) adds, keyless: AviationWX.org's airfield cameras (each with its
heading, the last frames on the timeline; "Weather data from AviationWX.org") and
Vegagerðin's Icelandic road cameras (the way many look, read from "séð til …"). Off
until turned on, because they are their maps' own feeds without published terms:
CARS "511x" maps of Colorado, Minnesota and New York State (one camera per view;
Minnesota's, New York's and, since round 8, Colorado's live video plays), Iteris maps of South
Dakota, Montana and South Carolina (South Carolina with live video), and TxDOT's ITS
website (25 district lists; its snapshots are base64 JPEG inside JSON). With a free
key: Trafikverket (Sweden, each camera's direction in degrees; the key goes only in
its query's body), Manitoba 511 and Saskatchewan's Highway Hotline. Keys had by email
or request are supported too: the FAA's WeatherCams (a Bearer token; each camera's
bearing and view width), Statens vegvesen's DATEX II node (`user:password`, sent as
HTTP Basic; its CCTV site table), 511 Nova Scotia and SANRAL's i-TRAFFIC (IBI keys).
Their answers are read as their documentation and web apps describe them; none has
been tried with real credentials.

Rounds 8 to 10 (7 Dec 2026) add, keyless: Iowa DOT (CC BY 4.0; about half its
cameras with live video), Illinois DOT's Gateway layer (CC BY-SA 2.0, read 1,000
cameras a page; the way each looks), the City of Austin (public domain), the City of
Vancouver (OGL-Vancouver; each intersection's page is read for its picture when the
camera is shown), NOAA's NDBC BuoyCAMs (a six-camera strip around each buoy, shown as
a panorama; buoys without a picture for three days are left out), the Japan
Meteorological Agency's volcano cameras (placed at the volcano each watches, as their
own places are not published; the pictures of the last hour on the timeline; "Source:
Japan Meteorological Agency website") and NOAA GML's Mauna Loa, Mauna Kea, South Pole
and Utqiaġvik observatory cameras (listed by the app). Off until turned on, as their
maps' own feeds or cameras shown for viewing: North Dakota DOT (each site's views in
turn), MoDOT (live video only, a still taken from it), Seattle DOT's own cameras and
Montenegro's motorway and Sozina tunnel cameras (IPCamLive snapshots). With a key:
DriveNC (IBI), the National Park Service (`X-Api-Key`; the pictures its webcam pages
show) and the City of Ottawa (a certificate from the city, added to each picture's
address only when it is fetched). HLS in fragmented MP4 (`#EXT-X-MAP`) plays too:
Iowa's and Colorado's streams.
Kentucky's GoKY cameras and New Mexico's NMRoads (pictures asked for by camera
name over HTTPS) wait to be turned on as well. OnTheSnow's ski-resort webcams come
with a Mountain News Partner API key (licensed by its sales team): the webcams are
placed at their resorts' profiles, and a picture is asked for again when shown, as
each address names its time. Vancouver's intersections show every way they look (850
pictures on 221 pages, read four at a time when its list is read).

Round 11 adds the Antarctic research stations, listed by the app: the US Antarctic
Program's seven cameras at McMurdo, the South Pole and Palmer (each picture's name is
asked for when it is shown; a camera out for the season or waiting for its satellite
says so), AMRDC's weather-station cameras around McMurdo, and, off until turned on
as their terms allow personal use only, the British Antarctic Survey's six stations
(with the last day of their half-hourly archive on the timeline) and the Australian
Antarctic Division's four (the newest picture read from each station's page).

Pictures are kept on the GPU at their size and halved down to 256 pixels (made on the
CPU workers): one drawn much smaller than its size is drawn from the nearest larger
copy, because the GPU here samples a large texture without mipmaps and would shimmer.
On the large view's timeline the pictures around the one picked are fetched ahead (8
in the direction it moves, 3 behind, 3 at a time, up to 512 MB of textures, the
furthest dropped first), so dragging through time or playing the day (▶, a picture
every 0.25 s) shows each at once. Windy cameras link Windy's own timelapse players
(day, month, year, all) in the browser: its free tier allows opening or embedding the
player, not taking its pictures out.

Cameras with a live stream (VDOT, Caltrans, DelDOT) play it in the app (`webcam.video`): the
HLS playlist is read again as the stream goes on, each new MPEG-TS segment fetched
from the service's stream hosts only (`*.vdotcameras.com`, `wzmedia.dot.ca.gov`) and
its H.264 pictures decoded with OpenH264 on the CPU workers, one picture at a time,
each shown at the stream's picture rate in the card and the large view. Only the
picked camera plays, at most 4 Mbit/s (the sharpest variant within it), and closing
the card or stopping the video stops every request. "Open in browser" still opens
the stream itself.

Implementation notes: HTTP calls happen asynchronously; the world imagery remains rendered even if sources are offline; app displays status and image credits; clouds refresh every three hours and radar every ten minutes.
