# Commands

Generated from `crates/globecraft-core/src/commands.rs` and the English labels by
`crates/globecraft-core/tests/command_reference.rs`; do not edit by hand. Every
command can be run from Command Search, and the assistant can run those marked so.
Parameters are a JSON object; none is required unless marked.

## Explore

| Command | Name | What it does | Parameters | Assistant |
| --- | --- | --- | --- | --- |
| `camera.flyTo` | Fly To | Fly the camera to a latitude and longitude, optionally at an altitude and heading. | `altitude_km` (number): Camera altitude above the surface in km (0.03..40000); default keeps the current altitude<br>`heading_deg` (number): View heading clockwise from north<br>`lat` (number), required: Latitude in degrees, -90..90<br>`lon` (number), required: Longitude in degrees, -180..180<br>`tilt_deg` (number): View tilt from straight down, 0..85; default keeps the current tilt | yes |
| `camera.set` | Go To XY | Move the camera instantly; parameters left out keep their current value. | `altitude_km` (number)<br>`heading_deg` (number)<br>`lat` (number)<br>`lon` (number)<br>`tilt_deg` (number): 0 (straight down) .. 85 | yes |
| `search.place` | Find Place | Search for a place, an address or coordinates (OpenStreetMap Nominatim) and fly to the best result. | `fly` (boolean): Fly to the best result when it arrives (default true)<br>`query` (string), required: A place name, an address, or coordinates such as 48.85, 2.35 | yes |
| `search.clear` | Clear Search Results | Remove the last search's results from Places and empty the search box. | — | yes |
| `camera.zoomIn` | Zoom In | Move the camera closer to the surface. | — | yes |
| `camera.zoomOut` | Zoom Out | Move the camera away from the surface. | — | yes |
| `camera.resetNorth` | North Up | Turn the view so north points up (N). | — | yes |
| `camera.tilt` | Tilt | Lean the view toward the horizon, or back (Shift+scroll, Shift+drag or right-drag up and down, Shift+Up/Down). Close to the ground the camera backs off as far as the tilt needs. | `step` (number): Degrees to add to the current tilt<br>`tilt_deg` (number): Tilt from straight down, 0..85 (less close to the ground and far out) | yes |
| `camera.lookAround` | Look Around | Turn the view about the camera, as you turn your head: the camera stays where it is and looks elsewhere (Ctrl+drag, ⌘+drag on a Mac; the button makes every drag look around until pressed again). Past the horizon the view rises to the sky, up to near the zenith; lowered, it comes back down to the ground. | `raise_deg` (number): Degrees to raise the view (negative: lower it), about the camera: past the horizon toward the sky<br>`turn_deg` (number): Degrees to turn the view to the right (negative: left), about the camera. Without either angle the command switches look-around dragging on or off | yes |
| `camera.follow` | Follow | Ride with the selected plane, ship or satellite, turning with it; drag the globe or press Escape to leave. | `target` (string): one of `flight`, `vessel`, `satellite`: Omit for the selected plane, else ship, else satellite<br>`view` (string): one of `behind`, `cockpit`: Behind the craft (default) or from a plane's cockpit or a ship's bridge | yes |
| `camera.topDown` | Top-Down View | Look straight down again (U). | — | yes |
| `camera.globalView` | Global View | Fly out until the whole globe is in view. | — | yes |
| `camera.autoRotate` | Auto-Rotate | Slowly spin the globe. | `on` (boolean): Omit to toggle | yes |
| `places.addAtCenter` | Placemark | Add a placemark at the centre of the view and edit its name. | `description` (string)<br>`name` (string) | yes |
| `places.add` | Add Placemark At | Add a placemark at a latitude and longitude. | `description` (string)<br>`folder` (string): Name of an existing folder to put it in<br>`lat` (number), required<br>`lon` (number), required<br>`name` (string) | yes |
| `places.addFolder` | New Folder | Add a folder to My Places. | `name` (string) | yes |
| `places.flyTo` | Fly To Place | Fly to a placemark by its name. | `name` (string), required: Placemark name (case-insensitive) | yes |
| `places.remove` | Remove Place | Remove a placemark or folder by its name, or the selected one; on the globe, drag a placemark into the bin. | `name` (string): Placemark or folder name; omit for the selected place | asks first: it discards work or closes GlobeCraft |
| `places.clear` | Clear All | Remove every place and forget the open KML files (the files are kept). | — | asks first: it discards work or closes GlobeCraft |
| `places.addPath` | Save as Path | Keep the ruler's line in Places as a path, with its length, and clear the ruler. | `name` (string): Name for the new path; with several ruler paths, numbered | yes |
| `places.addPolygon` | Save as Polygon | Keep the ruler's shape in Places as a filled polygon, with its area, and clear the ruler. | `name` (string): Name for the new polygon; with several ruler paths, numbered | yes |
| `places.addOverlay` | Picture on the Ground… | Lay a picture (PNG, JPEG or WebP) over the ground at the centre of the view; select it to move, scale or turn it on the globe. | `name` (string): Name for the picture; omit for the file's<br>`path` (string): PNG, JPEG or WebP file, or its web address; omit to choose a file | asks first: it reads or writes files on this computer |
| `places.transformOverlay` | Move, Scale or Turn Picture | Move a picture on the ground, make it larger or smaller keeping its shape, or turn it; on the globe, drag a selected picture, its corners or its round handle. | `lat` (number): Latitude to move its centre to<br>`lon` (number): Longitude to move its centre to<br>`name` (string): Picture on the ground name (case-insensitive); omit for the selected one<br>`rotate_deg` (number): Degrees to turn it counter-clockwise<br>`scale` (number): Size factor, e.g. 2 for twice as large | yes |
| `places.addLink` | Network Link… | Add a folder whose places are loaded from a KML or KMZ web address or file, again every so many seconds if you like. | `name` (string)<br>`refresh_secs` (number): Seconds between loads; omit to load once<br>`url` (string): KML or KMZ web address or file; omit to open the Network Link dialog | asks first when it names a web address |
| `places.refreshLink` | Refresh | Load the selected network link again now. | `name` (string): Network link name (case-insensitive); omit for the selected one | yes |
| `places.viewshed` | Viewshed | Tint what an eye 2 m over the selected placemark sees (green) and what it does not (red), 20 km around. | `eye_m` (number): Eye height over the ground in metres (default 2)<br>`name` (string): Placemark name (case-insensitive); omit for the selected one<br>`radius_km` (number): How far to look, 0.5 to 100 km (default 20) | yes |
| `places.editPoints` | Edit Path Points | Move, add or remove the selected path's or polygon's points with the ruler, or drag a picture on the ground's corners; the place follows each change. | `name` (string): Path, polygon or picture on the ground name (case-insensitive); omit for the selected place | yes |
| `places.style` | Path Style | Set a path's line colour and width, a polygon's fill colour and a picture on the ground's opacity. | `fill` (string): A polygon's fill colour, #rrggbb or #rrggbbaa<br>`line` (string): Line colour, #rrggbb or #rrggbbaa<br>`name` (string): Path, polygon or picture on the ground name (case-insensitive); omit for the selected place<br>`opacity` (number): A picture on the ground's opacity, 0..1<br>`width` (number): Line width in points, 0..32 | yes |
| `places.move` | Move Placemark | Move a placemark to a new place; on the globe, drag its dot. | `lat` (number), required<br>`lon` (number), required<br>`name` (string): Placemark name (case-insensitive); omit for the selected placemark | yes |
| `tour.record` | Record Tour | Record a tour: each view you stop at for a moment becomes a stop, with the flight to it, the pause there and the time shown. Press again to keep it in Places. | `on` (boolean): Omit to toggle | yes |
| `tour.play` | Play Tour | Play the selected tour: glide from stop to stop with its pauses, the time and the sun riding along. Moving the view stops it. A pre-rendered tour plays its frames from the start. | `from` (integer): Stop number to play from; omit for the first<br>`live` (boolean): Draw it live even when it is pre-rendered<br>`name` (string): Tour name (case-insensitive); omit for the selected tour | yes |
| `tour.resume` | Resume Tour | Play the tour on from the stop it was flying to when it stopped. | `name` (string): Tour name (case-insensitive); omit for the selected tour | yes |
| `tour.new` | New Tour | Start a new, empty tour in Places, chosen in the Tour panel; Record Tour or Add Stop fill it. | `name` (string): The new tour's name; omit for a numbered one | yes |
| `tour.stop` | Stop Tour | Stop the tour playing or being pre-rendered. | — | yes |
| `tour.prerender` | Pre-render Tour | Draw the selected tour frame by frame, each sharp with its tiles loaded, and keep it compressed (with ffmpeg) in the cache until GlobeCraft restarts: Play then shows it smoothly as a video. Editing the tour, the basemap or the layers makes it draw live again. | `fps` (number): Frames a second, 30 when omitted<br>`name` (string): Tour name (case-insensitive); omit for the selected tour | yes |
| `tour.goToStop` | Go to Stop | Fly to one of the selected tour's stops, with its time. | `name` (string): Tour name (case-insensitive); omit for the selected tour<br>`stop` (integer), required: Stop number, from 1 | yes |
| `tour.addStop` | Add Stop | Add the view now (and the time shown, if it is not live) to the selected tour as a stop. | `after` (integer): Stop number to add it after (0: first); omit for last<br>`name` (string): Tour name (case-insensitive); omit for the selected tour | yes |
| `tour.updateStop` | Use Current View | Make one of the tour's stops show the view now (and the time shown, if it is not live). | `name` (string): Tour name (case-insensitive); omit for the selected tour<br>`stop` (integer), required: Stop number, from 1 | yes |
| `tour.removeStop` | Remove Stop | Remove a stop from the tour. | `name` (string): Tour name (case-insensitive); omit for the selected tour<br>`stop` (integer), required: Stop number, from 1 | yes |
| `tour.moveStop` | Move Stop | Move a stop earlier or later in the tour. | `name` (string): Tour name (case-insensitive); omit for the selected tour<br>`stop` (integer), required: Stop number, from 1<br>`to` (integer), required: Its new number | yes |
| `tour.timeStop` | Stop Timing | Set how long the flight to a stop takes and how long the tour pauses there. | `fly_secs` (number): Seconds of flight to the stop<br>`name` (string): Tour name (case-insensitive); omit for the selected tour<br>`stop` (integer), required: Stop number, from 1<br>`wait_secs` (number): Seconds of pause there | yes |
| `ruler.enable` | Ruler | Measure geodesic distances: click the globe to add points, Alt-click to start a new path. | `on` (boolean): Omit to toggle | yes |
| `ruler.addPoint` | Add Ruler Point | Add a measuring point at a latitude and longitude. | `lat` (number), required<br>`lon` (number), required<br>`new_path` (boolean): Start a separate path | yes |
| `ruler.clear` | Clear Ruler | Remove every measuring point. | — | yes |
| `ruler.closeShape` | Close Shape | Join each ruler path of three points or more back to its first point and measure the area it encloses. | `on` (boolean): Omit to toggle | yes |
| `ruler.lineOfSight` | Line of Sight | Show along the ruler's first line what an eye 2 m over its first point sees (green) and what the ground and buildings hide (red). | `eye_m` (number): Eye height over the ruler's first point in metres (default 2); omit to switch off | yes |
| `ruler.profile` | Elevation Profile | The ground's height along the ruler: lowest and highest point, climbing, descending and the heights along the way. | — | yes |
| `ruler.unit` | Ruler Unit | Choose the unit measurements are shown in. | `unit` (string), required: one of `automatic`, `centimeters`, `meters`, `kilometers`, `inches`, `feet`, `yards`, `miles`, `nautical_miles`, `smoots`, `degrees`, `arcseconds`, `football_fields` | yes |
| `ruler.editPoints` | Edit Points | Type exact coordinates for ruler points. | — | no |
| `edit.undo` | Undo | Undo the last ruler edit or deleted place. | — | yes |
| `edit.redo` | Redo | Redo the last undone ruler edit or deletion. | — | yes |
| `view.copyLink` | Copy View Link | Copy a globecraft:// link to this view (place, height, angle, basemap, layers and web data). Paste it into the search box, or send it to someone, to open the same view. | — | yes |
| `view.openLink` | Open View Link | Open a globecraft:// view link: its place, height and angle, basemap, layers and web data. | `link` (string), required: A globecraft://view?lat=…&lon=… link (optional alt, heading, tilt, basemap, layers, data) | asks first when it names a web address |
| `file.screenshot` | Screenshot | Save the globe without the interface in the screenshot folder, losslessly: as WebP (with ffmpeg, about 40 % smaller) or else as PNG. | `quality` (string): one of `normal`, `plus`, `pro`, `pro_max`: normal: screen size once every tile has loaded; plus: twice the size, one zoom level deeper; pro: four times the size, two levels deeper; pro_max: eight times the size, three levels deeper. Default: the chosen quality | asks first: it reads or writes files on this computer |
| `file.poster` | Poster… | Save the view as a poster with a title, the place and date, a north arrow, the legend, the scale and the credits, as a PNG or an A3 PDF in the screenshots folder, at the screen's size or rendered at two or four times it. | `format` (string): one of `png`, `pdf`: Default png<br>`quality` (string): one of `normal`, `plus`, `pro`: Normal takes the screen; Plus and Pro render at two and four times its size. Default normal<br>`title` (string): The poster's title; omit to open the Poster dialog | asks first: it reads or writes files on this computer |
| `file.screenshotQuality` | Screenshot Quality | Choose the screenshot quality: Normal (screen size, once every tile has loaded), Plus (twice the size, one zoom level deeper), Pro (four times the size, two levels deeper) or Pro Max (eight times the size, three levels deeper). | `quality` (string), required: one of `normal`, `plus`, `pro`, `pro_max` | asks first: it reads or writes files on this computer |
| `file.cancelScreenshot` | Cancel Screenshot | Stop the screenshot being made; nothing is saved. | — | asks first: it reads or writes files on this computer |
| `ui.here` | Show What's Here | Opens a card with everything known about a point. Right-click the globe, or press and hold on it. | `lat` (number), required<br>`lon` (number), required | no |
| `info.view` | Describe View | The camera position, visible layers, basemap, world and units. | — | yes |
| `info.places` | List Places | Every placemark and folder in My Places, with coordinates. | — | yes |
| `info.ruler` | Measurement | The ruler's points, total distance and last bearing. | — | yes |
| `info.here` | What's Here | Coordinates in every format, ground height, country, state, municipality, nearest place, time and sun at a point. | `lat` (number), required<br>`lon` (number), required | yes |

## Map

| Command | Name | What it does | Parameters | Assistant |
| --- | --- | --- | --- | --- |
| `data.add` | Add Data Layer | Add a library source, a web map or a GeoJSON, GPX or CSV feed as a layer. | `attribution` (string)<br>`format` (string): one of `geojson`, `gpx`, `csv`<br>`kind` (string): one of `tiles`, `wms`, `features`<br>`layers` (string): WMS layer names, comma-separated<br>`max_zoom` (integer)<br>`name` (string)<br>`preset` (string): one of `gebco`, `emodnet_bathymetry`, `gibs_true_colour`, `forest_loss`, `earthquakes`: A library source: GEBCO seafloor, EMODnet European bathymetry, NASA GIBS yesterday's true colour, Global Forest Watch tree cover loss, USGS earthquakes of the past week<br>`refresh_minutes` (integer): Reload a feature URL this often; 0 loads it once<br>`size_by` (string): For features: the property points are sized and ranked by (for example mag or population); left out, the usual ones are found<br>`url` (string): Instead of a preset: a web address. For tiles a template with {z}, {x} and {y}; for a WMS its service address; for features a GeoJSON, GPX or CSV file | asks first when it names a web address |
| `data.source` | Show Library Source | Show or hide a source of the data library; the first time adds its layer. | `preset` (string), required: one of `gebco`, `emodnet_bathymetry`, `eez_boundaries`, `iho_sea_areas`, `territorial_seas`, `contiguous_zones`, `continental_shelves`, `marine_ecosystems`, `fishing_areas`, `marine_heritage`, `gibs_true_colour`, `ozone`, `forest_loss`, `active_fires`, `gdacs_alerts`, `power_plants`, `earthquakes`: A library source (data.search lists them)<br>`visible` (boolean): Omit to toggle | yes |
| `data.search` | Search Data Library | Find sources in the Data Sources library by name, description or category. | `query` (string): Words to look for in the library's names, descriptions and categories (ocean, earth, hazards); empty lists the whole library | yes |
| `data.show` | Show User Layer | Show or hide a layer you added. | `id` (integer), required: A user layer's id (info.view lists them)<br>`visible` (boolean): Omit to toggle | yes |
| `data.opacity` | User Layer Opacity | Set how opaque a layer you added is. | `id` (integer), required<br>`opacity` (number), required: 0 (invisible) to 1 (opaque) | yes |
| `data.move` | Move User Layer | Draw a layer you added over or under its neighbour. | `direction` (string): one of `up`, `down`: Up draws it over the next layer<br>`id` (integer), required | yes |
| `data.zoomTo` | Zoom To User Layer | Fly to the area a feature layer covers. | `id` (integer), required: A feature layer's id | yes |
| `data.remove` | Remove User Layer | Remove a layer you added. | `id` (integer), required | asks first: it discards work or closes GlobeCraft |
| `layer.basemap` | Basemap | Choose the imagery draped on the globe. | `basemap` (string), required: one of `satellite`, `wayback`, `streets`, `topo`, `plain`: plain: no imagery, the relief and buildings in one colour under the sun | yes |
| `layer.waybackRelease` | Imagery Date | Pick an Esri World Imagery Wayback release by date. | `date` (string): Release date as listed, e.g. 2021-06-30<br>`step` (integer): +1 for an older, -1 for a newer release | yes |
| `layer.waybackCompare` | Compare Dates | Swipe between two Wayback imagery dates on either side of a draggable split; set either date, or swap them. | `date` (string): Release shown right of the split, as listed<br>`enabled` (boolean): Omit to toggle<br>`left_date` (string): Release shown left of the split, as listed<br>`split` (number): Where the split runs, 0 (left edge) .. 1 (right edge)<br>`step` (integer): +1 for an older, -1 for a newer comparison release<br>`swap` (boolean): Exchange the two sides' releases | yes |
| `layer.show` | Show Layer | Show, hide or toggle a map layer. | `layer` (string), required: one of `country_borders`, `state_borders`, `place_labels`, `municipal_borders`, `coastlines`, `terrain`, `grid`, `grid_labels`, `time_zones`, `atmosphere`, `sunlight`, `stars`, `milky_way`, `radar`, `clouds`, `aurora`, `flights`, `vessels`, `satellites`, `webcams`, `roads`, `buildings`, `traffic`, `night_lights`, `railways`, `ferries`, `airports`, `points_of_interest`, `peaks`, `waters`, `sea_names`, `parks`, `street_photos`, `wind`, `temperature`, `pressure`, `precipitation`<br>`visible` (boolean): Omit to toggle | yes |
| `layer.opacity` | Layer Opacity | Set how opaque the clouds, radar, aurora, time zones or traffic layer is (0 to 1). | `layer` (string), required: one of `clouds`, `radar`, `aurora`, `time_zones`, `traffic`<br>`opacity` (number), required | yes |
| `layer.solo` | Show Layer Alone | Show only one layer of the map's content (Alt-click it in the Layers pane); the same again, or without a layer, shows what was visible before. | `layer` (string): A layer code as in layer.show; omit to show again what was visible before | yes |
| `layer.terrainExaggeration` | Exaggeration | Set the vertical exaggeration of 3D terrain. | `value` (number), required: Vertical exaggeration, 0.5..3 | yes |
| `layer.flatLiveObjects` | Aircraft and Satellites on the Ground | Draw aircraft and satellites flat on the ground below them instead of at their real height. | `on` (boolean): true: aircraft and satellites drawn on the ground; false: at their height. Omit to toggle | yes |
| `layer.stateAltitude` | States Visible Below | Set the camera altitude below which state and province borders are drawn. | `km` (number), required: States and provinces are drawn below this camera altitude, 0..8000 km (default 1609) | yes |
| `world.earthModel` | Earth Model | Choose the WGS 84 ellipsoid or a perfect sphere for geometry and distances. | `model` (string), required: one of `wgs84_g2296`, `perfect_sphere` | yes |
| `photo.select` | Show a Street-Level Photo | Shows a photo from the street-level photos around the view in the side pane, with who took it and its licence. | `id` (string), required: The photo's id at that service<br>`source` (string), required: one of `panoramax`, `mapillary`: The service holding the photo | yes |
| `photo.clear` | Close the Photo | Closes the street-level photo shown. | — | yes |
| `photo.large` | Show the Photo Large | Opens the photo shown over the globe: a 360° photo to look around in, a flat one to zoom into. | `on` (boolean): Omit to toggle | no |

## Live

| Command | Name | What it does | Parameters | Assistant |
| --- | --- | --- | --- | --- |
| `layer.cloudResolution` | Cloud Detail | How fine a cloud map is kept: finer shows more detail close in, coarser loads and plays faster on the timeline. | `pixels` (integer), required: one of `2048`, `4096`, `8192`: The cloud map's width: finer shows more detail close in, coarser loads and plays faster on the timeline | yes |
| `flight.select` | Select a Flight | Follows one plane: its track so far, where it flies from and to, and its position every few seconds. | `callsign` (string): Its callsign, for its route; left out, the one it reports<br>`hex` (string), required: The plane's transponder (ICAO 24-bit) address, 6 hex digits | yes |
| `satellite.select` | Select a Satellite | Shows one full revolution of a satellite's orbit at its height, predicted from its orbital elements, and a card with its height and speed. | `norad` (string), required: The satellite's NORAD catalogue number, e.g. 25544 for the ISS | yes |
| `satellite.clear` | Close the Satellite | Hides the selected satellite's orbit and card. | — | yes |
| `vessel.select` | Select a Ship | Shows a ship's details and the track it has sailed since you selected it. | `mmsi` (string), required: The ship's MMSI, 9 digits | yes |
| `vessel.clear` | Close the Ship | Hides the selected ship's track and details. | — | yes |
| `flight.clear` | Close the Flight | Stops following the selected plane. | — | yes |
| `webcam.select` | Show a Webcam | Shows a public webcam’s current picture in the side pane, with who publishes it and its credit. Selecting it again reloads the picture. | `id` (string), required: The camera's id at that service<br>`source` (string), required: one of `panomax`, `foto_webcam`, `digitraffic`, `dgt`, `nzta`, `tfl`, `usgs_ashcam`, `geonet`, `usgs_rivers`, `caltrans`, `vdot`, `deldot`, `lithuania`, `opendatahub`, `roundshot`, `maryland`, `nycdot`, `toronto`, `calgary`, `drivebc`, `hongkong`, `singapore`, `arso`, `metnorway`, `wsdot`, `ohgo`, `tripcheck`, `nsw`, `qld`, `korea_its`, `ibi-ontario`, `ibi-alberta`, `ibi-yukon`, `ibi-newbrunswick`, `ibi-newfoundland`, `ibi-georgia`, `ibi-arizona`, `ibi-nevada`, `ibi-utah`, `ibi-wisconsin`, `ibi-idaho`, `ibi-louisiana`, `ibi-pennsylvania`, `ibi-florida`, `ibi-connecticut`, `ibi-newengland`, `ibi-alaska`, `ibi-manitoba`, `ibi-saskatchewan`, `ibi-novascotia`, `ibi-southafrica`, `cars-colorado`, `cars-minnesota`, `cars-newyork`, `iteris-southdakota`, `iteris-montana`, `iteris-southcarolina`, `txdot`, `aviationwx`, `vegagerdin`, `trafikverket`, `faa`, `vegvesen`, `windy`: The service publishing the camera<br>`view` (integer): Which of the camera's views (from 0; some stations turn to several). Omit for the first | yes |
| `webcam.clear` | Close the Webcam | Closes the webcam shown. | — | yes |
| `webcam.source` | Show a Webcam Service | Shows or hides one webcam service's cameras (Lithuania and Roundshot start hidden; Windy needs a key). | `on` (boolean): Omit to toggle<br>`source` (string), required: one of `panomax`, `foto_webcam`, `digitraffic`, `dgt`, `nzta`, `tfl`, `usgs_ashcam`, `geonet`, `usgs_rivers`, `caltrans`, `vdot`, `deldot`, `lithuania`, `opendatahub`, `roundshot`, `windy`: The webcam service | yes |
| `webcam.large` | Show the Webcam Large | Opens the webcam’s picture over the globe to zoom into, or to look along a panorama. | `on` (boolean): Omit to toggle | no |
| `webcam.video` | Play the Webcam’s Video | Plays the webcam’s live video in the app, in its card and large view (cameras with a live stream only). | `on` (boolean): Omit to toggle | yes |
| `time.loop` | Loop | While playing, go round between two moments; the clouds of the moments in it load ahead. | `from`: The loop's start: an ISO 8601 date or seconds since 1970<br>`to`: The loop's end | yes |

## View

| Command | Name | What it does | Parameters | Assistant |
| --- | --- | --- | --- | --- |
| `world.body` | World | Show the Earth, the Moon or a custom planet. | `body` (string), required: one of `earth`, `moon`, `custom` | yes |
| `ui.explorer` | Explorer | Open the Explorer: place details, photos, narrated tours and planets. | — | no |
| `ui.pane.layers` | Layers Pane | Show the Layers pane. | — | no |
| `ui.pane.places` | Places Pane | Show My Places. | — | no |
| `ui.pane.assistant` | AI Assistant | Ask questions about the globe or tell GlobeCraft what to do, with a model of your choice. | `ask` (string) | no |
| `assistant.stop` | Stop the AI Assistant | End the assistant's current request; actions it hasn't run yet are skipped and a late reply is ignored. | — | no |
| `ui.pane.tour` | Tour | Show the Tour panel: record a tour, play, stop and resume it, and edit its stops. | — | no |
| `ui.pane.measure` | Measure Pane | Show the ruler's measurements, units and history. | — | no |
| `ui.leftPane` | Side Pane | Show or hide the side pane (its tabs stay). | — | no |
| `ui.pane.side` | Side Pane Position | Put the side pane on the left or the right of the globe. | `side` (string): one of `left`, `right`: The side of the globe the side pane is on; omit to switch sides | no |
| `ui.pane.moveTab` | Move Pane Tab | Move a tab of the side pane to another position. | `tab` (string), required: one of `assistant`, `measure`, `legend`, `explorer`, `layers`, `places`, `flight`, `satellite`, `here`, `tour`<br>`to` (integer), required: The tab's new position, 0 first | no |
| `ui.navigationControls` | Navigator | Show or hide the on-globe compass and zoom controls. | `on` (boolean): Omit to toggle | yes |
| `ui.legend` | Legend | Shows what the colours on the globe mean: a selected flight's altitudes, rain radar, aurora and places of interest. Opens by itself when one of them appears. | `on` (boolean): Omit to toggle | no |
| `ui.timeline` | Timeline | Show the timeline: the app's date and time, steps, play, and the window of past events. | `on` (boolean): Omit to toggle | no |
| `time.set` | Set Time | Show the globe at a date and time, or back at the real time (now): sunlight, stars, daily imagery, Wayback and timed points follow. | `time`, required: now (back to the real time), an ISO 8601 date or date and time (UTC unless a zone is given), or seconds since 1970 | yes |
| `time.step` | Step Time | Move the app's time by some hours, forward or back. | `hours` (number), required: Hours to move the app's time, negative to go back | yes |
| `time.play` | Play Time | Run the app's time at a speed, such as an hour per second. | `hours_per_second` (number): How fast the time runs; left out, the timeline's speed | yes |
| `time.pause` | Pause Time | Hold the app's time where it is. | — | yes |
| `time.speed` | Time Speed | How fast the time runs when it plays, such as an hour per second. | `hours_per_second` (number), required: How fast the time runs when it plays; a playing time takes it at once | yes |
| `time.window` | Event Window | Show timed points (earthquakes…) only from the hours before the app's time. | `hours` (number), required: Timed points (earthquakes…) show when they happened within this many hours before the app's time; 0 shows all | yes |
| `time.range` | Timeline Span | How much time the timeline's track spans: a day, a week, a month, a year or ten years. | `days` (number), required: How many days the timeline's track spans, 1 to 3650 | yes |
| `ui.tileDiagnostics` | Tile Diagnostics | Show the imagery tiles in view by state, the download queues per source and the download rates. | `on` (boolean): Omit to toggle | yes |
| `ui.navigatorStyle` | Navigator Style | Choose the navigator with the mini globe or the classic ring, move pad and zoom slider. | `style` (string), required: one of `globe`, `classic`: globe: mini globe in the rotation ring; classic: ring, move pad and zoom slider | yes |
| `ui.ribbon` | Collapse Ribbon | Collapse or expand the ribbon (Ctrl+F1). | — | no |
| `ui.ribbonCompact` | Compact Ribbon | Show the ribbon as one row of small buttons, without group titles, to leave more room for the globe. | — | no |
| `ui.focusNext` | Next Region | Move the keyboard focus to the next part of the window: the ribbon, the left pane, the right pane, the globe. Tab and the arrow keys then move between its controls; Enter or Space presses one. | — | no |
| `ui.focusPrevious` | Previous Region | Move the keyboard focus to the previous part of the window. | — | no |
| `ui.ribbon.pin` | Pin to Toolbar | Show a tool of a ribbon group on the ribbon, or keep it in the group's menu only. | `group` (string), required: Ribbon group id, such as home.navigate<br>`on` (boolean): Omit to toggle<br>`tool` (string), required: Command id, then a space and its parameters as JSON when it has any | no |
| `ui.quickTools.pin` | Pin to Quick Access | Add a tool to the quick-access buttons beside the place search, or remove it. | `on` (boolean): Omit to toggle<br>`tool` (string), required: Command id, then a space and its parameters as JSON when it has any | no |
| `ui.shortcut.edit` | Change Keyboard Shortcut… | Choose the keys that run a tool. | `tool` (string), required: Command id, then a space and its parameters as JSON when it has any | no |
| `ui.shortcut.set` | Set Keyboard Shortcut | Set the keys that run a tool, remove its shortcut or restore the default. | `keys` (string): Keys such as command+shift+E; empty for no shortcut; omit for the default<br>`tool` (string), required: Command id, then a space and its parameters as JSON when it has any | no |
| `ui.ribbon.resetTools` | Reset Ribbon Tools | Put the ribbon's tools, the quick-access buttons and the keyboard shortcuts back as they were at installation. | — | no |
| `ui.theme` | Theme | Follow the system, or use the dark or light theme. | `theme` (string), required: one of `system`, `dark`, `light` | yes |
| `ui.fullscreen` | Full Screen | Enter or leave full screen. | — | no |
| `ui.minimize` | Minimize | Minimize the window. | — | no |
| `ui.commandSearch` | Command Search | Find and run any command by name. | — | no |
| `settings.units` | Units | Show distances and altitudes in metric or imperial units, or follow the system. | `units` (string), required: one of `system`, `metric`, `imperial` | yes |
| `settings.experience` | Experience Level | Basic shows the everyday tools; Advanced adds the Earth models, other worlds and the forms for web services and feature URLs. | `level` (string), required: one of `basic`, `advanced` | yes |
| `settings.coordinateFormat` | Coordinates | Choose how coordinates are shown. | `format` (string), required: one of `dd`, `dms`, `ddm`, `utm_ups`, `mgrs` | yes |
| `settings.language` | Language | Choose the interface language. | `language` (string), required: one of `system`, `en`, `pt-BR` | yes |
| `style.line` | Map Line Style | Set the colour, width and dash of a kind of map line: borders, roads, railways and other transport, rivers, park outlines or time zone lines. | `color` (string): Hex colour #rrggbb or #rrggbbaa (aa is opacity)<br>`dash` (string): one of `solid`, `dashed`, `dotted`<br>`line` (string), required: one of `country`, `state`, `municipal`, `disputed`, `major_road`, `minor_road`, `roadworks`, `railway`, `service_rail`, `subway`, `tram`, `ferry`, `runway`, `taxiway`, `river`, `canal`, `park`, `time_zone`: Borders (country, state/province, municipal, disputed), roads (motorway to secondary, smaller roads, roadworks), transport (railways, yards and sidings, subways, trams, ferries, runways, taxiways), rivers, canals, park outlines or time zone lines<br>`width` (number): Line width in points, 0.5..6 | yes |
| `style.labelSize` | Name Size | Set the font size of country, state, city or street names, or of the time zones' offsets. | `label` (string), required: one of `country`, `state`, `city`, `road`, `time_zone`<br>`size` (number), required: Font size in points before the map text scale, 6..24 | yes |
| `style.reset` | Reset Map Style | Restore the default border colours, widths, dashes and name sizes. | — | asks first: it discards work or closes GlobeCraft |

## File

| Command | Name | What it does | Parameters | Assistant |
| --- | --- | --- | --- | --- |
| `places.open` | Open KML | Open a KML or KMZ file into My Places. | — | asks first: it reads or writes files on this computer |
| `places.save` | Save | Save My Places to the current KML file. | — | asks first: it reads or writes files on this computer |
| `places.saveAs` | Save As | Save My Places to a new KML or KMZ file. | — | asks first: it reads or writes files on this computer |
| `places.export` | Export Places | Write the places shown (ticked) and the ruler's paths to a GeoJSON or GPX file, for hiking apps, GPS devices and other map programs. My Places stays in its KML file. | `format` (string): one of `geojson`, `gpx`: When the path has no such ending<br>`path` (string): File to write, ending in .geojson or .gpx; a bare name goes into the places folder. Omit to let the user choose in a dialog | asks first: it reads or writes files on this computer |
| `tour.exportMovie` | Export Tour Movie | Draw the selected tour frame by frame and save it as an MP4 movie (H.264, the best quality, with ffmpeg) in the screenshots folder. | `fps` (number): Frames a second, 30 when omitted<br>`name` (string): Tour name (case-insensitive); omit for the selected tour<br>`path` (string): Movie file to write (.mp4 is added); a bare name goes into the screenshots folder. Omit for a new name there | asks first: it reads or writes files on this computer |
| `ui.addData` | Data Sources | Every source GlobeCraft can show, each with a switch, and the keys of those that need one; in advanced use, a web map or points and lines of your own. | — | no |
| `time.exportMovie` | Export Time Loop Movie | Save the timeline's loop at the view now as an MP4 movie (H.264, with ffmpeg) in the screenshots folder: it lasts as long as the loop takes to play at the timeline's speed (at most 10 minutes) and loops seamlessly. Set a loop on the timeline first. | `fps` (number): Frames a second, 30 when omitted<br>`path` (string): Movie file to write (.mp4 is added); a bare name goes into the screenshots folder. Omit for a new name there | asks first: it reads or writes files on this computer |
| `ui.settings` | Settings | Open the settings window. | — | no |
| `file.exportSettings` | Export Settings… | Save every setting, added layers and saved sources included, to a file you can keep or bring to another computer. Service and assistant keys are not included. | — | no |
| `file.importSettings` | Import Settings… | Replace the current settings with ones exported earlier. Keys and open places are kept. | — | no |
| `app.workOffline` | Work Offline | Stop every download: maps, imagery and data come only from what is stored on this computer, and live layers, search, the assistant and update checks pause. | `on` (boolean): Omit to toggle | no |
| `app.quit` | Quit | Close GlobeCraft. When your places have unsaved changes, it asks first whether to save them. | `places` (string): one of `save`, `discard`: When places have unsaved changes: save them to their file first, or quit without them. Omit to ask the user | asks first: it discards work or closes GlobeCraft |

## Help

| Command | Name | What it does | Parameters | Assistant |
| --- | --- | --- | --- | --- |
| `ui.shortcuts` | Shortcuts | Show the mouse and keyboard controls. | — | no |
| `help.documentation` | Documentation | Open the GlobeCraft documentation. | — | no |
| `help.reportIssue` | Report Issue | Report a problem or suggest an idea. | — | no |
| `help.copyDiagnostics` | Copy Diagnostics | Copy the version, system, settings in use and the end of the run log, to paste into an issue. Your location and data addresses are left out. | — | no |
| `ui.about` | About | About GlobeCraft and its data sources. | — | no |
