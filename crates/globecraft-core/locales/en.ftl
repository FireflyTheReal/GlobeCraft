# Embedded UI catalog. Keep keys and variables in sync across locales.

kml-open-dialog-title = Open KML or KMZ

kml-save-dialog-title = Save KML or KMZ as

screenshot-empty-error = Nothing to save yet.

kml-drop-type-error = Only KML, KMZ, GeoJSON, GPX, Shapefile, GeoPackage, CSV, MBTiles or PMTiles files can be dropped here.

globe-placemark-action = Add Placemark Here

globe-fly-to-action = Fly Here

globe-ruler-point-action = Add Ruler Point

globe-copy-coordinates-action = Copy Coordinates

globe-context-menu-hint = Click on the globe.

globe-drop-delete = Drop to delete

app-ready-status = Ready. Drag to rotate, scroll to zoom.

search-empty-status = No results found.

search-pending-status = Searching…

search-input-placeholder = Search a place, address or “lat, lon”

search-submit-action = Search

settings-open-tooltip = Settings
settings-language-label = Language
settings-language-system = System locale ({ $language })
settings-language-system-fallback = System locale ({ $language } — fallback)

navigation-compass-tooltip = Click to align north up

navigation-north-tooltip = North up

navigation-reverse-tooltip = Flip view 180°

navigation-rotate-left-tooltip = Rotate left (hold)

navigation-rotate-right-tooltip = Rotate right (hold)

navigation-pan-north-tooltip = Move north (hold)

navigation-pan-south-tooltip = Move south (hold)

navigation-pan-west-tooltip = Move west (hold)

navigation-pan-east-tooltip = Move east (hold)

navigation-zoom-in-tooltip = Zoom in (hold)

navigation-zoom-out-tooltip = Zoom out (hold)

navigation-zoom-slider-tooltip = Drag to zoom
navigation-east-tooltip = East up
navigation-south-tooltip = South up
navigation-west-tooltip = West up
navigation-ring-tooltip = Drag the ring to rotate the view
navigation-tilt-tooltip = Tilt { $degrees }°: drag to tilt the view, double-click to look straight down
navigation-globe-tooltip = Drag to turn the globe

settings-title = Settings

settings-text-section-title = Text size

settings-ui-scale-label = Buttons and panels

settings-map-scale-label = Map text (names, ruler, scale)

settings-folders-section-title = Where to save files

settings-folder-browse-action = Browse…

settings-screenshot-folder-label = Screenshots (WebP):

settings-screenshot-folder-dialog-title = Screenshots folder

settings-kml-folder-label = KML/KMZ files:

settings-kml-folder-dialog-title = KML/KMZ folder

settings-folder-creation-help = Folders are created automatically when saving.

settings-reset-action = Restore Defaults

settings-cache-section-title = Map cache
settings-cache-clear-action = Clear On-Disk Cache
settings-cache-clear-help = Removes downloaded map tiles. They download again when needed.
settings-cache-clearing-label = Clearing cache…
settings-cache-cleared-status = On-disk tile cache cleared.
settings-cache-clear-error = Could not clear on-disk cache: { $error }
settings-cache-disk-usage = { $size } on disk
settings-cache-measuring-label = Measuring…
settings-cache-usage-unavailable = Cache size unavailable

layers-section-title = Layers

layers-search-placeholder = Search layers…
layers-search-clear = Clear the layer search
layers-search-active-only = Active only
layers-search-active-help = Show only layers that are on.
layers-search-empty = No layers match “{ $query }”.
layers-search-empty-active = No layers are on.

wayback-loading-status = Loading available dates…

yesterday-older-tooltip = The day before (moves the app's time a day back)
yesterday-newer-tooltip = The day after (moves the app's time a day on)
wayback-older-tooltip = Older

wayback-newer-tooltip = Newer

wayback-fallback-help = Not every place has a snapshot on every date; missing areas fall back to the nearest available imagery.

layers-grid-toggle = Latitude/longitude grid

layers-country-borders-toggle = Country borders (worldwide)

layers-state-borders-toggle = States / provinces (worldwide)
layers-state-altitude-label = States visible below

layers-place-labels-toggle = Country, state and city names

layers-municipal-borders-toggle = Municipal borders


layers-boundary-attribution = Borders and names: OpenStreetMap contributors (ODbL) via OpenFreeMap and OpenMapTiles; Natural Earth (public domain) offline.

boundaries-loading-status = Loading borders and names…
boundaries-osm-loading-status = Loading OpenStreetMap borders…

layers-atmosphere-toggle = Atmosphere and stars

layers-sunlight-toggle = Real-time sunlight (day/night)
layers-stars-toggle = Stars
layers-milky-way-toggle = Milky Way (NASA background)
layers-night-lights-toggle = City lights at night (NASA Black Marble)

layers-auto-rotation-toggle = Auto-rotate

layers-flights-toggle = Real aircraft (OpenSky + ADSB.lol)
aircraft-summary-status = Real tracked aircraft: { $count } | OpenSky: { $global } | ADSB.lol: { $local }
aircraft-loading-status = loading
aircraft-zoom-in-status = zoom in
aircraft-updated-seconds-status = { $seconds } s ago
aircraft-updated-status = { $minutes } min ago
aircraft-source-error = { $source }: { $error }
aircraft-hover-tooltip = { $code }  (ICAO { $hex })
    Altitude: { $altitude }  |  Speed: { $speed }
    Heading: { $heading }  |  Vertical rate: { $vertical_rate }
    Position { $age } s old
cmd-ui-legend = Legend
cmd-ui-legend-help = Shows what the colours on the globe mean: a selected flight's altitudes, rain radar, aurora and places of interest. Opens by itself when one of them appears.
polar-imagery-attribution = Polar imagery: NASA Blue Marble and MODIS (GIBS)
antarctic-claim-united-kingdom = British Antarctic Territory (United Kingdom)
antarctic-claim-argentina = Argentine Antarctica (Argentina)
antarctic-claim-chile = Chilean Antarctic Territory (Chile)
antarctic-claim-norway = Queen Maud Land (Norway)
antarctic-claim-australia = Australian Antarctic Territory (Australia)
antarctic-claim-france = Adélie Land (France)
antarctic-claim-new-zealand = Ross Dependency (New Zealand)
antarctic-claim-unclaimed = Marie Byrd Land (unclaimed)
legend-title = Legend
legend-empty = Nothing on the globe has a colour key right now.
legend-flight-altitude = Selected flight: altitude
legend-on-ground = on the ground
legend-ship-speed = Selected ship: speed
legend-ship-still = lying still or unknown
legend-ship-dashes = Dashes: the way by sea as estimated, ahead and where nobody heard the ship.
legend-radar = Rain radar
legend-radar-band = { $name } ({ $range })
legend-radar-light = light
legend-radar-moderate = moderate
legend-radar-heavy = heavy
legend-radar-very-heavy = very heavy
legend-radar-extreme = extreme, hail possible
legend-aurora = Aurora: chance
legend-wind = Wind, { $height }
legend-poi = Places of interest
legend-lidar-view = LiDAR view
legend-lidar-height = Ground and points by height round what you look at: the scale follows the view.
legend-lidar-height-world = Ground by height round what you look at, from far up all the heights there are: the scale follows the view.
legend-lidar-relief = Relief: grey ground, the hillshade alone.
legend-lidar-shading = Lit from the north-west, slopes steepened twice: what faces the light is bright, what faces away dark. Edges of points stand out darker.
legend-lidar-shading-world = Lit from the north-west, slopes steepened twice: what faces the light is bright, what faces away dark.
legend-points = LiDAR points (Point clouds)
legend-points-ground = Ground
legend-points-low-vegetation = Low vegetation
legend-points-medium-vegetation = Medium vegetation
legend-points-high-vegetation = Trees
legend-points-buildings = Buildings
legend-points-water = Water
legend-points-bridges = Bridges
legend-points-structures = Other structures
legend-points-other = Unclassified
legend-points-height = Darker low, brighter high.
legend-points-coverage = Dashed outline: where points can load (IGN LiDAR HD, France)
legend-earthquakes = Earthquakes: depth of the focus
legend-earthquakes-help = Larger is stronger; older ones fade; tilted, a stem reaches down to the focus.
legend-lightning = Lightning (GOES GLM): age
legend-lightning-new = just now
legend-lightning-help = Larger is more energy; a ring marks a flash of the last 20 seconds.
legend-cyclones = Tropical cyclones (Saffir-Simpson)
legend-cyclone-depression = Depression
legend-cyclone-storm = Tropical storm
legend-cyclone-category-1 = Category 1
legend-cyclone-category-2 = Category 2
legend-cyclone-category-3 = Category 3
legend-cyclone-category-4 = Category 4
legend-cyclone-category-5 = Category 5
legend-cyclone-observed = Track so far
legend-cyclone-forecast = Forecast track
legend-cyclone-cone = Forecast cone
legend-cyclone-winds = Winds of { $knots } kt reach
legend-models = Terrain and building models in view
legend-air-quality = Air quality: PM2.5 (µg/m³)
legend-pm25-band = { $name } ({ $range })
legend-pm25-good = Good
legend-pm25-moderate = Moderate
legend-pm25-sensitive = Unhealthy for sensitive groups
legend-pm25-unhealthy = Unhealthy
legend-pm25-very-unhealthy = Very unhealthy
legend-pm25-hazardous = Hazardous
legend-satellite-shadow = In the Earth's shadow
legend-satellite-footprint = Selected: the ground that sees it
legend-map-layer-loading = Legend loading…
legend-map-layer-failed = The service gave no legend for this layer.
poi-group-food = Food and drink
poi-group-shopping = Shopping
poi-group-lodging = Lodging
poi-group-culture = Culture
poi-group-health = Health
poi-group-education = Education
poi-group-transport = Transport
poi-group-nature = Nature and parks
poi-group-terrain = Peaks
poi-group-water = Water
poi-group-worship = Places of worship
poi-group-services = Services
cmd-flight-select = Select a Flight
cmd-flight-select-help = Follows one plane: its track so far, where it flies from and to, and its position every few seconds.
cmd-flight-clear = Close the Flight
cmd-flight-clear-help = Stops following the selected plane.
cmd-satellite-select = Select a Satellite
cmd-satellite-select-help = Shows one full revolution of a satellite's orbit at its height, predicted from its orbital elements, and a card with its height and speed.
cmd-satellite-clear = Close the Satellite
cmd-satellite-clear-help = Hides the selected satellite's orbit and card.
cmd-vessel-select = Select a Ship
cmd-vessel-select-help = Shows a ship as a selected plane is shown: its voyage since it left port, the way still ahead by sea, both ports, and what it is.
cmd-vessel-clear = Close the Ship
cmd-vessel-clear-help = Hides the selected ship's voyage and details.
cmd-airport-board = Airport Board
cmd-airport-board-help = Shows the planes coming to an airport and leaving it, from the live flights near it.
cmd-airport-clear = Close the Airport Board
cmd-airport-clear-help = Hides the airport board.
cmd-photo-select = Show a Street-Level Photo
cmd-photo-select-help = Shows a photo from the street-level photos around the view in the side pane, with who took it and its licence.
cmd-photo-near = Street View Here
cmd-photo-near-help = Flies down to the street-level photo nearest to a place and opens it to look around in.
cmd-photo-step = Step to the Next Photo
cmd-photo-step-help = Goes on to the photo taken after or before the one shown, on the same drive or walk, and keeps looking the same way (← and → in the large view).
photo-previous = Previous photo
photo-next = Next photo
cmd-photo-walk = Walk On
cmd-photo-walk-help = Goes to the next street-level photo in a direction, and keeps looking the same way (↑ and ↓ in the large view, or a click on the street).
cmd-photo-date = Same Spot, Other Day
cmd-photo-date-help = Shows the street-level photo taken at the same spot on another day.
cmd-photo-clear = Close the Photo
cmd-photo-clear-help = Closes the street-level photo shown.
cmd-photo-large = Show the Photo Large
cmd-photo-large-help = Opens the photo shown over the globe: a 360° photo to look around in, a flat one to zoom into.
cmd-photo-look-at = View at Street Level
cmd-photo-look-at-help = Opens the street-level photo that shows a place best, turned towards it.
cmd-photo-drive = Drive Along
cmd-photo-drive-help = Goes from photo to photo by itself: along the street, or along the line drawn with the ruler. The space bar starts and stops it in the large view.
cmd-photo-compare = Then and Now
cmd-photo-compare-help = Shows the same spot on another day beside the photo, with a slider between them.
cmd-photo-filter = Choose Which Photos Show
cmd-photo-filter-help = Only 360° photos, or only those taken since a year: on the roads, on the map and when you walk on.
cmd-photo-copy-link = Copy a Link to the Photo
cmd-photo-copy-link-help = Copies the photo’s page, looking the way you look now. Of a photo of your own it copies a GlobeCraft link to the place.
cmd-photo-keep = Keep the Photo as a Place
cmd-photo-keep-help = Adds a place where the photo was taken, with its day and the links to open it again.
cmd-photo-save = Save the Photo
cmd-photo-save-help = Saves what you look at as a picture, with the photo’s author and licence written under it.
cmd-photo-names = Names in the Photo
cmd-photo-names-help = Writes street names on the ground, and shops and sights where they stand (OpenStreetMap).
cmd-photo-even-light = Even Brightness
cmd-photo-even-light-help = Brightens dark photos, their shadows most, and eases glaring ones, so that the light stays about the same from photo to photo.
cmd-photo-measure = Measure in the Photo
cmd-photo-measure-help = Click two points on the street or on a building. A second point over the first one gives a height. About right only: it rests on the 3D buildings and on a camera 2.2 m high.
cmd-photo-headset = Show in the Headset
cmd-photo-headset-help = Look around in the photo with a virtual reality headset on this computer (Windows and Linux). Look at a ring on the street for a moment, or point at it and press the trigger, to go on; the stick turns you, the menu button leaves.
cmd-photo-own = My Own Photos
cmd-photo-own-help = Your own street photos on the map, from files on this computer, and sending them to Panoramax.
cmd-photo-add-own = Add My Own Photos
cmd-photo-add-own-help = Puts pictures from this computer on the map, 360° ones too, where their camera says they were taken. The files stay where they are.
cmd-photo-place-own = Move My Photo
cmd-photo-place-own-help = Puts one of your own photos at another place, or turns it.
cmd-photo-remove-own = Remove My Photo
cmd-photo-remove-own-help = Takes one of your own photos off the map. Its file stays.
cmd-webcam-select = Show a Webcam
cmd-webcam-select-help = Shows a public webcam’s current picture in the side pane, with who publishes it and its credit. Selecting it again reloads the picture.
cmd-webcam-clear = Close the Webcam
cmd-webcam-clear-help = Closes the webcam shown.
cmd-webcam-large = Show the Webcam Large
cmd-webcam-large-help = Opens the webcam’s picture over the globe to zoom into, or to look along a panorama.
cmd-webcam-video = Play the Webcam’s Video
cmd-webcam-video-help = Plays the webcam’s live video in the app, in its card and large view (cameras with a live stream only).
satellite-card-catalogue = NORAD { $norad } • { $group }
satellite-card-height = Height { $height }
satellite-card-speed = Speed { $speed }
satellite-card-over = Over { $place }
satellite-card-sunlit = In sunlight
satellite-card-in-shadow = In the Earth's shadow
satellite-card-footprint = Seen from the ground within { $radius } (the ring)
satellite-card-passes = Next passes over the centre of the view:
satellite-card-pass = { $rise } to { $set }, { $height }° high at most
satellite-card-pass-visible = { $rise } to { $set }, { $height }° high at most, visible to the eye
satellite-card-no-passes = None in the next 24 hours.
satellite-card-always-up = Above the horizon all the time, { $height }° high.
satellite-card-orbit = One orbit in { $period } min • inclination { $inclination }°
satellite-card-source = { $model ->
        [sgp4] Predicted with SGP4 from CelesTrak elements { $days } days old
       *[simple] Estimated from CelesTrak elements { $days } days old
    }
flight-card-route = { $from } → { $to }
flight-card-route-loading = Looking up the route…
flight-card-route-unknown = Route unknown
flight-card-route-unsure = The published route may not be this flight's.
flight-card-flown = Flown { $time }
flight-card-to-go = { $distance } to go
flight-card-track-loading = Loading the track…
flight-card-error = No track: { $error }
flight-card-built = built { $year }
flight-card-altitude = { $height }
flight-card-gps-altitude = GPS { $height }
flight-card-level = level
flight-card-vertical-rate = { $rate }
flight-card-selected-altitude = autopilot { $height }
flight-card-ground-speed = { $speed } over ground
flight-card-indicated-airspeed = IAS { $speed }
flight-card-true-airspeed = TAS { $speed }
flight-card-mach = Mach { $mach }
flight-card-track = track { $degrees }°
flight-card-selected-heading = autopilot heading { $degrees }°
flight-card-wind = wind from { $degrees }° at { $speed }
flight-card-temperature = { $temperature } outside
flight-card-squawk = squawk { $code }
flight-card-category = category { $category }
flight-card-position-source = position by { $source }
flight-card-emergency = Emergency: { $kind }
follow-cockpit = From the Cockpit
flight-card-source = Track and route: ADSB.lol (ODbL)
layers-weather-toggle = Live precipitation radar (RainViewer)
layers-clouds-toggle = Satellite cloud map (Matt Eason)
layers-live-overlays-help = Aircraft positions come from live tracking (coverage incomplete); global updates ~17 min and nearby updates ~90 s. Cloud imagery ~3 h; rain radar ~10 min. Internet required.


navigation-reset-north-action = North Up

navigation-global-view-action = Global View

search-results-label = Search results:

placemarks-section-title = Placemarks

placemarks-name-placeholder = Name

placemarks-add-center-action = At Center

placemarks-fly-to-action = Go

kml-drop-zone-hint = Drag a .kml or .kmz file here


kml-save-tooltip = Saves into the KML/KMZ folder (see Settings)


kml-open-action = Open KML/KMZ…

ruler-section-title = Ruler

ruler-enable-toggle = Measure distances (click on the globe)

ruler-clear-action = Clear Ruler


screenshot-save-action = Save Screenshot (WebP)

settings-folders-action = Change Folders…

controls-help-toggle = Show controls help

controls-help-text = • Drag (left): rotate the globe
    • Right-drag / Shift+drag / two-finger turn: rotate the view
    • Wheel / pinch or +/-: zoom
    • Shift+scroll / Shift+drag up or down: tilt   • U: look straight down
    • Double-click: fly to the point
    • Arrow keys: move   • N: north up
    • Right-click: context menu

placemarks-fallback-name = Unnamed

provider-satellite-label = Satellite (Esri World Imagery)
provider-sentinel2-label = Open satellite (Sentinel-2, 2016)
provider-night-lights-label = Earth at Night (NASA Black Marble 2016)

provider-wayback-label = Historical imagery (Esri Wayback)

provider-streets-label = Streets (OpenStreetMap)

provider-topography-label = Terrain/Topography (OpenTopoMap)

provider-plain-label = No imagery (plain relief)

provider-imagery-attribution = Imagery © Esri, Maxar, Earthstar Geographics

provider-streets-attribution = © OpenStreetMap contributors

# Whole messages: arguments retain the original numeric formatting.

kml-save-success = Saved to { $path }

kml-save-error = Error saving: { $error }

kml-import-success =
    { $count ->
        [1] { $count } placemark imported.
       *[other] { $count } placemarks imported.
    } — { $path }

kml-open-error = Error opening: { $error }

screenshot-save-success = Screenshot saved: { $path }

screenshot-save-error = Error: { $error }

search-navigation-status = Going to { $destination }

search-results-status =
    { $count ->
        [1] { $count } result found.
       *[other] { $count } results found.
    }

search-request-error = Search error: { $error }

wayback-snapshot-attribution = { $attribution } — snapshot { $date }

placemarks-generated-name = Place { $number }

wayback-availability-status = { $count } snapshots available


ruler-measurement-summary = Points: { $count }   Total: { $distance }

statusbar-tiles-loading = loading { $count } tiles

statusbar-camera-center = Center: { $latitude }°, { $longitude }°

statusbar-camera-altitude = Camera altitude: { $distance }
statusbar-cursor-elevation = Elevation: { $distance }


settings-uncap-fps-toggle = Uncap FPS (restart required)
settings-render-quality = Globe resolution
settings-render-quality-screen = Screen size
settings-render-quality-hd = HD (1080p)
settings-render-quality-sd = SD (720p)
settings-render-quality-help = How many pixels the globe draws. HD and SD draw fewer than a large or Retina screen has and load coarser tiles: lighter frames, a softer picture. Moving frames stay a share of it.
settings-motion-resolution-auto = Lighter frames while moving, flat view (automatic)
settings-motion-resolution = Resolution while moving, flat view
settings-motion-resolution-help = While the view moves, frames render at a share of the full resolution, so they come quickly. Automatic uses 40 %. 100 % is sharpest and slowest.
settings-motion-resolution-relief-auto = Lighter frames while moving, 3D terrain (automatic)
settings-motion-resolution-relief = Resolution while moving, 3D terrain
settings-motion-resolution-relief-help = With 3D terrain on, while the view moves or terrain loads, frames render at a share of the full resolution. Automatic uses 28 %. 100 % is sharpest and slowest.
settings-smooth-relief-toggle = Smooth 3D terrain transitions
settings-smooth-relief-help = Terrain detail blends in as you zoom, newly loaded terrain rises gently, and terrain fades out between 100 and 200 km. Turn off for speed: detail changes at once and terrain stops at 150 km.
settings-gpu-globe-toggle = Draw the globe on the GPU (beta, restart required)
settings-gpu-globe-help = Faster on most graphics cards. Close views, the grid, relief and any GPU problem still use the CPU renderer. Turn this off if the globe looks wrong.
settings-gpu-globe-running = In use: { $adapter }.
settings-gpu-globe-not-running = The CPU draws the globe:
settings-frame-sync-help = By default, presentation synchronizes with the display refresh rate. G-SYNC/FreeSync is configured in your display and graphics driver.

# Explorer / Visualização e novas camadas — conteúdo bilíngue
top-explore-action = Explore +
top-earth = Earth
top-moon = Moon
top-custom-planet = Custom planet
explorer-pane-title = Explorer
explorer-selected-location = Selected location
explorer-search-place = Search for a place to view information
explorer-latlon = Latitude { $latitude } · Longitude { $longitude }
explorer-center = Center: { $latitude }, { $longitude }
explorer-place-photos = Place photos
explorer-photos-opened = Photo gallery opened in browser
explorer-view-osm = View on OpenStreetMap
explorer-map-opened = Map opened in browser
explorer-photo-copyright = Photos are searched on Wikimedia Commons and copyright belongs to their creators. Place details open in your browser; these are not Google Maps reviews.
explorer-narrated-tour = Narrated tour (TTS)
explorer-tour-default = We are exploring { $place }. Explore the location on the globe and choose points of interest to continue your tour.
explorer-read-aloud = ▶ Read text aloud
explorer-speech-sent = Text sent to speech synthesizer
explorer-bodies = Celestial bodies
explorer-earth = Earth
explorer-moon = Moon
explorer-custom-planet = Custom planet
explorer-name = Name:
explorer-image = Image:
explorer-browse = Browse
explorer-display-planet = Display planet image
explorer-planet-displayed = Planet displayed on the globe
explorer-save-planet = Save planet…
explorer-load-planet = Load planet…
explorer-planet-loaded = Planet and sky loaded on the globe
explorer-planet-saved = Planet and sky embedded in { $path }
explorer-file-working = Processing file…
explorer-embedded-image = Embedded image
explorer-sky-galaxy = Custom sky and galaxy
explorer-image-path = Image file path
explorer-display-galaxy = Display galaxy
explorer-sky-applied = Sky applied to the globe background
explorer-sky-preview = The custom sky is previewed here; it is not used as the Earth renderer skybox.
live-clouds-failed = Cloud update failed
live-cached-image =  (cached image shown)
live-clouds-ok = Clouds: Matt Eason (3-hour updates)
live-clouds-none-kept = No clouds were kept for { $time } UTC (kept from 9 March 2026, every 3 hours)
live-clouds-archived = Clouds of { $time } UTC (Matt Eason, kept by Joshua Binswanger)
live-clouds-loading = Clouds: loading satellite imagery…
live-radar-failed = Radar update failed
live-radar-age = Rain radar: observation approximately { $minutes } min old
live-radar-loading = Rain radar: loading RainViewer data…
sidebar-cloud-source = Cloud data: Matt Eason / EUMETSAT
sidebar-radar-source = Radar data: RainViewer
glint-credit = Sun glint: Matt Eason · Live Cloud Maps · Contains modified EUMETSAT data
live-cloud-credit = Matt Eason · Live Cloud Maps · Contains modified EUMETSAT data
live-radar-credit = Precipitation radar: RainViewer (rainviewer.com)

# Native desktop menus
menu-file-title = File
menu-kml-open = Open KML/KMZ…
menu-add-data = Data Sources…
menu-kml-save = Save KML/KMZ
menu-kml-save-as = Save KML/KMZ As…
menu-screenshot-save = Save Screenshot
menu-quit-action = Quit GlobeCraft


settings-distance-units-label = Distance units
settings-units-system = System locale ({ $unit })
settings-units-metric = Kilometers / meters
settings-units-imperial = Miles / feet

ruler-unit-automatic = Automatic
ruler-unit-centimeters = Centimeters
ruler-unit-meters = Meters
ruler-unit-kilometers = Kilometers
ruler-unit-inches = Inches
ruler-unit-feet = Feet
ruler-unit-yards = Yards
ruler-unit-miles = Miles
ruler-unit-nautical-miles = Nautical miles
ruler-unit-smoots = Smoots
ruler-unit-degrees = Degrees
ruler-unit-arcseconds = Arcseconds
ruler-unit-football-fields = Football fields
ruler-unit-american-football-fields = American football fields
ruler-units-label = Units
ruler-distance-smoots = { $value } smoots
ruler-distance-football-fields = { $value } football fields
ruler-unit-automatic-help = Use the distance units selected in Settings.
ruler-unit-centimeters-help = 1 centimeter = 0.01 meters.
ruler-unit-meters-help = 1 meter = 100 centimeters.
ruler-unit-kilometers-help = 1 kilometer = 1,000 meters.
ruler-unit-inches-help = 1 inch = 2.54 centimeters.
ruler-unit-feet-help = 1 foot = 12 inches.
ruler-unit-yards-help = 1 yard = 3 feet.
ruler-unit-miles-help = 1 mile = 1,760 yards.
ruler-unit-nautical-miles-help = 1 nautical mile = 1,852 meters.
ruler-unit-smoots-help = 1 smoot = 67 inches.
ruler-unit-degrees-help = Central angle along the measured path on the globe.
ruler-unit-arcseconds-help = 1 arcsecond = 1/3,600 of a degree of central angle.
ruler-unit-football-fields-help = One American football field is 100 yards, excluding end zones.

statusbar-units-hint = Right-click: distance units
statusbar-format-hint = Click: copy · Right-click: coordinate format
altitude-edit-tooltip = Set an exact camera altitude
altitude-edit-title = Camera altitude
altitude-apply-action = Apply
altitude-cancel-action = Cancel
altitude-input-error = Enter a number between { $minimum } and { $maximum } { $unit }.

settings-hide-navigation-controls-toggle = Hide navigation controls
settings-navigator-style-label = Navigator:
settings-navigator-globe = Globe
settings-navigator-classic = Classic

settings-close-action = Close

ruler-point-edit-help = Alt-click: new path · Drag: move · Hover + Delete: remove
ruler-point-edit-help-macos = Option-click: new path · Drag: move · Hover + Delete: remove
compass-north = N
compass-northeast = NE
compass-east = E
compass-southeast = SE
compass-south = S
compass-southwest = SW
compass-west = W
compass-northwest = NW
compass-heading = { $degrees }° { $direction }
compass-heading-tooltip = Direction at the top of the map, clockwise from true north. Click to reset north.
layers-grid-numbers-toggle = Show numbers
ruler-bearing-label = Last segment bearing: { $bearing }
ruler-bearing-tooltip = Initial geodesic bearing from the previous point to the last point, clockwise from true north.
grid-coordinate-label = { $degrees }° { $direction }

menu-edit-title = Edit
edit-undo-action = Undo
edit-redo-action = Redo

ruler-points-title = Ruler coordinates
ruler-path-heading = Path { $number }
ruler-point-row = { $number }: { $latitude }°, { $longitude }°
ruler-point-edit-mode = Edit selected point
ruler-point-add-mode = Add a point
ruler-point-latitude = Latitude (°)
ruler-point-longitude = Longitude (°)
ruler-point-new-path-toggle = Start a separate path
ruler-point-input-help = Decimal degrees. Negative latitude is south; negative longitude is west.
ruler-point-apply-action = Apply
ruler-point-add-action = Add Point
ruler-point-new-action = New Point
ruler-point-close-action = Close

settings-earth-model-label = Earth model
earth-model-sphere = Perfect Sphere
earth-model-wgs84 = Realistic — WGS 84 (G2296)
earth-model-sphere-help = Original mean-radius sphere. Optional alternative to the realistic Earth model.
earth-model-wgs84-help = Default Earth model, with WGS 84 ellipsoid geometry and geodesics. G2296 reference frame: EPSG:10606 (2D), EPSG:10605 (3D); no epoch transformations, tectonic motion, terrain or geoid heights. Uses the CPU globe renderer.

places-root-name = My Places
places-document-name = Document
places-folder-name = New folder
places-link-fallback-name = Network link
places-link-error = The network link could not be loaded: { $error }
places-link-dialog-title = Network Link
places-link-dialog-name = Name
places-link-dialog-url = Link
places-link-dialog-refresh = Refresh every (s)
places-link-dialog-refresh-hint = once
places-link-dialog-add = Add
places-link-address = Link: { $href }
places-overlay-fallback-name = Picture on the ground
places-screen-fallback-name = Picture on the screen
places-model-fallback-name = 3D model
places-model-error = 3D model “{ $name }” could not be read: { $error }
places-model-pictures-missing = 3D model “{ $name }”: { $count } of its pictures were not found.
places-model-heading = Direction
places-model-size = Size
places-model-height = Height
places-model-on-ground = On the ground
places-model-over-ground = Over the ground
places-model-over-sea = Over the sea
places-model-here = Bring Here
places-model-here-help = Move the model to the middle of the view.
places-overlay-picture-error = The picture on the ground could not be read: { $error }
places-overlay-opacity-label = Opacity
places-overlay-handles-hint = Drag the picture to move it, a corner to scale it, the round handle to turn it.
places-overlay-stretch = Stretch Corners
places-overlay-stretch-help = Drag each corner on its own with the ruler; run again to finish.
places-add-folder-action = + Folder
places-delete-action = Delete
places-visible-help = Show this place and its children on the globe
places-empty-help = Open a KML or KMZ file or add a place. Drag places into folders to organize them.
places-description-placeholder = Description

# Worldwide layers and the 3D Easter egg (merged)
flat-earth-title = ✦ SECRET FLAT EARTH
flat-earth-unlocked = Flat-Earth Easter egg unlocked! Press Esc to return.
flat-earth-disclaimer = A visual joke, not a scientific Earth model.
flat-earth-hint = Drag: rotate · Shift: pan · Scroll: zoom · Double-click: reset · Esc: exit
flat-earth-return = Back to globe
flat-earth-image-error = Could not load the hidden illustration.
layers-vessels-toggle = Worldwide AIS ships
layers-webcams-toggle = Live webcams (panoramas, roads, volcanoes)
layers-aurora-toggle = Aurora (NOAA forecast)
layers-cyclones-toggle = Tropical cyclones (GDACS)
ribbon-layer-cyclones = Cyclones
cyclones-loading-status = Loading the active storms from GDACS…
cyclones-loaded-status = { $count ->
        [one] One active storm
       *[other] { $count } active storms
    }, read { $minutes } min ago. The track follows the timeline: solid where observed, dashed forecast, the cone and the 34/50/64 kt winds at the time shown.
cyclones-credit = Tropical cyclones: GDACS (EC JRC, UN OCHA)
cyclones-label = { $name } · { $wind }
layers-point-clouds-toggle = LiDAR point clouds (IGN, France)
ribbon-layer-point-clouds = Point Clouds
point-clouds-zoom-help = Come down below 3 km over France to load the LiDAR points round what you look at.
point-clouds-outside-status = No LiDAR points here: IGN's LiDAR HD covers France.
point-clouds-loading-status = Loading the LiDAR points from IGN…
point-clouds-loaded-status = { $count ->
    [one] One point round the view. They load again when you move on.
   *[other] { $count } points round the view. They load again when you move on.
}
point-clouds-legend = Colours: ground tan, vegetation light to dark green, buildings red, water blue; brighter is higher.
point-clouds-credit = LiDAR: IGN LiDAR HD
lidar-view-label = LiDAR view
lidar-view-tooltip = Swipe between the view and the ground without imagery as LiDAR surveys show it: coloured by height and lit by a steep hillshade, with the LiDAR points over it
lidar-view-colours-label = Colours
lidar-view-colours-height = Height
lidar-view-colours-relief = Relief
lidar-view-ground-only = Points: ground only
lidar-view-ground-only-tooltip = Of the Point clouds layer, only the points classed as ground: the bare earth under trees and buildings
lidar-view-full = Whole view
lidar-view-full-tooltip = The LiDAR view over the whole view instead of beside a split
lidar-view-needs-terrain = Turn 3D Terrain on: the LiDAR view is drawn from the relief
lidar-view-swap-tooltip = Click to move the LiDAR view to the other side; drag to move the split
lidar-view-title = LiDAR · { $colours }
lidar-view-title-ground = LiDAR · { $colours } · ground only
lidar-view-legend = Heights round what you look at, low blue to high red (the scale in the Legend), lit from the north-west with slopes steepened; Relief shows the shading alone. The relief comes from the finest elevation model of the place (LiDAR where there is one).
layers-lightning-toggle = Lightning (NOAA GOES)
ribbon-layer-lightning = Lightning
lightning-loading-status = Loading the last five minutes of flashes from NOAA…
lightning-sources-label = Sources
lightning-source-goes = NOAA GOES: the Americas, Atlantic and Pacific
lightning-source-mtg = EUMETSAT Meteosat: Europe, Africa, Middle East
lightning-loaded-status = { $count ->
    [one] One flash in the last five minutes. The Americas, the Atlantic and the Pacific only.
   *[other] { $count } flashes in the last five minutes. The Americas, the Atlantic and the Pacific only.
}
lightning-credit = Lightning: NOAA GOES GLM
layers-air-quality-toggle = Air quality (OpenAQ)
ribbon-layer-air-quality = Air Quality
air-quality-no-key-status = Needs your free OpenAQ key: Settings → Keys.
air-quality-loading-status = Loading the stations' newest readings from OpenAQ…
air-quality-loaded-status = { $count ->
    [one] One station's fine particles (PM2.5) of the last three hours.
   *[other] { $count } stations' fine particles (PM2.5) of the last three hours.
}
air-quality-legend = Colours: the US EPA's PM2.5 categories, from good (green, up to 9 µg/m³) to hazardous (maroon, over 225).
air-quality-credit = Air quality: OpenAQ and its providers
keys-openaq = OpenAQ
keys-openaq-help = Air quality stations (Layers → Air quality).
keys-eumetsat = EUMETSAT Data Store
keys-eumetsat-help = Lightning over Europe and Africa from Meteosat (Layers → Lightning): your API consumer key and secret from EUMETSAT, typed as key:secret.
ribbon-layer-aurora = Aurora
aurora-loading-status = Loading the aurora forecast…
aurora-loaded-status = Forecast for { $time } (in { $minutes } min) • highest chance { $peak } % • shown near the present only
aurora-credit = Aurora: NOAA SWPC
aircraft-credit = Aircraft: OpenSky Network · ADSB.lol (ODbL)
vessels-credit = Ships: Open Waters AIS (openwaters.io)
vessels-fallback-credit = Ships: Fintraffic Digitraffic (CC BY 4.0)
satellites-credit = Satellites: CelesTrak
traffic-credit = Traffic: © TomTom
aurora-source = NOAA Space Weather Prediction Center (OVATION)
layers-wind-toggle = Wind (NOAA GFS)
ribbon-layer-wind = Wind
wind-loading-status = Loading the wind…
wind-loaded-status = Wind from the GFS run of { $run }, its hours { $from } to { $to } blended for the app's time (follows the timeline).
wind-source = NOAA Global Forecast System, on the AWS Open Data registry
gfs-credit = Weather: NOAA GFS
temperature-loading-status = Loading the temperature…
temperature-loaded-status = Temperature 2 m above the ground from the GFS run of { $run }, its hours { $from } to { $to } blended for the app's time (follows the timeline).
pressure-loading-status = Loading the pressure…
pressure-loaded-status = Pressure at sea level from the GFS run of { $run }, its hours { $from } to { $to } blended for the app's time (follows the timeline). Isobars every 4 hPa; H a high, L a low.
layers-temperature-toggle = Temperature
layers-pressure-toggle = Air pressure
ribbon-layer-temperature = Temperature
ribbon-layer-pressure = Pressure
legend-temperature = Temperature 2 m above the ground
legend-pressure = Air pressure at sea level
precipitation-loading-status = Loading the precipitation…
precipitation-loaded-status = Rain and snow falling at the ground from the GFS run of { $run }, its hours { $from } to { $to } blended for the app's time (follows the timeline).
layers-precipitation-toggle = Rain and snow (forecast model)
ribbon-layer-precipitation = Precipitation
legend-precipitation = Rain and snow falling (forecast model)
layers-timezones-toggle = Time zones
layers-sea-names-toggle = Sea and undersea names
ribbon-layer-sea-names = Sea Names
sea-names-help = Oceans, seas, gulfs and straits, exclusive economic zones and undersea features (seamounts, trenches, ridges…), each at the altitudes where it fits the view.
sea-names-source = Marine Regions gazetteer (Flanders Marine Institute, CC BY 4.0); IHO-IOC GEBCO Gazetteer of Undersea Feature Names
sea-names-credit = Names: MarineRegions.org, IHO-IOC GEBCO Gazetteer
street-photos-credit = Photos: Panoramax, Mapillary contributors
commons-photos-credit = Photos: Wikimedia Commons
ribbon-layer-timezones = Time Zones
timezones-loading-status = Loading the time zones…
timezones-loaded-status = { $count } time zones • the local time under the cursor shows in the status bar
timezones-source = timezone-boundary-builder (OpenStreetMap, ODbL)
timezones-credit = Time zones: timezone-boundary-builder, © OpenStreetMap contributors
statusbar-cursor-local-time = Local time: { $time }
layers-satellites-toggle = Satellites (predicted CelesTrak orbits)
layers-traffic-toggle = Live congestion (TomTom; optional key)
layers-traffic-key = TomTom key
layers-roads-toggle = Roads (OSM)
layers-buildings-toggle = Buildings
layers-street-photos-toggle = Street-level photos (Panoramax, Mapillary)
layers-commons-photos-toggle = Photos of places (Wikimedia Commons)
layers-street-photos-key = Mapillary key (optional)
layers-railways-toggle = Railways, subways and trams (OSM)
layers-ferries-toggle = Ferry routes (OSM)
layers-airports-toggle = Airports (OSM)
layers-poi-toggle = Places of interest (OSM)
layers-peaks-toggle = Mountain peaks (OSM)
layers-waters-toggle = Rivers and water names (OSM)
layers-parks-toggle = Parks and nature reserves (OSM)
transport-zoom-help = Zoom in to see them (below { $altitude } altitude)
transport-loading-status = Loading…
transport-error-status = Map data not available: { $error }

roads-zoom-help = Zoom in for roads (below { $altitude } altitude)
buildings-zoom-help = Buildings show below { $altitude }.
roads-legend = Gray = traffic unknown; red = under construction (NOT a traffic jam)
buildings-legend = Blocks from Overture Maps: OpenStreetMap, then Microsoft and Google footprints. Heights are mapped, counted in floors, or assumed (two storeys).
street-photos-zoom-help = Street-level photos show below { $altitude }.
street-photos-help = Blue roads have photos: strong blue 360° ones, pale blue ordinary ones. Click a road to see it from there. A dot is a photo off the roads, with the way the camera looked (orange: Panoramax; green: Mapillary).
commons-photos-help = Violet dots: photos of places, buildings and landscapes that people shared on Wikimedia Commons. Click one to see it with its author and licence; each photo has its own.

vessels-loading-status = Loading worldwide AIS ships…
vessels-world-status = { $count } ships worldwide from Open Waters AIS • partial reception, reports up to 90 min old; closer views show every ship
vessels-custom-status = { $count } vessels • custom AIS GeoJSON • provider coverage
vessels-fallback-status = { $count } vessels • Fintraffic fallback (Finland only); global feed unavailable
vessels-fallback-source = Fintraffic (fallback)
satellites-loading-status = Loading orbits…
satellites-loaded-status = { $count } satellites • SGP4 predictions from CelesTrak elements (not telemetry)
satellites-together = Together with: { $names }
satellite-group-station = Space stations
satellite-group-navigation = Navigation (GPS, Galileo, GLONASS, BeiDou)
satellite-group-weather = Weather
satellite-group-bright = Brightest (visible to the eye)
satellite-group-train = Starlink trains just launched
aircraft-class-unknown = Aircraft (kind not reported)
aircraft-class-airliner = Airliner or business jet
aircraft-class-heavy = Heavy jet
aircraft-class-light = Light aircraft
aircraft-class-fast = High-performance jet
aircraft-class-helicopter = Helicopter
aircraft-class-glider = Glider
aircraft-class-balloon = Balloon or airship
aircraft-class-ultralight = Ultralight or hang glider
aircraft-class-drone = Drone
vessel-class-cargo = Cargo
vessel-class-tanker = Tanker
vessel-class-passenger = Passenger
vessel-class-fishing = Fishing
vessel-class-high-speed = High-speed craft
vessel-class-tug = Tug or pilot boat
vessel-class-service = Service vessel
vessel-class-military = Military or law enforcement
vessel-class-pleasure = Pleasure craft or sailing
vessel-class-other = Other
vessel-class-unknown = Not reported
legend-aircraft = Aircraft
legend-vessels = Ships (larger = longer)
legend-satellites = Satellites
traffic-key-help = Enter a TomTom key for real traffic
traffic-zoom-help = Zoom in to see traffic
traffic-loading-status = Loading live traffic…
traffic-loaded-status = Traffic updated { $minutes } min ago (green=free, yellow=slow, red=jammed)

vessels-unnamed = Unidentified vessel
vessels-hover-tooltip =
    { $name } • MMSI { $mmsi }
    { $ship_type ->
        [fishing] Fishing vessel
        [tug] Tug or pilot boat
        [military] Military or law-enforcement vessel
        [pleasure] Pleasure craft or sailing vessel
        [passenger] Passenger ship
        [cargo] Cargo ship
        [tanker] Tanker
        [high_speed] High-speed craft
        [service] Service vessel
        [other] Other vessel
       *[unknown] Vessel type not reported
    } • Destination: { $destination }
    Size: { $dimensions }  |  Draught: { $draught }
    { $latitude }°, { $longitude }° • { $course } • { $speed }
    Last AIS report { $minutes } min ago • coverage varies
satellites-hover-tooltip =
    { $name } (NORAD { $norad }) • { $group }
    Period { $period } • Altitude { $altitude } • Inclination { $inclination }
    { $model ->
        [sgp4] Predicted with SGP4 from CelesTrak elements
       *[simple] Estimated orbital position • CelesTrak
    }

update-available-label = Update to v{ $version }
update-available-tooltip = Update available: v{ $version } — click to download and install
update-downloading-label = Downloading update
update-progress-tooltip = Downloading update: { $percent }%
update-installing-label = Installing update
update-installing-tooltip = Verifying and installing update
update-restart-label = Restart to update
update-restart-tooltip = Update installed: v{ $version } — click to save your work and restart
update-retry-label = Retry update
update-releases-action = Open Releases
update-saving-label = Saving before restart

data-pane-favorites-title = Favorites
data-pane-favorites-empty = Star a source to keep it here.
data-pane-recent-title = Recent
data-pane-recent-empty = Sources you add appear here.
data-pane-star-help = Add to favorites
data-pane-unstar-help = Remove from favorites
data-pane-export-help = Export favorites as a file
data-pane-import-help = Import favorites from a file
data-pane-export-empty = Star a source first: only favorites are exported.
data-pane-export-success = Exported { $count } { $count ->
        [one] source
       *[other] sources
    } to { $path }
data-pane-import-success = Added { $count } { $count ->
        [one] source
       *[other] sources
    } to your favorites from { $path }
places-export-dialog-title = Export places as GeoJSON or GPX
places-export-success = Exported { $places } { $places ->
        [one] place
       *[other] places
    } and { $paths } { $paths ->
        [one] ruler path
       *[other] ruler paths
    } to { $path }
places-export-error = Error exporting: { $error }
places-export-empty = Nothing to export: tick a place in Places or measure a path with the ruler first.
places-export-path-name = Ruler path { $number }
places-export-shape-name = Ruler shape { $number }
menu-places-export = Export Places…
sidebar-places-title = Places
sidebar-pin-places-action = Pin
sidebar-pin-places-tooltip = Keep Places visible when switching panels
sidebar-unpin-places-tooltip = Unpin Places
sidebar-imagery-title = Base imagery

sidebar-geography-title = Borders, labels & grid
sidebar-transport-title = Transport
sidebar-weather-title = Weather
sidebar-live-objects-title = Aircraft, ships & satellites
sidebar-sky-title = Sky & lighting

menu-application-title = GlobeCraft
menu-view-title = View
menu-go-title = Go
menu-add-title = Add
menu-tools-title = Tools
menu-window-title = Window
menu-help-title = Help
menu-about-action = About GlobeCraft
menu-settings-action = Settings…
menu-sidebar-toggle = Sidebar
menu-navigation-toggle = Navigation Controls
menu-add-placemark = Placemark at Camera Center
menu-fullscreen-toggle = Fullscreen
menu-minimize-action = Minimize
menu-controls-help = Controls and keyboard shortcuts
menu-documentation-action = Documentation
menu-report-issue-action = Report an Issue…
about-version-label = Version { $version }
about-description = Explore the globe, live layers and your geographic places.
about-project-link = Project and source code

coordinates-format-label = Coordinates
coordinates-format-dd = Decimal degrees (DD)
coordinates-format-dms = Degrees, minutes, seconds (DMS)
coordinates-format-ddm = Degrees, decimal minutes (DDM)
coordinates-format-utm = UTM / UPS
coordinates-format-mgrs = MGRS
coordinates-precision-degrees = Decimal places in degrees
coordinates-precision-seconds = Decimal places in seconds
coordinates-precision-minutes = Decimal places in minutes
coordinates-precision-meters = Decimal places in meters
coordinates-precision-grid = MGRS digits per axis
coordinates-cursor-readout = Cursor: { $coordinates }
coordinates-camera-readout = Center: { $coordinates }
coordinates-copy-tooltip = { $coordinates }
    Click to copy coordinates.
coordinates-input-help = Search accepts DD, DMS, DDM, UTM/UPS and MGRS. UTM input: zone N/S easting northing. Grid precision describes display resolution, not source accuracy.

settings-units-section-title = Units and coordinates
settings-shortcuts-title = Keyboard shortcuts
settings-shortcut-change = Change…
settings-shortcuts-help = Any tool can have a shortcut: open its group menu on the ribbon and choose ⋮ › Change Keyboard Shortcut.
settings-category-general = General
settings-category-appearance = Appearance
settings-category-navigation = Navigation
settings-category-globe = Globe & graphics
settings-category-graphics = Graphics
settings-category-cache = Data & network
settings-category-network = Network
settings-category-keys = Keys
settings-keys-intro = Some sources need a free key from their provider. Keys are saved on this computer apart from the settings, readable only by you, and sent only to their own service. A key set in the environment (GLOBECRAFT_TOMTOM_KEY and so on) takes precedence.
settings-keys-keychain = Keep keys in the system keychain
settings-keys-keychain-help = Stores the service and assistant keys in the macOS Keychain or the Windows Credential Manager instead of files in the settings folder. After GlobeCraft is rebuilt or updated, the system may ask once before it reads them.
settings-keys-get-one = Get a free key
settings-keys-hint = Paste the key here
settings-keys-from-environment = Set by { $variable } in the environment.
key-enter-action = Enter Key…
key-window-title = Key for { $service }
key-window-without = Without a key
key-window-with = With a { $service } key
key-window-needed = This works only with a key from { $service }, which is free.
key-window-kept = Kept on this computer and sent only to { $service }.
key-window-use = Use Key
key-window-go-without = Use Without a Key
key-window-not-now = Not Now
key-free-street-photos = Photos from Panoramax: many in France, Belgium and the Netherlands, few elsewhere.
key-free-lightning = Lightning over the Americas, the Atlantic and the Pacific, from NOAA.
key-free-webcams = Public webcams on roads, mountains and volcanoes.
key-gain-tomtom = Live traffic on the roads.
key-gain-openaq = Newest fine dust readings from thousands of stations.
key-gain-mapillary = Many more photos, all over the world.
key-gain-eumetsat = Lightning over Europe, Africa and the Middle East too, from Meteosat. EUMETSAT gives a key and a secret: type them as key:secret.
key-gain-windy = About 70,000 more webcams worldwide.
settings-keys-built-in = GlobeCraft’s own key is in use. A key typed here takes its place.
keys-tomtom = TomTom
keys-tomtom-help = Live traffic (Layers → Traffic).
keys-mapillary = Mapillary
keys-mapillary-help = Street-level photos (Layers → Street-level photos).
keys-windy = Windy Webcams
keys-windy-help = About 70,000 more webcams worldwide (Layers → Live webcams).
keys-wsdot = WSDOT (Washington)
keys-wsdot-help = Washington State DOT cameras (Layers → Live webcams). The access code is free.
keys-ohgo = OHGO (Ohio)
keys-ohgo-help = Ohio DOT cameras (Layers → Live webcams). The key is free.
keys-tripcheck = TripCheck (Oregon)
keys-tripcheck-help = Oregon DOT cameras (Layers → Live webcams): subscribe to the free "TripCheck Data API".
keys-nsw = Live Traffic NSW
keys-nsw-help = New South Wales traffic cameras (Layers → Live webcams). The key is free.
keys-qldtraffic = QLDTraffic (Queensland)
keys-qldtraffic-help = Queensland road and flood cameras (Layers → Live webcams): ask qldtraffic@tmr.qld.gov.au for a free key.
keys-korea-its = Korea ITS
keys-korea-its-help = Korean expressway and national road cameras with live video (Layers → Live webcams). The key is free.
keys-ibi-ontario = Ontario 511
keys-ibi-alberta = 511 Alberta
keys-ibi-yukon = 511 Yukon
keys-ibi-newbrunswick = New Brunswick 511
keys-ibi-newfoundland = Newfoundland and Labrador 511
keys-ibi-georgia = Georgia 511
keys-ibi-arizona = AZ511 (Arizona)
keys-ibi-nevada = NVRoads (Nevada)
keys-ibi-utah = UDOT Traffic (Utah)
keys-ibi-wisconsin = 511 Wisconsin
keys-ibi-idaho = 511 Idaho
keys-ibi-louisiana = 511 Louisiana
keys-ibi-pennsylvania = 511PA (Pennsylvania)
keys-ibi-florida = FL511 (Florida)
keys-ibi-connecticut = CTroads (Connecticut)
keys-ibi-newengland = New England 511
keys-ibi-alaska = Alaska 511
keys-ibi-help = Road cameras of this "511" site (Layers → Live webcams). Sign up on the site, then ask for the free developer key on its API page.
keys-trafikverket = Trafikverket (Sweden)
keys-trafikverket-help = Swedish road cameras, each with the way it looks (Layers → Live webcams). Register on Trafikverket's open-data portal; the key is free and shown at once.
keys-ibi-manitoba = Manitoba 511
keys-ibi-saskatchewan = Saskatchewan Highway Hotline
keys-faa = FAA WeatherCams
keys-faa-help = FAA weather cameras with each camera's bearing and view width (Layers → Live webcams). Ask the Weather Camera Program office by email for an API token.
keys-vegvesen = Statens vegvesen DATEX II
keys-vegvesen-help = Norwegian road cameras (Layers → Live webcams). Ask datex@vegvesen.no for access, then enter it as user:password.
keys-ibi-novascotia = 511 Nova Scotia
keys-ibi-southafrica = SANRAL i-TRAFFIC (South Africa)
keys-ibi-northcarolina = DriveNC (North Carolina)
keys-ibi-alaska-help = Road cameras of Alaska 511 (Layers → Live webcams). Sign up on the site and ask for the free developer key on its API page; Alaska reviews each request before the key works.
keys-ottawa = City of Ottawa traffic cameras
keys-ottawa-help = Ottawa's city traffic cameras (Layers → Live webcams). Ask the city's traffic open-data team by email for a certificate.
keys-nps = National Park Service
keys-nps-help = National Park Service webcams (Layers → Live webcams). Get a free key on the NPS developer site.
keys-onthesnow = OnTheSnow Partner API
keys-onthesnow-help = OnTheSnow ski-resort webcams (Layers → Live webcams). Mountain News licenses Partner API keys through its sales team; ask through its contact page.
webcams-more-with-key = More services with a free key ({ $count })
webcams-more-with-key-help = Enter a key to show one.
settings-category-files = Files & shortcuts
settings-search-placeholder = Search settings…
settings-search-empty = No settings match “{ $query }”.
settings-theme-label = Theme
settings-theme-system = System
settings-theme-dark = Dark
settings-theme-light = Light
settings-reduce-motion-label = Reduce motion
settings-reduce-motion-help = Arrive at places without flying there, and stop the globe from coasting after a drag. On a Mac, Reduce Motion in System Settings does this too.
settings-high-contrast-label = High contrast
settings-high-contrast-help = Black or white surfaces, stronger text and borders in the interface.
settings-mono-icons-label = Monochrome icons
settings-mono-icons-help = Draw every icon in one colour instead of its own colours: the accent, or a colour of your own, which then takes the accent’s place everywhere.
settings-mono-icons-own-color-label = Own colour instead of the accent
settings-mono-icons-color-label = Icon colour
settings-utc-times-label = Show times in UTC
settings-utc-times-help = The timeline shows times in this computer’s time zone unless this is on.
settings-ui-font-label = Interface font
settings-map-font-label = Map label font
settings-font-system = System default
settings-fonts-loading = Finding installed fonts…
settings-cache-budgets-label = Imagery cache budgets
settings-cache-decoded-label = Decoded memory target
settings-cache-disk-label = Encoded disk target
settings-cache-restart-help = Budget changes apply after restarting. Memory eviction is best effort; frame references and other app allocations are additional. Disk counts managed imagery files, including SQLite overhead.
settings-cache-borders-label = Map data cache on disk (each set)
settings-cache-borders-usage = Borders and names: { $size }; transport, roads, places, points of interest and 3D building models: { $vector_size }. Applies at once; the tiles used longest ago are dropped first.
settings-cache-downloads = Downloaded this session: imagery for the view { $imagery } ({ $imagery_tiles } tiles), imagery loaded ahead { $ahead } ({ $ahead_tiles } tiles), borders and names { $borders } ({ $border_tiles } tiles). Read from the disk cache instead: { $disk } ({ $disk_tiles } tiles).
settings-cache-resident-label = Current decoded cache: { $size }
settings-cache-confirm = Clear downloaded map imagery? Settings and geographic documents are kept.
settings-confirm-action = Confirm
settings-cancel-action = Cancel
settings-reset-confirm = Restore all settings to defaults? Open geographic documents and the language override are kept. Cache budgets and frame synchronization take effect after restart.
settings-pan-sensitivity = Drag pan sensitivity
settings-rotation-sensitivity = Drag rotation sensitivity
settings-zoom-sensitivity = Wheel zoom sensitivity
settings-invert-scroll = Reverse wheel zoom
settings-field-of-view = Field of view
settings-startup-view-label = Startup view
settings-startup-current-action = Use Current View
settings-startup-default-action = Use Default View
settings-startup-help = The saved position, heading and camera altitude are used at the next launch.

settings-network-intro = Hosts GlobeCraft may contact. Built-in services show their request limit and user agent; layers you add and assistant providers come from your settings. Limits describe how GlobeCraft paces requests, not a guarantee from the provider.
settings-network-group-basemaps = Maps and imagery
settings-network-group-map-data = Map data
settings-network-group-search = Search
settings-network-group-live = Live layers
settings-network-group-updates = Updates
settings-network-group-user = Your data
settings-network-group-assistant = Assistant
settings-network-service-wayback = Esri Wayback release list
settings-network-service-clouds = Live Cloud Maps (Matt Eason, EUMETSAT)
settings-network-service-map-data = GlobeCraft map data
settings-network-service-updates = GlobeCraft updates
settings-network-service-webcams = Live webcams (Panomax, Foto-Webcam.eu, road and volcano cameras)
settings-network-limit-parallel = Up to { $count } requests at once
settings-network-limit-seconds = Normally one request every { $seconds } s
settings-network-limit-minutes = Normally one request every { $minutes } min
settings-network-limit-hours = Normally one request every { $hours } h
settings-network-limit-on-demand = Only when needed
settings-network-limit-once = Once per session
settings-network-limit-user-controlled = At the interval you set
settings-network-host-shared = Together with the other sources on { $host }: up to { $count } at once
settings-network-tiles-on-demand = Visible tiles only
settings-network-tiles-prefetch = Visible tiles first; nearby tiles may be prefetched
settings-network-tile-agent = Tile requests send the user agent: { $agent }
settings-network-agent = User agent: { $agent }
settings-network-agent-updater = The updater library sends its own user agent.
settings-network-user-layer-none = No user-added layer contacts a network host.
settings-network-user-layer-host = { $name }: { $host }
settings-network-user-layer-reload = { $name }: { $host } — reloads every { $minutes } min
settings-network-user-layer-help = These addresses come from the layers you added. Files on this computer are not sent anywhere.
settings-network-assistant-none = No assistant provider is configured. The assistant contacts nothing until you choose one.
settings-network-assistant-selected = { $provider }: { $host }
settings-network-assistant-invalid = { $provider }: the configured address is not a usable host
settings-network-assistant-help = The assistant uses only this provider. Prompts, the commands it proposes and its API key go there; a provider on localhost or your local network stays on your network.

settings-category-controllers = Controllers
controllers-enabled = Enable controllers
controllers-help = Explore navigation: left stick pans, right stick X rotates, triggers zoom. Return controls to neutral after closing dialogs or reconnecting.
controllers-disconnected = No selected device connected
controllers-device-name = Controller
controllers-action-none = Unbound
controllers-action-cancel = Cancel camera movement
controllers-left-x = Left stick X
controllers-left-y = Left stick Y
controllers-right-x = Right stick X
controllers-right-y = Right stick Y
controllers-left-trigger = Left trigger
controllers-right-trigger = Right trigger
controllers-pan-x = Horizontal pan
controllers-pan-y = Vertical pan
controllers-heading = Heading
controllers-zoom-out = Zoom out
controllers-zoom-in = Zoom in
controllers-reset = Reset selected device profile
controllers-listening = Listening for 10 seconds… Release, then move an axis or press the desired button.
controllers-conflicts-help = Axis assignments may be shared intentionally. Binding a button replaces its previous action only after confirmation. Button names follow the normalized device layout.
controllers-conflict = { $button } already runs “{ $action }”. Replace this binding?
controllers-replace = Replace binding
controllers-bind = Press to bind
controllers-invert = Invert
controllers-deadzone = Deadzone
controllers-sensitivity = Sensitivity
controllers-curve = Response curve
controllers-buttons = Button actions
controllers-monitor = Live normalized inputs

sky-help = The Milky Way is NASA’s diffuse map, prepared as a 4K SDR background; Stars draws point stars over it. No selectable star catalog or astronomical navigation.
sky-loading = Preparing celestial background…
sky-retry = Retry background loading
sky-short-credit = Sky: NASA SVS · Gaia DR2 (ESA/Gaia/DPAC)
sky-software-credits = Celestial transform software licenses

# Native Rust renderer terrain (no browser)
layers-terrain-toggle = Real 3D terrain (Mapterhorn)
layers-terrain-exaggeration = Vertical exaggeration
layers-terrain-help = Terrain on the globe. Zoom below 150 km altitude; elevation tiles need internet.
layers-terrain-surface = Surface: roofs and trees as measured
layers-terrain-surface-help = Where a regional model has a surface model (Netherlands, Czechia, France, the Arctic), its roofs, trees and bridges replace the bare ground. 3D buildings turn off meanwhile, so roofs are not doubled.
layers-terrain-seafloor = Seafloor: the sea's depths as relief
layers-terrain-seafloor-help = The ocean floor and lake beds (Open Waters, not for navigation) and land below sea level, under the water's colour. The CPU draws the relief meanwhile.
data-sources-building-models = National 3D building models, drawn in place of the blocks where they have buildings:
buildings-model-3dbag = Netherlands: 3D BAG (LoD2.2)
buildings-model-basemap-de = Germany: basemap.de LoD2
buildings-model-swisstopo = Switzerland: swissBUILDINGS3D
buildings-model-estonia = Estonia: Maa- ja Ruumiamet LoD2
buildings-model-plateau = Japan: PLATEAU (LoD2, else LoD1)
buildings-model-photos = Photographed walls and roofs
buildings-model-photos-help = Where a model has its own photographs: Japan's larger cities. Downloads more.
data-sources-regional-terrain = Regional LiDAR terrain, laid over the relief where it has heights
terrain-regional-ahn = Netherlands 0.5 m terrain (AHN4)
terrain-regional-gugik = Poland 1 m terrain (GUGiK NMT)
terrain-regional-cuzk = Czechia 2 m terrain (ČÚZK DMR 5G)
terrain-regional-south-tyrol = South Tyrol 0.5 m terrain
terrain-regional-emilia-romagna = Emilia-Romagna 0.5 m terrain (DTM RER 2023–24)
terrain-regional-queensland = Queensland 1 m terrain (QldDem)
terrain-regional-usgs-3dep = USA terrain (USGS 3DEP, up to 1 m)
terrain-regional-ign-france = France 1 m terrain (IGN RGE ALTI)
terrain-regional-arcticdem = Arctic 2 m terrain (ArcticDEM)
terrain-regional-arcticdem-alaska = Alaska 2 m surface (ArcticDEM)
terrain-regional-rema = Antarctic 2 m terrain (REMA)
terrain-regional-hrdem = Canada 1–2 m terrain (NRCan HRDEM)
terrain-regional-linz = New Zealand 1 m terrain (LINZ)
terrain-regional-emilia-romagna-2022 = Emilia-Romagna 0.5 m terrain (DTM RER 2022)
terrain-regional-emilia-romagna-2026 = Emilia-Romagna 0.5 m terrain (DTM RER 2025–26)
terrain-regional-bologna = Bologna 0.5 m terrain (2023)
terrain-seafloor = Seafloor (Open Waters)

# GlobeCraft 0.3 interface
ribbon-tab-explore = Explore
ribbon-tab-map = Map
ribbon-group-imagery = Imagery
ribbon-group-borders-names = Borders & Names
ribbon-group-reference = Reference
ribbon-group-tracking = Tracking
ribbon-group-earth = Earth
ribbon-group-ocean = Ocean
ribbon-group-hazards = Hazards
ribbon-group-transport-cities = Transport & Cities
ribbon-source-earthquakes = Earthquakes
ribbon-source-fires = Active Fires
ribbon-source-gdacs = Disaster Alerts
ribbon-my-layers = My Layers
ribbon-my-layers-empty = Layers you add from the web or a file appear here.
ribbon-group-sky = Sky & Light
ribbon-help-menu = Help, shortcuts and about
ribbon-settings-button = Settings (⌘, or Ctrl+,)
ribbon-tab-live = Live
ribbon-tab-space = Space
ribbon-next-sun-eclipse = Next Solar Eclipse
ribbon-next-moon-eclipse = Next Lunar Eclipse
ribbon-small-worlds = Small Worlds
ribbon-source-sea-ice = Sea Ice
ribbon-tab-view = View
ribbon-tab-help = Help
layers-globe-title = Terrain & grid
cmd-camera-fly-to = Fly To
cmd-camera-fly-to-help = Fly the camera to a latitude and longitude, optionally at an altitude and heading.
cmd-camera-set = Go To XY
cmd-camera-set-help = Move the camera instantly; parameters left out keep their current value.
cmd-search-place = Find Place
cmd-search-place-help = Search for a place, an address or coordinates (OpenStreetMap Nominatim) and fly to the best result.
cmd-camera-zoom-in = Zoom In
cmd-camera-zoom-in-help = Move the camera closer to the surface.
cmd-camera-zoom-out = Zoom Out
cmd-camera-zoom-out-help = Move the camera away from the surface.
cmd-camera-reset-north = North Up
cmd-camera-reset-north-help = Turn the view so north points up (N).
cmd-camera-tilt = Tilt
cmd-camera-field-of-view = Field of View
cmd-camera-field-of-view-help = How much the view takes in from top to bottom: wide shows more around the point you look at, narrow brings it closer like a telephoto lens. 45° as it comes.
cmd-camera-look-around = Look Around
cmd-camera-look-around-help = Turn the view about the camera, as you turn your head: the camera stays where it is and looks elsewhere (Ctrl+drag, ⌘+drag on a Mac; the button makes every drag look around until pressed again). Past the horizon the view rises to the sky, up to near the zenith; lowered, it comes back down to the ground.
cmd-camera-tilt-help = Lean the view toward the horizon, or back (Shift+scroll, Shift+drag or right-drag up and down, Shift+Up/Down). Close to the ground the camera backs off as far as the tilt needs.
cmd-camera-walk = Walk
cmd-camera-walk-help = Walk through a model of the streets at a person’s height, where there is no photo: the 3D buildings on the aerial picture. Drag to look around; click the ground, scroll or press the arrow keys or W, A, S, D to walk (Shift: faster); Escape leaves.
cmd-camera-fly = Flight Simulator
cmd-camera-fly-help = Fly a light aeroplane or a jet over the relief, from where the view is or from a runway: arrow keys or a controller’s left stick to steer, Page Up and Page Down for power; Escape leaves.
cmd-camera-follow = Follow
cmd-camera-follow-help = Ride with the selected plane, ship or satellite, turning with it; drag the globe or press Escape to leave.
cmd-camera-top-down = Top-Down View
cmd-camera-top-down-help = Look straight down again (U).
cmd-camera-global-view = Global View
cmd-camera-global-view-help = Fly out until the whole globe is in view.
cmd-camera-auto-rotate = Auto-Rotate
cmd-camera-auto-rotate-help = Slowly spin the globe.
cmd-places-add-center = Placemark
cmd-places-add-center-help = Add a placemark at the centre of the view and edit its name.
cmd-places-add = Add Placemark At
cmd-places-add-help = Add a placemark at a latitude and longitude.
cmd-places-add-folder = New Folder
cmd-places-add-folder-help = Add a folder to My Places.
cmd-places-fly-to = Fly To Place
cmd-places-fly-to-help = Fly to a placemark by its name.
cmd-places-remove = Remove Place
cmd-places-remove-help = Remove a placemark or folder by its name, or the selected one; on the globe, drag a placemark into the bin.
cmd-places-google-earth = Google Earth’s Places
cmd-places-google-earth-help = Opens a copy of the places Google Earth Pro keeps on this computer in My Places, and tells what could not be taken over. Google Earth’s own file is not changed.
cmd-places-open = Open KML
cmd-places-open-help = Open a KML or KMZ file into My Places.
cmd-places-save = Save
cmd-places-save-help = Save My Places to the current KML file.
cmd-places-save-as = Save As
cmd-places-save-as-help = Save My Places to a new KML or KMZ file.
cmd-places-export = Export Places
cmd-places-export-help = Write the places shown (ticked) and the ruler's paths to a GeoJSON or GPX file, for hiking apps, GPS devices and other map programs. My Places stays in its KML file.
cmd-places-clear = Clear All
cmd-places-clear-help = Remove every place and forget the open KML files (the files are kept).
cmd-places-add-path = Save as Path
cmd-places-add-path-help = Keep the ruler's line in Places as a path, with its length, and clear the ruler.
cmd-places-add-polygon = Save as Polygon
cmd-places-add-polygon-help = Keep the ruler's shape in Places as a filled polygon, with its area, and clear the ruler.
cmd-places-add-overlay = Picture on the Ground…
cmd-places-add-overlay-help = Lay a picture (PNG, JPEG or WebP) over the ground at the centre of the view; select it to move, scale or turn it on the globe.
cmd-places-transform-overlay = Move, Scale or Turn Picture
cmd-places-transform-overlay-help = Move a picture on the ground, make it larger or smaller keeping its shape, or turn it; on the globe, drag a selected picture, its corners or its round handle.
cmd-places-add-model = 3D Model…
cmd-places-add-model-help = Stand a 3D model (COLLADA, binary glTF, or a KMZ file with one) on the ground at the centre of the view; select it in Places to turn, scale or raise it.
cmd-places-transform-model = Move, Turn, Scale or Raise 3D Model
cmd-places-transform-model-help = Change where a 3D model stands, which way it looks, its size and its height.
cmd-places-add-addresses = Address Table…
cmd-places-add-addresses-help = Make the rows of a table (CSV) places by looking up their addresses at OpenStreetMap, one a second.
cmd-places-photo = Show the Photo
cmd-places-photo-help = Show a photo standing in the landscape, from a KML file, in the photo viewer.
cmd-places-add-link = Network Link…
cmd-places-add-link-help = Add a folder whose places are loaded from a KML or KMZ web address or file, again every so many seconds if you like.
cmd-places-refresh-link = Refresh
cmd-places-refresh-link-help = Load the selected network link again now.
cmd-ruler-line-of-sight = Line of Sight
cmd-ruler-line-of-sight-help = Show along the ruler's first line what an eye 2 m over its first point sees (green) and what the ground and buildings hide (red).
cmd-places-viewshed = Viewshed
cmd-places-viewshed-help = Tint what an eye 2 m over the selected placemark sees (green) and what it does not (red), 20 km around.
sight-viewshed-status = Viewshed: { $share } % of the ground within { $radius } km is seen.
sight-viewshed-refining-status = Viewshed: { $share } % of the ground within { $radius } km seen so far, refining as the heights arrive…
cmd-places-edit-points = Edit Path Points
cmd-places-edit-points-help = Move, add or remove the selected path's or polygon's points with the ruler, or drag a picture on the ground's corners; the place follows each change.
cmd-places-style = Place Style
cmd-places-style-help = Set a placemark's icon, colours and size, a path's line colour and width, a polygon's fill colour and a picture on the ground's opacity.
cmd-places-move = Move Placemark
cmd-places-move-help = Move a placemark to a new place; on the globe, drag its dot.
cmd-ruler-enable = Ruler
cmd-ruler-enable-help = Measure geodesic distances: click the globe to add points, Alt-click to start a new path.
cmd-ruler-add-point = Add Ruler Point
cmd-ruler-add-point-help = Add a measuring point at a latitude and longitude.
cmd-ruler-clear = Clear Ruler
cmd-ruler-clear-help = Remove every measuring point.
cmd-ruler-close-shape = Close Shape
cmd-ruler-close-shape-help = Join each ruler path of three points or more back to its first point and measure the area it encloses.
cmd-ruler-profile = Elevation Profile
cmd-ruler-profile-help = The ground's height along the ruler: lowest and highest point, climbing, descending and the heights along the way.
cmd-ruler-volume = Volume
cmd-ruler-volume-help = How much earth stands over or lies under a surface in the ruler’s closed shape: to dig away and to fill.
cmd-ruler-unit = Ruler Unit
cmd-ruler-unit-help = Choose the unit measurements are shown in.
cmd-ruler-edit-points = Edit Points
cmd-ruler-edit-points-help = Type exact coordinates for ruler points.
cmd-edit-undo = Undo
cmd-edit-undo-help = Undo the last ruler edit, deleted place or placemark moved on the globe.
cmd-edit-redo = Redo
cmd-edit-redo-help = Redo the last undone ruler edit, deletion or move.
cmd-file-screenshot = Screenshot
cmd-file-screenshot-help = Save the globe without the interface in the screenshot folder, losslessly: as WebP (with ffmpeg, about 40 % smaller) or else as PNG.
cmd-view-copy-link = Copy View Link
cmd-view-copy-link-help = Copy a globecraft:// link to this view (place, height, angle, basemap, layers and web data). Paste it into the search box, or send it to someone, to open the same view.
cmd-view-google-maps = Open in Google Maps
cmd-view-google-maps-help = Opens Google’s Street View of this place in the browser.
cmd-view-open-link = Open View Link
cmd-view-open-link-help = Open a globecraft:// view link: its place, height and angle, basemap, layers and web data.
view-link-copied-status = View link copied.
view-link-opened-status = View link opened.
cmd-file-poster = Poster…
cmd-file-poster-help = Save the view as a poster with a title, the place and date, a north arrow, the legend, the scale and the credits, as a PNG or an A3 PDF in the screenshots folder, at the screen's size or rendered at two or four times it.
cmd-file-screenshot-quality = Screenshot Quality
cmd-file-screenshot-quality-help = Choose the screenshot quality: Normal (screen size, once every tile has loaded), Plus (twice the size, one zoom level deeper), Pro (four times the size, two levels deeper) or Pro Max (eight times the size, three levels deeper).
screenshot-quality-normal = Normal
screenshot-quality-plus = Plus
screenshot-quality-pro = Pro
screenshot-quality-pro-max = Pro Max
cmd-file-cancel-screenshot = Cancel Screenshot
cmd-file-cancel-screenshot-help = Stop the screenshot being made; nothing is saved.
screenshot-cancelled-status = Screenshot cancelled.
screenshot-none-running-error = No screenshot is being made.
screenshot-rendering-status = Making the { $quality } screenshot: { $percent } %, { $tiles } tiles to load…
cmd-ui-offline = Offline Regions
cmd-ui-offline-help = Download the open satellite imagery and the terrain of a place, to look at it without a network.
cmd-offline-save = Save Offline Region
cmd-offline-save-help = Download the open satellite imagery, the terrain and the map (borders, names, roads, places, 3D buildings) round the view and keep them on this computer.
cmd-offline-list = List Offline Regions
cmd-offline-list-help = The regions kept on this computer, with their place, size and state.
cmd-offline-show = Show Offline Region
cmd-offline-show-help = Fly to an offline region with the imagery it holds.
cmd-offline-stop = Stop Offline Download
cmd-offline-stop-help = Stop downloading an offline region; what it has stays.
cmd-offline-resume = Resume Offline Download
cmd-offline-resume-help = Download the tiles an offline region still lacks.
cmd-offline-remove = Remove Offline Region
cmd-offline-remove-help = Delete an offline region and its tiles from this computer.
cmd-ui-add-data = Data Sources
cmd-ui-add-data-help = Every source GlobeCraft can show, each with a switch, and the keys of those that need one; in advanced use, a web map or points and lines of your own.
cmd-data-add = Add Data Layer
cmd-data-add-help = Add a library source, a web map or a GeoJSON, GPX, Shapefile, GeoPackage or CSV feed as a layer.
cmd-data-atlas = Search ArcGIS Living Atlas
cmd-data-atlas-help = Find map and image services in Esri's Living Atlas of the World and add them as layers; no account needed.
cmd-data-services = Search Open Services
cmd-data-services-help = Look into a WMS, WMTS, ArcGIS server, OGC API, STAC catalogue or CKAN data portal by its address and add what it has as layers.
cmd-data-search = Search Data Library
cmd-data-search-help = Find sources in the Data Sources library by name, description or category.
cmd-data-show = Show User Layer
cmd-data-show-help = Show or hide a layer you added.
cmd-data-source = Show Library Source
cmd-data-source-help = Show or hide a source of the data library; the first time adds its layer.
cmd-data-buildings = Use 3D Building Model
cmd-data-buildings-help = Use or leave out a national 3D building model, drawn by the Buildings layer in place of the extruded footprints where it has buildings (all are used at first).
cmd-data-building-photos = Use the 3D Models' Own Photographs
cmd-data-building-photos-help = Show the walls and roofs of the 3D building models as their own photographs show them, where they have them (Japan's PLATEAU).
cmd-data-terrain = Use Regional Terrain
cmd-data-terrain-help = Use or leave out a national LiDAR terrain model, laid over the relief where it has heights (all are used at first).
cmd-data-opacity = User Layer Opacity
cmd-data-opacity-help = Set how opaque a layer you added is.
cmd-data-move = Move User Layer
cmd-data-move-help = Draw a layer you added over or under its neighbour.
cmd-data-zoom-to = Zoom To User Layer
cmd-data-zoom-to-help = Fly to the area a feature layer covers.
cmd-data-remove = Remove User Layer
cmd-data-remove-help = Remove a layer you added.
cmd-info-here = What's Here
cmd-info-here-help = Coordinates in every format, ground height, country, state, municipality, nearest place, time and sun at a point.
cmd-ui-here = Show What's Here
cmd-ui-here-help = Opens a card with everything known about a point. Right-click the globe, or press and hold on it.
cmd-layer-basemap = Basemap
cmd-layer-basemap-help = Choose the imagery draped on the globe.
cmd-layer-wayback-release = Imagery Date
cmd-layer-wayback-release-help = Pick an Esri World Imagery Wayback release by date.
cmd-layer-wayback-compare = Compare Dates
cmd-layer-wayback-compare-help = Swipe between two Wayback imagery dates on either side of a draggable split; set either date, or swap them.
cmd-layer-lidar-view = LiDAR View
cmd-layer-lidar-view-help = Swipe between the view and the ground without imagery as LiDAR surveys show it: coloured by height round what is looked at and lit by a steep hillshade (or the shading alone), with the Point clouds layer's points over it in the same colours; optionally the ground points only. Turns 3D Terrain on.
wayback-compare-label = Compare with
wayback-compare-tooltip = Swipe between two imagery dates
wayback-compare-swap-tooltip = Click to swap the two dates; drag to move the split
cmd-layer-show = Show Layer
cmd-layer-show-help = Show, hide or toggle a map layer.
cmd-layer-wind-height = Wind Height
cmd-layer-wind-height-help = The height of the wind shown: near the ground, or up to the jet stream some 10 km up. The colours stretch with it, since the wind aloft is faster.
wind-height-10m = 10 m above the ground
wind-height-100m = 100 m above the ground
wind-height-850hpa = About 1.5 km up (850 hPa)
wind-height-700hpa = About 3 km up (700 hPa)
wind-height-500hpa = About 5.5 km up (500 hPa)
wind-height-250hpa = Jet stream, about 10.5 km up (250 hPa)
cmd-layer-cloud-resolution = Cloud Detail
cmd-layer-cloud-resolution-help = How fine a cloud map is kept: finer shows more detail close in, coarser loads and plays faster on the timeline.
cloud-resolution-option = { $pixels } × { $height }
cmd-layer-opacity = Layer Opacity
cmd-layer-opacity-help = Set how opaque the clouds, radar, aurora, time zones or traffic layer is (0 to 1).
cmd-layer-solo = Show Layer Alone
cmd-layer-solo-help = Show only one layer of the map's content (Alt-click it in the Layers pane); the same again, or without a layer, shows what was visible before.
layers-opacity-label = Opacity
layers-solo-note = Only { $layer } is shown.
layers-solo-show-all = Show all again
cmd-layer-terrain-exaggeration = Exaggeration
cmd-layer-terrain-exaggeration-help = Set the vertical exaggeration of 3D terrain.
cmd-layer-flat-live-objects = Aircraft and Satellites on the Ground
cmd-layer-flat-live-objects-help = Draw aircraft and satellites flat on the ground below them instead of at their real height.
cmd-layer-surface = Terrain Surface (Roofs and Trees)
cmd-layer-surface-help = Show the regional terrain models' measured surface, with roofs, trees and bridges, instead of the bare ground where they have one (Netherlands, Czechia, France, the Arctic). The 3D buildings are turned off with it.
cmd-layer-seafloor = Seafloor
cmd-layer-seafloor-help = Show the sea's depths and land below sea level (the Dead Sea, polders) as relief under the water's colour, from Open Waters' bathymetry.
cmd-layer-state-altitude = States Visible Below
cmd-layer-state-altitude-help = Set the camera altitude below which state and province borders are drawn.
cmd-world-earth-model = Earth Model
cmd-world-earth-model-help = Choose the WGS 84 ellipsoid or a perfect sphere for geometry and distances.
cmd-world-body = World
cmd-world-body-help = Show the Earth, the Moon, Mars, another planet or moon, or a custom planet.
cmd-ui-explorer = Explorer
cmd-ui-explorer-help = Open the Explorer: place details, photos, narrated tours and planets.
cmd-ui-pane-layers = Layers Pane
cmd-ui-pane-layers-help = Show the Layers pane.
cmd-ui-pane-places = Places Pane
cmd-ui-pane-places-help = Show My Places.
cmd-ui-pane-data = Data Pane
cmd-ui-pane-data-help = Show your favorite and recent sources, the data library and your layers.
cmd-ui-pane-assistant = AI Assistant
cmd-ui-pane-assistant-help = Ask questions about the globe or tell GlobeCraft what to do, with a model of your choice.
cmd-assistant-stop = Stop the AI Assistant
cmd-assistant-stop-help = End the assistant's current request; actions it hasn't run yet are skipped and a late reply is ignored.
cmd-assistant-resume = Resume Conversation
cmd-assistant-resume-help = Go on with a conversation kept on this computer.
cmd-assistant-forget = Delete Conversation
cmd-assistant-forget-help = Delete a conversation kept on this computer, or all of them.
cmd-info-data = Data in View
cmd-info-data-help = What the shown layers hold in the view: aircraft, ships, satellites, storms and the points of data layers.
cmd-ui-pane-measure = Measure Pane
cmd-ui-pane-measure-help = Show the ruler's measurements, units and history.
cmd-ui-pane-tour = Tour
cmd-ui-pane-tour-help = Show the Tour panel: record a tour, play, stop and resume it, and edit its stops.
pane-tour-title = Tour
tour-pane-choose = Tour
tour-pane-delete = Delete Tour
tour-pane-delete-help = Remove this tour from Places (Edit › Undo brings it back).
tour-pane-none = No tour yet: press New Tour, then Record Tour (each view you stop at becomes a stop) or Add Stop.
tour-pane-recording = Recording: stop the view a moment to keep it as a stop.
tour-pane-edit = Edit in Tour Panel
cmd-ui-left-pane = Side Pane
cmd-ui-left-pane-help = Show or hide the side pane (its tabs stay).
cmd-ui-pane-side = Side Pane Position
cmd-ui-pane-side-help = Put the side pane on the left or the right of the globe.
cmd-ui-pane-move-tab = Move Pane Tab
cmd-ui-pane-move-tab-help = Move a tab of the side pane to another position.
pane-side-left = Dock on the left
pane-side-right = Dock on the right
pane-side-switch-tooltip = Move the pane to the other side of the globe
pane-flight-title = Flight
pane-photo-title = Photo
photo-loading = Loading the photo…
photo-error = The photo did not load: { $error }
photo-author = By { $author }
photo-licence = { $licence }, on { $source }
photo-taken = Taken on { $date }
photo-open-page = Open on { $source }
photo-open-large = Open large
photo-look-around = Look around (360°)
photo-large-title = Photo on { $source }
photo-look-around-help = Drag to look around, scroll to zoom, click the street to walk on.
street-view-here = Street View Here
street-figure-tooltip = Drag it onto the map to stand in the street there. A click shows or hides the photos’ places.
street-looking = Looking for street-level photos…
walk-here = Walk Here
walk-help = A model of the streets, not a photo. Drag to look around, click or use the arrow keys to walk.
walk-leave = Leave
walk-status = No street-level photos near this place: you walk through the 3D buildings on the aerial picture.
photo-dates-help = Photos of this spot on other days
photo-zoom-help = Scroll to zoom, drag to move.
photo-flat-help = Scroll to zoom, drag to move, click the street to walk on.
photo-save-view = What I look at
photo-save-whole = The whole photo
photo-saved = Saved: { $file }
photo-save-error = The photo was not saved: { $error }
photo-link-copied = The link to the photo is copied.
photo-kept = Kept as the place “{ $name }”.
photo-kept-name = Photo, { $street }
photo-save-own = My own photo
photo-compare-help = Drag the line: { $left } on the left, { $right } on the right.
photo-compare-none = There are no photos of this spot from another day.
photo-drive-slower = Slower
photo-drive-faster = Faster
photo-drive-stop = Stop driving along
photo-drive-end = There are no more photos this way.
photo-drive-line = Along the ruler’s line
photo-drive-no-line = Draw a line with the ruler first (two points or more).
photo-measure-first = Click the first point: on the street or on a building.
photo-measure-second = Click the second point. Straight over the first one it is a height.
photo-measure-height = { $metres } high (± { $within })
photo-measure-length = { $metres } (± { $within })
photo-measure-unknown = Nothing is known there: only the street and buildings on the map can be measured.
photo-headset-starting = Starting the headset…
photo-headset-shown = The headset shows the photo.
photo-headset-no-software = No headset software was found on this computer. Install what came with your headset, such as SteamVR, the Meta app or WiVRn. There is none for Macs.
photo-headset-missing = No headset is connected. Start its software, connect the headset and try again.
photo-headset-failed = The headset could not show the photo: { $error }
photo-filter-round = Only 360° photos
photo-filter-since = Since
photo-filter-any = any year
photo-look-none = No photo shows this place.
own-photos-title = My own photos
own-photos-none = No photos yet. Pictures with a GPS place appear where they were taken, others in the middle of the map.
own-photos-add = Add photos…
own-photos-added = { $count ->
        [one] 1 photo is on the map.
       *[other] { $count } photos are on the map.
    }
own-photos-placed = { $count ->
        [one] 1 of them does not say where it was taken: it stands in the middle of the map.
       *[other] { $count } of them do not say where they were taken: they stand in the middle of the map.
    }
own-photos-refused = Not added: { $file } ({ $error })
own-photos-show = Show
own-photos-here = Put it in the middle of the map, looking the way the map is turned
own-photos-by-hand = placed by hand
own-photos-sent = Sent to Panoramax
own-photos-panoramax = Send to Panoramax
own-photos-panoramax-help = Panoramax is the free street photo collection of the OpenStreetMap community. Its server in France blurs faces and number plates, which takes some hours. Everybody can see and use the photos afterwards.
own-photos-connect = Connect an account…
own-photos-allow = Open the page to allow it
own-photos-allow-help = Sign in there with your Panoramax or OpenStreetMap account, then come back.
own-photos-check = I have allowed it
own-photos-connected = Connected as { $name }
own-photos-disconnect = Disconnect
own-photos-agree = I took these photos, and publish them for everybody under { $licence }.
own-photos-send = { $count ->
        [one] Send 1 photo
       *[other] Send { $count } photos
    }
own-photos-sending = { $done } of { $all } sent…
own-photos-done = Done: { $done } of { $all } sent.
own-photos-set-name = GlobeCraft, { $date }
pane-webcam-title = Webcam
webcam-loading = Loading the picture…
webcam-error = The picture did not load: { $error }
webcam-credit = { $credit }, via { $source }
webcam-loaded-ago = Picture loaded { $minutes } min ago
webcam-view = View { $view } of { $views }
webcam-previous-view = Previous view
webcam-next-view = Next view
webcam-reload = Reload
webcam-open-page = Open the camera’s page
webcam-open-large = Open large
webcam-look-along = Look along the panorama
webcam-large-title = { $name }
webcam-panorama-help = Drag to look along, scroll to zoom.
webcam-direction = Looks { $bearing }°, { $width }° wide
webcam-direction-only = Looks { $bearing }°
webcam-panorama = 360° panorama
webcam-watch-live = Open in browser
webcam-watch-live-help = Opens the camera's live stream in your browser (Safari plays it directly).
webcam-video-play = ▶ Play live video
webcam-video-stop = ■ Stop video
webcam-video-starting = Starting the live video…
webcam-video-live = Live video
webcam-video-error = The video stopped: { $error }
webcam-timeline-play = Play the day's pictures (the next ones are fetched ahead)
webcam-timeline-pause = Pause
webcam-timeline-kept = { $kept }/{ $frames } loaded
webcam-timeline-kept-help = Pictures fetched ahead around the one shown, so moving through time shows them at once.
webcam-timelapse = Timelapse at Windy:
webcam-timelapse-help = Opens Windy's own timelapse player in the browser (its free tier lets apps open or embed the player, not take its pictures).
webcam-timelapse-day = Day
webcam-timelapse-month = Month
webcam-timelapse-year = Year
webcam-timelapse-lifetime = All
webcam-archive-days = Past pictures: open it large and go back day by day.
webcam-archive-recent = Recent pictures: open it large for the timeline.
webcam-maximize = Fill the window
webcam-restore = Smaller
webcam-look-around = 3D
webcam-look-around-help = Look around inside the panorama in perspective, as if standing at the camera.
webcam-today = Today
webcam-days-ago = { $days ->
    [one] Yesterday
   *[other] { $days } days ago
}
webcam-earlier-day = The day before
webcam-later-day = The day after
webcam-now = Now
webcam-archive-loading = Loading the past pictures…
webcam-archive-error = The past pictures did not load: { $error }
webcam-archive-empty = No pictures kept for this day.
webcams-source-error-short = error: { $error }
cmd-webcam-source = Show a Webcam Service
cmd-webcam-source-help = Shows or hides one webcam service's cameras (Lithuania and Roundshot start hidden; Windy needs a key).
legend-webcams = Webcams
legend-webcams-panorama = Panorama (ring: 360°)
legend-webcams-road = Road
legend-webcams-volcano = Volcano
legend-webcams-river = River gauge
legend-webcams-other = Other (weather services, Windy, Open Data Hub)
legend-webcams-group = Cameras close together (click to come closer)
webcams-status = { $count } cameras from { $sources } services
webcams-group-hover = { $count } cameras
webcams-beside = { $count } more { $count ->
    [one] camera
   *[other] cameras
} in this place:
webcams-source-error = { $source }: { $error }
webcams-loading-status = Reading the camera lists…
pane-satellite-title = Satellite
pane-ship-title = Ship
pane-airport-title = Airport
airport-board-arrivals = Arriving
airport-board-departures = Leaving
airport-board-arrival = { $callsign } from { $code } { $place } · { $distance } out, { $height }
airport-board-departure = { $callsign } to { $code } { $place } · { $distance } out, { $height }
airport-board-on-ground = on the ground
airport-board-none = None in the live flights.
airport-board-loading = Asking where the planes nearby fly…
airport-board-no-flights = Turn on Flights to see the planes coming and going.
airport-board-error = The board did not load: { $error }
airport-board-source = Planes within 250 km below 25,000 ft, routes from ADSB.lol (ODbL). Click one to pick it.
cmd-ui-navigation-controls = Navigator
cmd-ui-navigation-controls-help = Show or hide the on-globe compass and zoom controls.
ribbon-group-time = Time
cmd-ui-timeline = Timeline
cmd-ui-timeline-help = Show the timeline: the app's date and time, steps, play, and the window of past events.
cmd-time-set = Set Time
cmd-time-set-help = Show the globe at a date and time, or back at the real time (now): sunlight, stars, daily imagery, Wayback and timed points follow.
cmd-time-step = Step Time
cmd-time-step-help = Move the app's time by some hours, forward or back.
cmd-time-play = Play Time
cmd-time-play-help = Run the app's time at a speed, such as an hour per second.
cmd-time-pause = Pause Time
cmd-time-pause-help = Hold the app's time where it is.
cmd-time-speed = Time Speed
cmd-time-speed-help = How fast the time runs when it plays, such as an hour per second.
cmd-time-loop = Loop
cmd-time-loop-help = While playing, go round between two moments; the clouds of the moments in it load ahead.
timeline-loop-help = Loop: play round between the two handles under the track
timeline-loop-track-help = Drag the handles to set where the loop begins and ends
live-clouds-loop-loaded = Clouds for the loop: { $loaded } of { $total } loaded (2048 × 1024)
cmd-time-range = Timeline Span
cmd-time-range-help = How much time the timeline's track spans: a day, a week, a month, a year or ten years.
cmd-time-window = Event Window
cmd-time-window-help = Show timed points (earthquakes…) only from the hours before the app's time.
timeline-live = Live
timeline-now-action = Now
timeline-now-help = Back to the real time
timeline-speed-label = Speed
timeline-speed-minute = 1 min/s
timeline-speed-hour = 1 h/s
timeline-speed-six-hours = 6 h/s
timeline-speed-day = 1 day/s
timeline-step-back-help = One step back (a tick of the track)
timeline-step-forward-help = One step forward (a tick of the track)
timeline-settings-help = Time settings: back to now, speed, window of events, span
timeline-range-day = 1 day
timeline-range-week = 1 week
timeline-range-month = 1 month
timeline-range-year = 1 year
timeline-range-decade = 10 years
timeline-track-help = Drag the round handle to set the time and the square one to set the window of events. Ticks: Wayback releases (with Wayback imagery) and night-light editions; the band: clouds kept for past times.
timeline-window-label = Events
timeline-window-all = All
timeline-window-hour = Last hour
timeline-window-day = Last day
timeline-window-week = Last 7 days
timeline-window-month = Last 30 days
cmd-ui-tile-diagnostics = Tile Diagnostics
cmd-ui-tile-diagnostics-help = Show the imagery tiles in view by state, the download queues per source and the download rates.
diagnostics-tiles-line = Tiles in view: { $total } (ready { $ready }, loading { $loading }, missing { $missing }, failed { $failed })
diagnostics-downloads-line = Downloads running: { $count }
diagnostics-source-line = { $source }: { $queued } queued, { $downloading } downloading
diagnostics-source-paused-line = { $source }: { $queued } queued, { $downloading } downloading, paused by the server
diagnostics-rates-line = View { $view } · ahead { $ahead } · borders { $borders }
cmd-ui-navigator-style = Navigator Style
cmd-ui-navigator-style-help = Choose the navigator with the mini globe or the classic ring, move pad and zoom slider.
cmd-ui-ribbon = Collapse Ribbon
cmd-ui-ribbon-help = Collapse or expand the ribbon (Ctrl+F1).
cmd-ui-ribbon-compact = Compact Ribbon
cmd-ui-ribbon-compact-help = Show the ribbon as one row of small buttons, without group titles, to leave more room for the globe.
cmd-ui-ribbon-pin = Pin to Toolbar
cmd-ui-ribbon-pin-help = Show a tool of a ribbon group on the ribbon, or keep it in the group's menu only.
cmd-ui-quick-tools-pin = Pin to Quick Access
cmd-ui-quick-tools-pin-help = Add a tool to the quick-access buttons beside the place search, or remove it.
cmd-ui-shortcut-edit = Change Keyboard Shortcut…
cmd-ui-shortcut-edit-help = Choose the keys that run a tool.
cmd-ui-shortcut-set = Set Keyboard Shortcut
cmd-ui-shortcut-set-help = Set the keys that run a tool, remove its shortcut or restore the default.
cmd-ui-ribbon-reset-tools = Reset Ribbon Tools
cmd-ui-ribbon-reset-tools-help = Put the ribbon's tools, the quick-access buttons and the keyboard shortcuts back as they were at installation.
ribbon-tool-more = More for this tool
ribbon-group-more = More in { $group }
shortcut-dialog-title = Keyboard Shortcut
shortcut-dialog-prompt = Press the keys for “{ $tool }”.
shortcut-dialog-current = Current shortcut: { $keys }
shortcut-dialog-none = none
shortcut-dialog-clear = No Shortcut
shortcut-dialog-default = Restore Default
shortcut-dialog-cancel = Cancel
shortcut-dialog-modifier = Use Ctrl, Alt or ⌘ with a letter or digit; function keys work alone.
shortcut-taken = { $keys } now runs “{ $tool }”; “{ $previous }” no longer has a shortcut.
cmd-search-clear = Clear Search Results
cmd-search-clear-help = Remove the last search's results from Places and empty the search box.
cmd-ui-focus-next = Next Region
cmd-ui-focus-next-help = Move the keyboard focus to the next part of the window: the ribbon, the left pane, the right pane, the globe. Tab and the arrow keys then move between its controls; Enter or Space presses one.
cmd-ui-focus-previous = Previous Region
cmd-ui-focus-previous-help = Move the keyboard focus to the previous part of the window.
exaggeration-needs-terrain = Turn 3D Terrain on to change it.
cmd-ui-theme = Theme
cmd-ui-theme-help = Follow the system, or use the dark or light theme.
cmd-ui-fullscreen = Full Screen
cmd-ui-fullscreen-help = Enter or leave full screen.
cmd-ui-minimize = Minimize
cmd-ui-minimize-help = Minimize the window.
cmd-ui-command-search = Command Search
cmd-ui-command-search-help = Find and run any command by name.
cmd-ui-settings = Settings
cmd-ui-settings-help = Open the settings window.
cmd-settings-units = Units
cmd-settings-units-help = Show distances and altitudes in metric or imperial units, or follow the system.
cmd-settings-experience = Experience Level
cmd-settings-experience-help = Basic shows the everyday tools; Advanced adds the Earth models, other worlds and the forms for web services and feature URLs.
settings-experience-label = Experience level
settings-experience-basic = Basic
settings-experience-advanced = Advanced
cmd-settings-coordinate-format = Coordinates
cmd-settings-coordinate-format-help = Choose how coordinates are shown.
cmd-settings-language = Language
cmd-settings-language-help = Choose the interface language.
cmd-ui-shortcuts = Shortcuts
cmd-ui-shortcuts-help = Show the mouse and keyboard controls.
cmd-help-documentation = Documentation
cmd-help-documentation-help = Open the GlobeCraft documentation.
cmd-help-report-issue = Report Issue
cmd-help-report-issue-help = Report a problem or suggest an idea.
cmd-help-copy-diagnostics = Copy Diagnostics
cmd-help-copy-diagnostics-help = Copy the version, system, settings in use and the end of the run log, to paste into an issue. Your location and data addresses are left out.
cmd-file-export-settings = Export Settings…
cmd-file-export-settings-help = Save every setting, added layers and saved sources included, to a file you can keep or bring to another computer. Service and assistant keys are not included.
cmd-file-import-settings = Import Settings…
cmd-file-import-settings-help = Replace the current settings with ones exported earlier. Keys and open places are kept.
settings-export-dialog-title = Export settings
settings-import-dialog-title = Import settings
settings-export-success = Settings exported to { $path }
settings-import-success = Settings imported from { $path }
settings-import-error = Settings not imported: { $error }
settings-export-error = Settings not exported: { $error }
cmd-app-work-offline = Work Offline
cmd-app-work-offline-help = Stop every download: maps, imagery and data come only from what is stored on this computer, and live layers, search, the assistant and update checks pause.
statusbar-offline = Offline
statusbar-offline-help = Working offline: nothing is downloaded. Click to go online.
settings-network-offline = Work offline
settings-network-offline-help = Nothing is downloaded while this is on. Maps and data already stored on this computer still show.
diagnostics-copied-status = Diagnostics copied. Paste them into your issue.
cmd-ui-key = Enter a Key
cmd-ui-key-help = Ask for a service’s key, such as TomTom’s for traffic or Mapillary’s for street-level photos.
cmd-ui-welcome = Welcome
cmd-ui-welcome-help = How to move around the globe, and places to begin with.
cmd-ui-about = About
cmd-ui-about-help = About GlobeCraft and its data sources.
cmd-app-quit = Quit
cmd-app-quit-help = Close GlobeCraft. When your places have unsaved changes, it asks first whether to save them.
cmd-info-view = Describe View
cmd-info-view-help = The camera position, visible layers, basemap, world and units.
cmd-info-places = List Places
cmd-info-places-help = Every placemark and folder in My Places, with coordinates.
cmd-info-ruler = Measurement
cmd-info-ruler-help = The ruler's points, total distance and last bearing.
assistant-suggestion-fly = Fly to Mount Everest
assistant-suggestion-layers = Show live aircraft and the rain radar
assistant-suggestion-measure = How far is it from Lisbon to Rio de Janeiro?
assistant-suggestion-placemark = Add placemarks for the Seven Wonders of the World
assistant-suggestion-moon = Take me to the Moon
assistant-note-length = The reply reached its length limit.
assistant-note-filter = The provider's content filter stopped the reply.
assistant-note-summarising = Summarising the earlier conversation to keep it within the model's context…
assistant-note-compacted = Compacted the earlier conversation.
assistant-note-empty = The model sent an empty reply; ask again, or try another model.
assistant-note-stopped = Stopped.
assistant-note-stopped-early = The reply stopped early ({ $reason }).
assistant-note-declined = The model declined this request.
assistant-note-declined-reason = The model declined this request: { $why }
assistant-note-incomplete = The reply stopped before completion; no actions were run.
assistant-note-gemini-stopped = Gemini stopped the reply ({ $reason }).
assistant-note-http-retry = The provider returned HTTP { $status }; trying again in { $seconds } s.
assistant-note-connection-retry = The connection failed; trying again in { $seconds } s.
assistant-note-step-limit = Stopped after { $steps } steps; say "continue" to go on.
assistant-note-call-limit = Stopped after { $calls } actions for one message; say "continue" to go on.
assistant-note-repeat-limit = Stopped: the model asked for the same action { $count } times in a row.
assistant-usage = { $input } tokens in, { $output } out
assistant-usage-cost = { $input } tokens in, { $output } out · about ${ $cost } (estimate)
assistant-usage-tooltip = Tokens this message used across all its requests. The cost is a rough estimate from approximate list prices per model family; your provider's bill is what counts.
assistant-model-tooltip = The model answering; click to change it
assistant-new-chat = New conversation
assistant-compact-tooltip = Summarise the conversation so far, so a long chat stays within the model's context
assistant-provider-section = AI provider
assistant-provider-label = Provider
assistant-model-label = Model
assistant-list-models = List
assistant-address-label = Address
assistant-key-label = API key
assistant-key-optional = optional
assistant-get-key = Get an API key
assistant-remember-key = Remember API keys on this computer
assistant-kept-title = Earlier conversations
assistant-kept-delete = Delete this conversation
assistant-keep-chats = Keep conversations on this computer
assistant-with-picture = Send a picture of the view with this message
assistant-privacy-note = Your messages, the view (camera, layers, places) and command results are sent to the provider you choose. Keys are stored only if you ask, readable by your user account alone.
assistant-approve-title = Allow this action?
assistant-approve-reason = The assistant wants to run this, and { $why }:
assistant-approve-always = Allow such actions for this conversation
assistant-allow = Allow
assistant-decline = Decline
assistant-input-hint = Ask about the globe, or tell it what to do…
assistant-input-help = Enter to send, Shift+Enter for a new line
assistant-input-help-busy = Escape or Stop ends the request
assistant-stop = Stop
assistant-send = Send
assistant-intro = Ask a question about the places in front of you, or describe what to do. The assistant runs GlobeCraft commands for you: flying, layers, placemarks, measurements and more.
assistant-thinking = Thinking…
palette-hint = Search commands — e.g. terrain, fly, placemark
palette-empty = No command matches. Press Enter to ask the AI assistant.
palette-ask-assistant = Ask the AI assistant: { $question }
palette-layer-show = Show layer
palette-layer-hide = Hide layer
ribbon-file = File
ribbon-file-help = Open and save places, take screenshots, settings and quit
ribbon-expand-tooltip = Expand the ribbon (Ctrl+F1)
ribbon-collapse-tooltip = Collapse the ribbon (Ctrl+F1)
ribbon-scroll-left = Scroll left
ribbon-scroll-right = Scroll right
ribbon-group-navigate = Navigate
ribbon-group-places = Places
ribbon-group-measure = Measure
ribbon-group-capture = Capture
ribbon-group-assistant = AI
ribbon-group-worlds = Worlds
ribbon-group-panes = Panes
ribbon-group-window = Window
ribbon-imagery-date = Imagery Date
ribbon-basemap-satellite = Satellite
ribbon-basemap-wayback = Wayback
ribbon-basemap-yesterday = Earth Yesterday
ribbon-basemap-sentinel2 = Open Satellite
ribbon-basemap-streets = Streets
ribbon-basemap-topo = Topographic
ribbon-basemap-plain = No Imagery
ribbon-layer-countries = Countries
ribbon-layer-states = States
ribbon-layer-labels = Place Names
ribbon-layer-municipal = Municipalities
ribbon-layer-terrain = 3D Terrain
ribbon-layer-grid = Grid
ribbon-layer-grid-labels = Grid Labels
ribbon-layer-atmosphere = Atmosphere
ribbon-layer-sunlight = Sunlight
ribbon-layer-night-lights = Night Lights
ribbon-layer-stars = Stars
ribbon-layer-milky-way = Milky Way
ribbon-layer-radar = Rain Radar
ribbon-layer-clouds = Clouds
ribbon-layer-flights = Aircraft
ribbon-layer-vessels = Ships
ribbon-layer-webcams = Webcams
ribbon-layer-satellites = Satellites
ribbon-layer-roads = Roads
ribbon-layer-buildings = Buildings
ribbon-layer-street-photos = Street Photos
ribbon-layer-commons-photos = Commons Photos
ribbon-layer-railways = Railways
ribbon-layer-ferries = Ferries
ribbon-layer-airports = Airports
ribbon-layer-poi = Places of Interest
ribbon-layer-peaks = Peaks
ribbon-layer-waters = Rivers & Waters
ribbon-layer-parks = Parks
ribbon-layer-traffic = Traffic
present-only-dimmed = No data for this time, shown dimmed: { $layers }
statusbar-tiles-ready = Tiles ready
assistant-settings-title = Assistant settings
pane-measure-title = Measure
pane-close-named-tooltip = Close { $name }
layers-earth-only = Layers apply to the Earth. Switch back to Earth in View › Worlds.
measure-total-label = Total distance
measure-points-label = { $count } points
measure-area-label = Area: { $area }
measure-profile-title = Elevation profile
measure-profile-loading = Loading the ground's heights…
volume-edge = Against its edge
volume-edge-help = The plane that lies best through the shape’s edge: what a heap or a pit adds.
volume-level = Against a level
volume-level-help = A height over the sea.
volume-cut = To dig away: { $volume }
volume-fill = To fill in: { $volume }
volume-heights = Lowest { $low }, highest { $high }
volume-exact = As exact as the relief there: about 1 m where a country was surveyed from the air, 30 m elsewhere.
measure-profile-stats = Lowest { $min } · highest { $max } · up { $ascent } · down { $descent }
measure-profile-hover = { $distance } · { $height }
measure-how-title = How to measure

settings-category-map-style = Map style

settings-map-style-line-country = Country borders

settings-map-style-line-state = State and province borders

settings-map-style-line-municipal = Municipal borders
settings-map-style-line-disputed = Disputed borders
settings-map-style-group-borders = Borders
settings-map-style-group-roads = Roads
settings-map-style-group-transport = Railways, ferries and airports
settings-map-style-group-water-parks = Rivers and parks
settings-map-style-group-time-zones = Time zones
settings-map-style-line-major-road = Motorways and main roads
settings-map-style-line-minor-road = Smaller roads and streets
settings-map-style-line-roadworks = Roadworks
settings-map-style-line-railway = Railways
settings-map-style-line-service-rail = Yards and sidings
settings-map-style-line-subway = Subways
settings-map-style-line-tram = Trams and light rail
settings-map-style-line-ferry = Ferries
settings-map-style-line-runway = Runways
settings-map-style-line-taxiway = Taxiways
settings-map-style-line-river = Rivers
settings-map-style-line-canal = Canals
settings-map-style-line-park = Parks and protected areas
settings-map-style-line-time-zone = Time zone lines

settings-map-style-line-help = Municipal borders on a state line use the state style, so the switch to them up close keeps one look.

settings-map-style-color-label = Colour

settings-map-style-width-label = Width

settings-map-style-dash-label = Line

settings-map-style-dash-solid = Solid

settings-map-style-dash-dashed = Dashed

settings-map-style-dash-dotted = Dotted

settings-map-style-labels-title = Name size

settings-map-style-label-country = Countries

settings-map-style-label-state = States and provinces

settings-map-style-label-city = Cities and towns
settings-map-style-label-road = Street names
settings-map-style-label-time-zone = Time zone offsets

settings-map-style-reset-action = Reset Map Style

cmd-style-line = Map Line Style
cmd-style-line-help = Set the colour, width and dash of a kind of map line: borders, roads, railways and other transport, rivers, park outlines or time zone lines.
cmd-style-label-size = Name Size
cmd-style-label-size-help = Set the font size of country, state, city or street names, or of the time zones' offsets.
cmd-style-reset = Reset Map Style
cmd-style-reset-help = Restore the default border colours, widths, dashes and name sizes.

welcome-intro = The Earth in 3D: imagery, terrain, buildings and live data.
welcome-drag = Drag
welcome-drag-does = Turns the globe.
welcome-scroll = Scroll or pinch
welcome-scroll-does = Comes closer or goes away.
welcome-tilt = Right-drag
welcome-tilt-does = Tilts and turns the view: mountains and buildings stand up.
welcome-search = The search field
welcome-search-does = Flies to a place, an address or coordinates.
welcome-click = Right-click
welcome-click-does = Tells what is here, and sets a placemark.
welcome-begin = Begin with
welcome-start-matterhorn = The Matterhorn
welcome-start-canyon = The Grand Canyon
welcome-start-zurich = Zurich, Roof by Roof
welcome-start-flights = Aircraft Over Europe Now
welcome-start-wind = The Wind Over the Atlantic
welcome-downloads = Maps and data load from public services as you look. Settings › Data & network lists every one.
welcome-done = Start Exploring
offline-title = Offline regions
offline-intro = Keeps the open satellite imagery (Sentinel-2, 2016, 10 m), the terrain, and the borders, names, roads, railways, airports and places of interest of a place on this computer. Esri's imagery and the Streets and Topographic basemaps may not be downloaded this way.
offline-intro-world = Keeps the imagery and the heights of a place on this world on this computer, made of the maps their owners let anyone copy. Esri's finer mosaic of Mars is not among them.
offline-new = The region round this view
offline-radius = From middle to side
offline-buildings = 3D buildings and trees
offline-buildings-wide = Too wide for the buildings: they are kept up to about 30 km.
offline-models = Detailed 3D models: { $names }
offline-models-size = The models take up to { $size } more, the middle first.
offline-plan = { $tiles } tiles, about { $size }; imagery at { $metres } m a pixel.
offline-download = Download
offline-none = No region is kept yet.
offline-size = { $radius } km round it · { $size }
offline-stop = Stop
offline-waiting = Waiting: Work Offline is on
offline-incomplete = Not complete
offline-resume = Resume
offline-show = Show
offline-remove = Remove
offline-remove-sure = Delete its tiles
offline-keep = Keep
add-data-title = Data Sources
add-data-tab-web = Web map
add-data-tab-features = Points and lines
add-data-tab-sources = Sources
add-data-tab-keys = Keys
add-data-tab-atlas = Living Atlas
atlas-intro = Map and image services from Esri's ArcGIS Living Atlas of the World that need no account. Each has its own terms: read them before you add one.
atlas-search-hint = Land cover, drought, soil…
atlas-search-action = Search
atlas-nothing-found = No open map or image service found. Try other words; English finds the most.
atlas-terms = Terms: { $terms }
atlas-no-terms = none given; see its page
atlas-item-page = Description and full terms
add-data-tab-services = Services
services-intro = Any open map service or data portal: give its address (WMS, WMTS, ArcGIS, OGC API, STAC, CKAN) or choose one of these. Each data set has its own terms.
services-address-hint = Address of a service or a data portal
services-words-hint = Words to look for
services-open-action = Look
services-back = Back
services-kind-map = Map
services-kind-features = Points, lines and areas
services-kind-service = A service with more
services-more = { $count } more: add words to find fewer.
services-nothing = Nothing here can be shown on the globe. Try other words.
atlas-suggestion-land-cover = Land cover
atlas-suggestion-drought = Drought
atlas-suggestion-soil = Soil
atlas-suggestion-population = Population
atlas-suggestion-ocean = Ocean
atlas-suggestion-geology = Geology
atlas-suggestion-forest = Forest
atlas-suggestion-hillshade = Hillshade
data-sources-intro = Every source is ready: switch one on to show it on the globe (it also appears in Layers). Sources marked with a key need one, free from their service.
data-sources-key-hint = { $service } key
add-data-category-ocean = Ocean
add-data-category-earth = Earth
add-data-category-hazards = Hazards
add-data-commercial-yes = commercial use allowed
add-data-commercial-no = non-commercial only
add-data-longevity-institutional = run by a public institution
add-data-longevity-goodwill = run on goodwill, no guarantee
add-data-add-action = Add
add-data-added-label = Added
add-data-test-action = Test
add-data-testing-status = Fetching a sample…
add-data-test-failed = It did not work: { $error }
add-data-web-xyz = Tiles (XYZ, WMTS)
add-data-web-wms = WMS
add-data-web-archive = Tile archive (PMTiles, MBTiles)
add-data-web-archive-label = Archive
add-data-web-archive-test-ok = The archive holds zoom levels { $min } to { $max }; a tile arrived ({ $width } × { $height } pixels).
add-data-web-archive-help = A PMTiles archive on the web (its address ending in .pmtiles) or in a file on this computer, or an MBTiles file on this computer, holding PNG, JPEG or WebP images. Test reads its zoom levels; the layer is drawn over the imagery, under the borders.
add-data-web-template-label = Tile address
add-data-web-service-label = Service address
add-data-web-tile-size-label = Tile size
add-data-web-max-zoom-label = Finest level
add-data-web-layer-label = Layer
add-data-web-no-layers = Load the service's layers first
add-data-web-layer-name = Layer
add-data-web-load-layers = Load layers
add-data-web-default-name = Web map
add-data-web-test-ok = A tile arrived ({ $width } × { $height } pixels).
add-data-web-help = A tile address takes {"{"}z{"}"}, {"{"}x{"}"} and {"{"}y{"}"} ({"{"}-y{"}"} for TMS); {"{"}bbox{"}"} and {"{"}date{"}"} (yesterday) are filled in too. The layer is drawn over the imagery, under the borders.
add-data-size-by-label = Size by
add-data-size-by-hint = A property, such as mag or population (found if empty)
add-data-name-label = Name
add-data-attribution-label = Credit
add-data-attribution-hint = What the data's licence asks you to show
add-data-location-label = File or URL
add-data-location-hint = A path on this computer or https://…
add-data-browse-action = Browse…
add-data-file-filter = GeoJSON, GPX, Shapefile, GeoPackage or CSV
add-data-format-label = Format
add-data-format-auto = From the file name
add-data-format-geojson = GeoJSON
add-data-format-gpx = GPX
add-data-format-csv = CSV with coordinates
add-data-format-shapefile = Shapefile (.shp or its ZIP)
add-data-format-geopackage = GeoPackage (.gpkg)
add-data-format-unknown = Choose the format: the file name does not say it.
add-data-refresh-label = Reload every
add-data-refresh-help = For a live feed: how often it is read again. 0 reads it once.
add-data-color-label = Colour
add-data-features-test-ok = Read { $points } points and { $lines } lines or outlines.
add-data-kml-help = KML and KMZ open into My Places.
add-data-kml-action = Open KML…
add-data-added-status = Added “{ $name }” to your layers.
user-point-time = Time: { $time }
user-cluster-hover = { $count } points here
layers-user-legend-size = Sized by { $field }: { $low } to { $high }
layers-quake-depth = Depth (km):
layers-user-legend = { $points ->
        [one] 1 point
       *[other] { $points } points
    } · { $lines ->
        [one] 1 line or outline
       *[other] { $lines } lines or outlines
    }
layers-user-title = My data
layers-user-empty = Nothing added yet.
layers-user-add-action = Data Sources…
layers-user-loading = Loading…
layers-user-failed = Not loading: { $error }
layers-user-opacity-label = Opacity
layers-user-up-help = Draw over the layer above
layers-user-down-help = Draw under the layer below
layers-user-zoom-help = Fly to the area it covers
layers-user-remove-help = Remove this layer
preset-gebco = Seafloor (GEBCO)
preset-gebco-help = Shaded relief of the ocean floor and the land, worldwide.
preset-territorial = Territorial seas (12 nm)
preset-territorial-help = The outer limit of each country's territorial sea, 12 nautical miles from its baselines: its sovereign waters.
preset-contiguous = Contiguous zones (24 nm)
preset-contiguous-help = The outer limit of the contiguous zone, 24 nautical miles out, where a country may enforce customs, immigration and health laws.
preset-shelves = Extended continental shelves
preset-shelves-help = Seabed claimed beyond 200 nautical miles, as submitted to and recommended by the UN Commission on the Limits of the Continental Shelf. Teal: one state's claim; yellow: a joint claim; pink: overlapping claims.
preset-lme = Large marine ecosystems
preset-lme-help = The 66 large marine ecosystems: coastal ocean regions set apart by their seafloor, currents and food webs.
preset-fao = FAO fishing areas
preset-fao-help = The major fishing areas the UN's Food and Agriculture Organization uses to report catches.
preset-heritage-marine = World Heritage marine sites
preset-heritage-marine-help = UNESCO World Heritage sites at sea: reefs, islands and coasts such as the Great Barrier Reef and the Galápagos.
preset-gdacs = Disaster alerts (GDACS)
preset-gdacs-help = Current and recent alerts for tropical cyclones, earthquakes, floods, volcanoes, droughts and wildfires, sized by alert level. Refreshed every 30 minutes.
preset-power-plants = Power plants (WRI)
preset-power-plants-help = About 35,000 power plants worldwide, every fuel from coal to wind, sized by capacity. Data as of 2021.
preset-fires = Active fires (NASA FIRMS)
preset-fires-help = Fires and other hot spots the VIIRS satellite (NOAA-20) saw in the last 24 hours, sized by their radiative power. No key needed; refreshed every hour.
preset-eez = Sea borders (EEZ)
preset-eez-help = Exclusive economic zones: where each country's waters end, 200 nautical miles out or halfway to a neighbour; beyond them lie the high seas. Indicative, not for navigation.
preset-iho = Seas and oceans (IHO)
preset-iho-help = The limits of the oceans and seas as the International Hydrographic Organization draws them.
preset-emodnet = European seafloor depth (EMODnet)
preset-emodnet-help = Water depth of the European seas in colour, finer than GEBCO there.
preset-gibs = Yesterday from space (NASA GIBS)
preset-gibs-help = The whole Earth as NASA's satellites saw it yesterday, clouds included: MODIS on Terra until 30 November 2026, VIIRS on NOAA-20 since.
preset-imerg = Rain from space (NASA IMERG)
preset-imerg-help = NASA's estimate of the rain and snow falling, from the GPM satellites: worldwide, a few hours behind.
preset-goes-east = Live satellite: Americas (GOES-East)
preset-goes-east-help = The Americas and the Atlantic as NOAA's GOES-East satellite sees them, every ten minutes, in GeoColor (true colour by day, clouds and city lights by night); about half an hour behind.
preset-goes-west = Live satellite: Pacific (GOES-West)
preset-goes-west-help = The eastern Pacific and western America as GOES-West sees them, every ten minutes, in GeoColor; about half an hour behind.
preset-himawari = Live satellite: Asia and Oceania (Himawari)
preset-himawari-help = East Asia, Australia and the western Pacific as Japan's Himawari sees them, every ten minutes, in infrared (cold cloud tops bright, day and night); about half an hour behind.
preset-meteosat = Live satellite: Europe and Africa (Meteosat)
preset-meteosat-help = Europe, Africa and the Atlantic as EUMETSAT's Meteosat (MTG) sees them, every ten minutes, in GeoColour; about half an hour behind.
preset-ozone = Ozone layer (NASA OMPS)
preset-ozone-help = How thick the ozone layer is, from the OMPS instrument on Suomi NPP: its newest day, which comes in a few days late. The hole shows over Antarctica in spring.
preset-aerosols = Smoke and dust (NASA VIIRS)
preset-aerosols-help = How much smoke, dust and haze is in the air, day by day (aerosol optical depth from VIIRS on NOAA-20, from 2018 to yesterday), following the timeline. Wildfire smoke and Saharan dust show as plumes; clouds leave gaps.
preset-sea-ice = Sea ice (NASA GIBS)
preset-sea-ice-help = How much of the sea is frozen, day by day (GHRSST MUR, from 2002 to yesterday), following the timeline.
preset-forest-loss = Tree cover loss (Global Forest Watch)
preset-forest-loss-help = Forest lost since 2001, from Landsat (Hansen, University of Maryland).
preset-light-pollution = Light pollution (2024)
preset-light-pollution-help = How much city light brightens the night sky straight up, computed by GlobeCraft from the lights satellites saw in 2024. No colour and blue: the Milky Way shows well; green: the countryside; yellow and orange: suburbs; red to white: cities, where only the brightest stars are left. A clear night without a moon; mountains in between are not reckoned with.
preset-earthquakes = Earthquakes, past week (USGS)
preset-earthquakes-help = Earthquakes of magnitude 2.5 and up in the last seven days, read again every five minutes.
globe-whats-here-action = What's here?
here-title = What's here
here-copy-help = Copy
here-elevation-label = Ground height
here-loading = Loading…
here-country-label = Country
here-no-country = None (sea or unclaimed land)
here-state-label = State
here-municipality-label = Municipality
here-municipality-help = Named after the most important town inside the same municipal borders, usually the municipality's seat.
here-state-not-loaded-help = The state borders around this point are not loaded. They load around the view: look at the point from closer.
here-municipality-not-loaded-help = Municipal borders load only while the view is zoomed in close to the point.
here-admin-no-name-help = No name lies inside the same borders as the point in the borders loaded so far.
here-nearest-label = Nearest place
here-nearest-value = { $distance } { $direction } of { $name }
here-time-label = Time
here-time-value = { $solar } solar · { $utc } UTC · nautical zone { $zone }
here-time-help = Mean solar time follows the longitude; the legal time zone of the place can differ by an hour or more.
here-sun-label = Sun
here-sun-up = { $degrees }° above the horizon
here-sun-down = { $degrees }° below the horizon

# Original labels kept for the localization fixtures (no longer shown).
navigation-section-title = Navigation
kml-save-action = Save
kml-save-as-action = Save As…
export-section-title = Export
export-folder-label = Folder: { $path }

# Quitting with unsaved places (E1)
quit-places-title = Save changes to your places?
quit-places-body = Your places have changes that are not saved in { $file }. If you don't save them, they are lost when GlobeCraft quits.
quit-places-save = Save
quit-places-saving = Saving…
quit-places-discard = Don't Save
quit-places-cancel = Cancel
quit-places-error = Saving failed: { $error }

# Wayback on the timeline (E7)
timeline-wayback-back-help = Older Wayback release (its day on the timeline)
timeline-wayback-forward-help = Newer Wayback release (its day on the timeline)

# Paths and polygons as places (E4)
places-path-generated-name = Path { $number }
places-polygon-generated-name = Polygon { $number }
places-path-length-label = Length: { $length }
places-path-area-label = Area: { $area }
places-mark-color-label = Mark
places-mark-size-label = Size
places-mark-name-label = Name
places-mark-icon-action = Icon…
places-mark-dot-action = Dot
places-path-line-label = Line
places-path-width-label = Width
places-path-fill-label = Fill

# Tours (E2)
cmd-tour-record = Record Tour
cmd-tour-record-help = Record a tour: each view you stop at for a moment becomes a stop, with the flight to it, the pause there and the time shown. Press again to keep it in Places.
cmd-tour-play = Play Tour
cmd-tour-play-help = Play the selected tour: glide from stop to stop with its pauses, the time and the sun riding along. Moving the view stops it. A pre-rendered tour plays its frames from the start.
cmd-tour-stop = Stop Tour
cmd-tour-stop-help = Stop the tour playing or being pre-rendered.
cmd-tour-prerender = Pre-render Tour
cmd-tour-prerender-help = Draw the selected tour frame by frame, each sharp with its tiles loaded, and keep it compressed (with ffmpeg) in the cache until GlobeCraft restarts: Play then shows it smoothly as a video. Editing the tour, the basemap or the layers makes it draw live again.
tour-prerender-status = Pre-rendering "{ $name }": frame { $frame } of about { $frames }
tour-prerender-done-status = "{ $name }" is pre-rendered ({ $seconds } s): Play shows it as a video.
tour-prerender-stopped-status = Pre-render stopped.
tour-prerender-error = The tour's frames could not be kept: { $error }
tour-pane-prerendered = Pre-rendered: Play shows it as a video.
tour-pane-prerendering = Pre-rendering { $percent } %
cmd-tour-export-movie = Export Tour Movie
cmd-tour-export-movie-help = Draw the selected tour frame by frame and save it as an MP4 movie (H.264, the best quality, with ffmpeg) in the screenshots folder.
tour-movie-done-status = Movie saved: { $path } ({ $megabytes } MB)
tour-movie-status = Making the movie of "{ $name }": frame { $frame } of about { $frames }
tour-pane-movie-progress = Movie { $percent } %
cmd-time-export-movie = Export Time Loop Movie
cmd-time-export-movie-help = Save the timeline's loop at the view now as an MP4 movie (H.264, with ffmpeg) in the screenshots folder: it lasts as long as the loop takes to play at the timeline's speed (at most 10 minutes) and loops seamlessly. Set a loop on the timeline first.
time-loop-movie-name = Time loop
cmd-tour-resume = Resume Tour
cmd-tour-resume-help = Play the tour on from the stop it was flying to when it stopped.
cmd-tour-new = New Tour
cmd-tour-new-help = Start a new, empty tour in Places, chosen in the Tour panel; Record Tour or Add Stop fill it.
cmd-tour-go-to-stop = Go to Stop
cmd-tour-go-to-stop-help = Fly to one of the selected tour's stops, with its time.
cmd-tour-add-stop = Add Stop
cmd-tour-add-stop-help = Add the view now (and the time shown, if it is not live) to the selected tour as a stop.
cmd-tour-update-stop = Use Current View
cmd-tour-update-stop-help = Make one of the tour's stops show the view now (and the time shown, if it is not live).
cmd-tour-remove-stop = Remove Stop
cmd-tour-remove-stop-help = Remove a stop from the tour.
cmd-tour-move-stop = Move Stop
cmd-tour-move-stop-help = Move a stop earlier or later in the tour.
cmd-tour-time-stop = Stop Timing
cmd-tour-time-stop-help = Set how long the flight to a stop takes and how long the tour pauses there.
tour-generated-name = Tour { $number }
tour-stops-label = { $count } stops, { $seconds } s
tour-stop-fly-label = Fly
tour-stop-wait-label = Pause
tour-stop-earlier = Move earlier
tour-stop-later = Move later
tour-stop-play-from = Play from here
tour-recording-label = Recording: { $count } stops so far. Move, then stop a moment for each.
layers-coastlines-toggle = Coastlines (land-sea border)
ribbon-layer-coastlines = Coastlines

## Posters (E10)
poster-default-title = My Poster
poster-dialog-title = Poster
poster-dialog-name = Title
poster-dialog-save = Save Poster

## Ship details (F1)
ship-details-eta = Arrival (reported): { $eta }
ship-card-bound = Bound for { $destination }
ship-card-left = From { $port }
ship-card-days = { $days } d { $hours } h
ship-card-hours = { $hours } h { $minutes } min
ship-card-minutes = { $minutes } min
ship-card-seconds = { $seconds } s
ship-card-under-way = Under way for { $time }
ship-card-report = Position { $time } old
ship-card-reported = Reported destination: { $destination }
ship-card-draught = draught { $draught }
ship-card-tonnage = { $tonnage } GT
ship-card-flag = flag { $flag }
ship-card-source = Track: Open Waters AIS. Ports: Wikidata. The way by sea is an estimate, not for navigation.
ship-card-in-port = In { $port } for { $time }
ship-card-to-go = about { $distance } to go by sea
ship-status-engine = under way
ship-status-anchor = at anchor
ship-status-not-under-command = not under command
ship-status-restricted = restricted in manoeuvring
ship-status-draught = constrained by draught
ship-status-moored = moored
ship-status-aground = aground
ship-status-fishing = fishing
ship-status-sailing = under sail
ship-details-unknown = No destination reported
follow-bridge = From the Bridge

# Other worlds (desktop plan, steps 2 and 6).
cmd-world-find = Find on Another World
cmd-world-find-help = Fly to a crater, sea, mountain, valley or landing site on the Moon, Mars or another world by its name.
cmd-world-select = Pick a Place of This World
cmd-world-select-help = Show what is known of a place on the world shown, or let go of it.
world-ceres = Ceres
world-vesta = Vesta
world-article-ceres = Ceres (dwarf planet)
world-article-vesta = 4 Vesta
world-group-near = Near worlds
world-group-small = Between Mars and Jupiter
world-group-jupiter = Jupiter and its moons
world-group-saturn = Saturn and its moons
world-group-uranus = Uranus and its moons
world-group-far = Neptune and Pluto
world-pluto = Pluto
world-charon = Charon
world-article-pluto = Pluto
world-article-charon = Charon (moon)
world-find = Find a crater, sea or landing site
world-hint = Click a name to learn what it is.
world-landed = Landed on { $day }
world-across = { $distance } across
world-named-after = Named after: { $origin }
world-sun-up = The Sun is { $degrees }° over its horizon now
world-sun-down = Night there now: the Sun is { $degrees }° under the horizon
world-size = { $distance } across, { $times } times the Earth
world-gravity = Gravity: { $percent }% of the Earth’s
world-noon-to-noon = From noon to noon: { $time }
world-days = { $days } days
world-hours = { $hours } hours
world-seconds = { $count } seconds
world-minutes = { $count } minutes
world-far = Now { $far }; light takes { $light }
cmd-world-show = Names on Other Worlds
cmd-world-show-help = Show or hide the names of places, or the landing sites, on the Moon, Mars and the other worlds. The Earth’s names keep their own switch.
world-show-names = Names of places
world-show-landings = Landing sites
world-day-and-night = Day and night
world-day-and-night-help = The Sun lights it as it does at the time shown; otherwise all of it is light.
world-air-help = Its air: a glow at its edge and a sky over its ground, from what probes measured. The haze of Venus and Titan is drawn thinner than it is, and straight down hardly at all, so that the ground stays in sight.
world-lidar-help = The world without its pictures: coloured by height and lit by a steep hillshade, beside a split or over the whole view. Probes measured many of these heights with a laser, as LiDAR does.
cmd-world-sunset = Sunset Here
cmd-world-sunset-help = Go to the next sunset in the middle of the view, near the ground and looking at it. On Mars it is blue.
world-sunset-none = The sun does not set here for a long time.
world-names-count = { $count } named places
world-legend = On this world
world-legend-name = Craters, mountains, valleys and other places
world-legend-plain = Seas and plains
world-legend-landing = A spacecraft landed here
world-legend-picked = What is picked, as large as it is
world-legend-air = Its air, on Venus, Mars, Titan and Pluto
world-kind-crewed-landing = Crewed landing
world-kind-landing = Landing site
world-kind-crater = Crater
world-kind-lettered-crater = Crater beside a larger one
world-kind-sea = Lava plain called a sea
world-kind-plain = Plain
world-kind-mountains = Mountain or mountains
world-kind-volcano = Volcano or dome
world-kind-valley = Valley
world-kind-rille = Trench or furrow
world-kind-canyon = Canyon
world-kind-ridge = Ridge
world-kind-cliff = Cliff
world-kind-highland = Plateau
world-kind-region = Region
world-kind-corona = Ring-shaped uplift
world-kind-hills = Hills
world-kind-flow = Lava flow
world-kind-dunes = Dunes
world-kind-lake = Lake or sea of methane
world-kind-bright = Bright patch
world-kind-dark = Marking seen from afar
world-kind-chaos = Broken ground
world-kind-by-astronauts = Named by astronauts
world-kind-other = Other feature

# The solar system (desktop plan, steps 3 and 4).
cmd-world-solar-system = Solar System
cmd-world-solar-system-help = Draw back from the globe to the Sun, the planets with their moons, asteroids and comets, as they stand at the time shown.
cmd-space-find = Find in the Solar System
cmd-space-find-help = Fly to the Sun, a planet, a moon, an asteroid or a comet by its name.
cmd-space-select = Pick in the Solar System
cmd-space-select-help = Show what is known of something in the solar system, or let go of it.
cmd-space-look = Look at the Solar System
cmd-space-look-help = Set what the view of the solar system turns round, from where and how far away.
cmd-space-show = Solar System Display
cmd-space-show-help = Show or hide the orbits, names, asteroids or comets of the solar system view.
space-title = Solar system
space-article-earth = Earth
space-find = Find a planet, moon, asteroid or comet
space-inner = Inner planets
space-all = All planets
space-hint = Drag turns the view, the wheel goes nearer or farther. A double click flies there; close to a world you land on its globe.
space-land = Fly over it
space-in-sky = See it in the night sky
space-km = { $count } km
space-metres = { $count } m
space-au = { $au } au
space-million-km = { $count } million km ({ $au } au)
space-years = { $years } years
space-size = { $size } across
space-size-about = About { $size } across, by its brightness
space-from-sun = From the Sun: { $far }
space-from-earth = From the Earth: { $far }; light takes { $light }
space-speed = Speed round the Sun: { $speed } km/s
space-round-sun = Once round the Sun: { $time }
space-never-back = It leaves the solar system and does not come back
space-round-planet = { $far } from { $planet }, once round it in { $time }
space-magnitude = Brightness now: magnitude { $magnitude }, { $how }
space-by-eye = to the naked eye in a dark sky
space-by-binoculars = with binoculars
space-by-telescope = with a telescope
space-by-large-telescope = only with a large telescope
space-mag = mag { $magnitude }
space-perihelion = Nearest to the Sun on { $day }: { $far }
space-passes = Passes the Earth on { $day } at { $far }
space-comets-now = Brightest comets now
space-true-shapes = Small worlds in their true shapes
space-dimorphos = Dimorphos
space-article-dimorphos = Dimorphos
space-no-comets = No comet is bright enough for a small telescope.
space-passing = Asteroids passing the Earth
space-passing-help = Within 20 times the Moon’s distance in the next 60 days. NASA/JPL
space-pass-help = Show its pass
space-moon-distances = { $times } × Moon’s distance
space-not-loaded = The list could not be loaded.
space-time = Time
space-now = Now
space-rate-hour = 1 hour a second
space-rate-day = 1 day a second
space-rate-week = 1 week a second
space-rate-months = 2 months a second
space-orbits = Orbits
space-names = Names
space-asteroids = Asteroids
space-comets = Comets
space-asteroid = Asteroid
space-comet = Comet
space-dwarf-planet = Dwarf planet
space-interstellar = From another star
space-near-earth = Asteroid that comes near the Earth’s way
space-trojan = Asteroid on Jupiter’s way (Trojan)
space-far-out = Icy body beyond the giant planets or among them
space-main-belt = Asteroid of the main belt
space-legend-planet = Planet or moon, until it is near enough for its globe
space-legend-orbit = Its way: stronger where it has just been
space-legend-asteroid = Asteroid or dwarf planet
space-legend-comet = Comet, its tail away from the Sun

# The Sun and eclipses (desktop plan, step 5).
cmd-world-sun = Sun and Eclipses
cmd-world-sun-help = Today’s pictures of the Sun, sunspots, flares, the aurora forecast and the eclipses to come.
cmd-sun-picture = Picture of the Sun
cmd-sun-picture-help = Show the newest picture of the Sun in a light: its surface, magnetic fields, loops, corona, lower air or flares.
cmd-sun-eclipse = Eclipse on the Globe
cmd-sun-eclipse-help = Show where an eclipse of the Sun or the Moon is seen, with the Moon’s shadow as it goes over the Earth.
cmd-sun-eclipses = List Eclipses
cmd-sun-eclipses-help = The eclipses of the Sun and the Moon from 1900 to 2100: go to a year, or show only some of them.
cmd-sun-large = Large Picture of the Sun
cmd-sun-large-help = Open the Sun’s newest picture large, 4,096 pixels wide: scroll to zoom, drag to move.
sun-large = Open large
sun-list-sun = Sun
sun-list-sun-help = Eclipses of the Sun
sun-list-moon = Moon
sun-list-moon-help = Eclipses of the Moon
sun-list-whole = Total and annular only
sun-list-whole-help = Leave out partial eclipses and those in the half shadow
sun-list-here = Seen in the middle of the view
sun-list-here-help = Together with “Total and annular only”: those that are total or annular right there
sun-list-year = Year
sun-list-next = Next
sun-list-none = None of this sort
sun-title = Sun
sun-now = The Sun now
sun-light-surface = Sunspots
sun-light-magnetic = Magnetic
sun-light-loops = Loops
sun-light-corona = Corona
sun-light-lower-air = Lower air
sun-light-flares = Flares
sun-about-surface = As the eye sees it through a safe filter: dark spots, cooler than the rest.
sun-about-magnetic = White: the magnetic field comes out of the Sun; black: it goes in.
sun-about-loops = Gas of 600,000 degrees, held in loops by magnetic fields.
sun-about-corona = Gas of over a million degrees; from the dark holes the fast solar wind streams out.
sun-about-lower-air = Gas of 50,000 degrees; arcs at the edge are eruptions larger than the Earth.
sun-about-flares = Gas of ten million degrees: what lights up here is a flare.
sun-spots = Sunspot number { $number }, in { $groups } groups
sun-spots-help = Ten for each group and one for each spot. It rises and falls in 11 years: near 0 in quiet years, over 200 in busy ones.
sun-flare = Last flare: { $class }, { $time }
sun-flare-help = Classes A, B, C, M and X, each ten times as strong as the one before. From M on radio on the day side can fail.
sun-flare-chance = Chance of a strong flare (M) in a day: up to { $percent }% for one region
sun-storms = Magnetic storms and aurora
sun-storms-help = The index Kp for every three hours, 0 to 9: measured, then the forecast in paler colours. Above the dashed line it is a storm.
sun-kp-now = Now Kp { $kp }: aurora overhead down to about { $latitude }° magnetic latitude
sun-kp-ahead = Strongest ahead: Kp { $kp } on { $time }, down to about { $latitude }°
sun-aurora-layer = Aurora forecast on the globe
sun-eclipses = Eclipses, 1900 to 2100
sun-total = Total eclipse of the Sun
sun-annular = Annular eclipse of the Sun
sun-hybrid = Eclipse of the Sun, annular and total
sun-partial = Partial eclipse of the Sun
sun-moon-total = Total eclipse of the Moon
sun-moon-partial = Partial eclipse of the Moon
sun-moon-penumbral = Penumbral eclipse of the Moon
sun-clear = Take the eclipse off the globe, back to now
sun-greatest = Greatest: { $time }
sun-lasts = On the Earth from { $from } to { $to }
sun-moon-in-shadow = { $percent }% of the Moon’s width in the Earth’s shadow
sun-moon-in-half-shadow = { $percent }% of the Moon’s width in the half shadow: hardly to be seen
sun-moon-seen = Seen wherever the Moon is up: on the side of the line where its dot is.
sun-here = In the middle of the view
sun-here-help = Move the globe to see how it goes elsewhere.
sun-not-here = The eclipse is not seen here.
sun-hidden-here = { $percent }% of the Sun hidden at { $time }
sun-total-here = Wholly hidden for { $time } minutes
sun-ring-here = A ring for { $time } minutes
sun-from-to-here = From { $from } to { $to }
sun-height-here = The Sun stands { $degrees }° high then
sun-below-here = At its greatest the Sun is down here
sun-moon-height-here = The Moon stands { $degrees }° high at the greatest
sun-moon-below-here = The Moon is down here at the greatest
sun-play = Let it pass
sun-to-greatest = To its greatest
sun-legend-path = Within these lines the Sun is wholly hidden
sun-legend-ring = Within these lines a ring of the Sun is left
sun-legend-shadow = The Moon’s full shadow at the time shown
sun-legend-shade = Darker, the more of the Sun is hidden
sun-legend-moon-up = The Moon is up on the side of its dot

# The night sky (desktop plan, step 1).
cmd-world-sky = Night Sky
cmd-world-sky-help = Look up from the middle of the view, or the place given: stars, planets, galaxies, nebulae and satellites as they stand at the time shown.
cmd-sky-find = Find in the Sky
cmd-sky-find-help = Turn the night sky’s view to a star, planet, moon, constellation, galaxy, nebula or satellite by its name.
cmd-sky-select = Pick in the Sky
cmd-sky-select-help = Show what is known of something in the night sky; without a choice, let go of it.
cmd-sky-look = Look in the Sky
cmd-sky-look-help = Turn the night sky’s view to a direction and height, or make it narrower to look closer.
cmd-sky-light-pollution = Light Pollution of the Sky
cmd-sky-light-pollution-help = Show the night sky as in a class of the Bortle scale, from 1, perfectly dark, to 9, inside a great city.
cmd-sky-constellations = Constellations
cmd-sky-constellations-help = Draw the constellations’ figures and name them and the brighter galaxies, nebulae and clusters.
cmd-sky-ground = Sky Below the Horizon
cmd-sky-ground-help = Look through the ground at the stars, planets and constellations on the other side of the Earth, always as dark as can be.
night-from-here = Night sky from here
night-close = Back to the globe
night-field = Field of view
night-times = { $times } times enlarged
night-hint = Drag to look around and scroll to look closer. Click a star, planet or galaxy to see what is known of it.
night-outstanding = Stands out now
night-legend = Night sky
night-legend-star = Star: its colour, larger when brighter
night-legend-craft = Satellite in sunlight
night-legend-asteroid = Asteroid
night-legend-comet = Comet: its tail points away from the Sun
night-legend-galaxy = Galaxy
night-legend-cluster = Star cluster
night-legend-nebula = Nebula or supernova remnant
night-legend-pass = A satellite’s next pass, bright where it can be seen
night-legend-land = The land’s outline, from the terrain
night-behind-land = behind the land
night-title = Night sky
night-stars-seen = { $count } stars visible
night-no-stars = Too bright for stars
night-class = { $kind }, Bortle { $class }
night-day = daylight
night-twilight = twilight
night-moonlight = moonlight
night-light-unknown = Light pollution is not loaded: shown as if there were none
night-constellations = Constellations
night-through-ground = See through the ground
night-constellation = Constellation
night-brightest-star = Brightest star: { $name }
night-below = Below the horizon
night-stands = { $height }° high in the { $way }
night-far-millions = { $distance } million km away
night-far-km = { $distance } km away
night-moon-lit = { $percent }% lit
night-star-far = { $distance } light-years away
night-star-suns = { $times } times as bright as the Sun
night-star-hot = { $degrees } °C hot
night-magnitude = magnitude { $magnitude }
night-star-kind = { $colour } { $kind }
night-light-pollution = Light pollution
night-find = Star, planet, galaxy or nebula
night-star = Star
night-planet = Planet
night-rises = rises at { $time }
night-sets = sets at { $time }
night-hidden = not visible to the eye now
night-perfect = Perfect sky
night-here = Here
night-here-is = here: Bortle { $class }
night-space-station = Space station
night-satellite = Satellite
night-train = Starlink train, { $count } satellites
night-craft-shadow = in the Earth’s shadow
night-pass-seen = Visible { $from } to { $to }, up to { $height }° high in the { $way }
night-pass-unseen = Next pass { $from } to { $to }, up to { $height }° high in the { $way }, not visible
night-no-pass = No pass within a day
night-go-to-pass = Go to the pass
night-object-lost = Lost in the bright sky here
night-object-eye = Visible to the eye now
night-object-binoculars = Visible through binoculars now
night-object-telescope = Visible through a telescope now
night-object-wide = { $size } across in the sky
night-object-moons = { $count } Moons wide
night-object-far-millions = { $distance } million light-years away
night-zoom-in = Zoom in
night-zoom-out = Zoom out
night-picture-credit = Picture: { $credit } (CC BY 4.0)
night-moon-of = Moon of { $planet }
night-moon-in-front = in front of { $planet } now
night-moon-behind = behind { $planet } now
night-moon-in-shadow = in the shadow of { $planet } now
night-none-found = Nothing found for “{ $name }”.
night-kind-0 = Very dark sky
night-kind-1 = Country sky
night-kind-2 = Suburban sky
night-kind-3 = City sky
night-kind-4 = Inner-city sky
night-body-sun = Sun
night-body-moon = Moon
night-body-mercury = Mercury
night-body-venus = Venus
night-body-mars = Mars
night-body-jupiter = Jupiter
night-body-saturn = Saturn
night-body-uranus = Uranus
night-body-neptune = Neptune
night-article-sun = Sun
night-article-moon = Moon
night-article-mercury = Mercury (planet)
night-article-venus = Venus
night-article-mars = Mars
night-article-jupiter = Jupiter
night-article-saturn = Saturn
night-article-uranus = Uranus
night-article-neptune = Neptune
night-star-kind-of-main = star
night-star-kind-of-subgiant = subgiant
night-star-kind-of-giant = giant
night-star-kind-of-supergiant = supergiant
night-star-colour-0 = blue
night-star-colour-1 = bluish white
night-star-colour-2 = white
night-star-colour-3 = yellow
night-star-colour-4 = orange
night-star-colour-5 = red
night-article-iss = International Space Station
night-article-tiangong = Tiangong space station
night-article-hubble = Hubble Space Telescope
night-object-kind-galaxy = Galaxy
night-object-kind-cluster = Star cluster
night-object-kind-globular = Globular cluster
night-object-kind-planetary = Planetary nebula
night-object-kind-nebula = Nebula
night-object-kind-remnant = Supernova remnant
night-object-kind-dark = Dark nebula
night-way-0 = N
night-way-1 = E
night-way-2 = S
night-way-3 = W
night-moon-name-0 = Io
night-moon-name-1 = Europa
night-moon-name-2 = Ganymede
night-moon-name-3 = Callisto
night-moon-name-4 = Mimas
night-moon-name-5 = Enceladus
night-moon-name-6 = Tethys
night-moon-name-7 = Dione
night-moon-name-8 = Rhea
night-moon-name-9 = Titan
night-moon-name-10 = Iapetus
night-moon-name-11 = Miranda
night-moon-name-12 = Ariel
night-moon-name-13 = Umbriel
night-moon-name-14 = Titania
night-moon-name-15 = Oberon
night-moon-name-16 = Triton
night-moon-name-17 = Phobos
night-moon-name-18 = Deimos
night-moon-name-19 = Hyperion
night-moon-name-20 = Phoebe
night-moon-name-21 = Pan
night-moon-name-22 = Daphnis
night-moon-name-23 = Atlas
night-moon-name-24 = Prometheus
night-moon-name-25 = Pandora
night-moon-name-26 = Epimetheus
night-moon-name-27 = Janus
night-moon-name-28 = Telesto
night-moon-name-29 = Calypso
night-moon-name-30 = Helene
night-moon-article-0 = Io (moon)
night-moon-article-1 = Europa (moon)
night-moon-article-2 = Ganymede (moon)
night-moon-article-3 = Callisto (moon)
night-moon-article-4 = Mimas
night-moon-article-5 = Enceladus
night-moon-article-6 = Tethys (moon)
night-moon-article-7 = Dione (moon)
night-moon-article-8 = Rhea (moon)
night-moon-article-9 = Titan (moon)
night-moon-article-10 = Iapetus (moon)
night-moon-article-11 = Miranda (moon)
night-moon-article-12 = Ariel (moon)
night-moon-article-13 = Umbriel
night-moon-article-14 = Titania (moon)
night-moon-article-15 = Oberon (moon)
night-moon-article-16 = Triton (moon)
night-moon-article-17 = Phobos (moon)
night-moon-article-18 = Deimos (moon)
night-moon-article-19 = Hyperion (moon)
night-moon-article-20 = Phoebe (moon)
night-moon-article-21 = Pan (moon)
night-moon-article-22 = Daphnis (moon)
night-moon-article-23 = Atlas (moon)
night-moon-article-24 = Prometheus (moon)
night-moon-article-25 = Pandora (moon)
night-moon-article-26 = Epimetheus (moon)
night-moon-article-27 = Janus (moon)
night-moon-article-28 = Telesto (moon)
night-moon-article-29 = Calypso (moon)
night-moon-article-30 = Helene (moon)

kml-google-earth-none = No places of Google Earth Pro were found on this computer. Export My Places there as a KML or KMZ file and open that.
kml-taken-title = Taken Over
kml-came-places = 
    { $count ->
        [1] { $count } placemark
       *[other] { $count } placemarks
    }
kml-came-paths = 
    { $count ->
        [1] { $count } path or polygon
       *[other] { $count } paths and polygons
    }
kml-came-pictures = 
    { $count ->
        [1] { $count } picture on the ground
       *[other] { $count } pictures on the ground
    }
kml-came-tours = 
    { $count ->
        [1] { $count } tour
       *[other] { $count } tours
    }
kml-came-links = 
    { $count ->
        [1] { $count } network link
       *[other] { $count } network links
    }
kml-came-folders = 
    { $count ->
        [1] { $count } folder
       *[other] { $count } folders
    }
kml-taken-all = Everything in the file was taken over.
kml-left-heading = 
    { $count ->
        [1] { $count } entry was not taken over
       *[other] { $count } entries were not taken over
    }
kml-left-help = They stay in the file. Saving over it would drop them: use Save As.
kml-came-models = 
    { $count ->
        [1] { $count } 3D model
       *[other] { $count } 3D models
    }
kml-left-photos = 
    { $count ->
        [1] { $count } photo in the landscape
       *[other] { $count } photos in the landscape
    }
kml-came-photos = 
    { $count ->
        [1] { $count } photo in the landscape
       *[other] { $count } photos in the landscape
    }
kml-came-screen = 
    { $count ->
        [1] { $count } picture on the screen
       *[other] { $count } pictures on the screen
    }
kml-left-no-place = 
    { $count ->
        [1] { $count } text without a place
       *[other] { $count } texts without a place
    }
kml-left-broken = 
    { $count ->
        [1] { $count } entry that could not be read
       *[other] { $count } entries that could not be read
    }
kml-left-unnamed = Without a name
kml-left-more = …and { $count } more

addresses-title = Table with Addresses
addresses-columns = The address is in
addresses-columns-help = Click the columns in the order an address is written.
addresses-name = Name:
addresses-name-address = The address
addresses-slow = { $count } rows. OpenStreetMap’s search answers one address a second: about { $minutes } min. Answers are kept, so none is asked for twice.
addresses-left-out = { $count } more rows are left out: at most { $most } at once.
addresses-start = Look Up
addresses-progress = { $asked } of { $all } asked, { $found } found
addresses-stop = Stop and Keep What Was Found
addresses-found = { $count } places are in the folder “{ $folder }” in Places.
addresses-error = The search ended early: { $error }
addresses-open = { $count } rows were not asked for. Start again: what is known is not asked for twice.
addresses-missing = Not found ({ $count }):

fly-help = ↑ ↓ stick (↓ pulls the nose up) · ← → bank · A D rudder · Page Up/Down power · F V flaps · Space pause · R again · H hides this
fly-help-runway = Page Up: full power. Pull up (↓) at about 1.2 times the stalling speed. A D steer on the ground, B brakes.
fly-crashed = It crashed. R starts again.
fly-paused = Paused. Space goes on.
fly-light = Light aeroplane
fly-jet = Jet
fly-from-runway = From a Runway
fly-from-air = In the Air
fly-looks-for-runway = Looking for a runway around here…
fly-no-runway = No runway was found within 20 km. Come closer to an airport, or start in the air.
fly-speed = Speed
fly-height = Height
fly-over-ground = { $height } over the ground
fly-throttle = Power { $percent } %
fly-flaps = Flaps { $now } of { $most }
fly-stall = STALL: nose down, more power
