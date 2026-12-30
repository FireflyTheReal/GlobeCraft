# GlobeCraft for Android and iPad: privacy

GlobeCraft has no account, no analytics and no advertising. It collects nothing about
you and sends nothing to its authors.

## What leaves the device, and to whom

The app downloads map data straight from the services that publish it. Each request
carries your device's network address, as any web request does, and the place being
viewed (a tile's position).

| Data | Service | Sent |
|---|---|---|
| Satellite imagery | Esri (server.arcgisonline.com) | the tiles in view |
| Topographic map | OpenTopoMap | the tiles in view |
| Relief | Mapterhorn | the tiles in view |
| Borders, names, roads, places of interest | GlobeCraft's archives on GitHub | the tiles in view |
| Night lights | NASA GIBS | the tiles in view |
| Search | Nominatim (OpenStreetMap) | the words you search for |
| Space station orbit | CelesTrak | nothing but the request |
| Aircraft, routes and airport boards | ADSB.lol, The OpenSky Network | the area in view, the flight or airport picked |
| Ships | Open Waters AIS (Digitraffic when it fails) | the tiles in view, the ship picked |
| Satellites | CelesTrak | nothing but the request |
| 3D buildings and trees | Overture Maps and national mapping agencies | the tiles in view |
| Wind, temperature, pressure, lightning, aurora | NOAA (EUMETSAT with your key) | nothing but the request |
| Tropical cyclones | GDACS | nothing but the request |
| Webcams and street-level photos | each camera's or photo's own service | the area in view, the picture picked |
| Your own street photos, only if you send them | Panoramax (panoramax.openstreetmap.fr) | the photos with everything the camera wrote into them, under your account there |
| Everything under Sea, Hazards and Earth data | the service named with the layer | the tiles in view |
| Light pollution, for its map and the night sky | GlobeCraft's archive on GitHub | the tiles in view, or the one you stand on (about 300 km wide) |
| What a star is, picked in the night sky | Wikipedia in your language | the title of its article |
| Other worlds' maps and heights | NASA (trek.nasa.gov), Esri (astro.arcgis.com), GlobeCraft's archives on GitHub | the tiles in view |
| Comets, in the night sky and the solar system | NASA/JPL Small-Body Database | nothing but the request; the comet picked |
| Clouds | Matt Eason's Live Cloud Maps | nothing but the request |
| Rain radar | RainViewer | nothing but the request |

A layer's service is contacted only while that layer is on. The full list, with every
address, is in [the network policy](../docs/NETWORK_POLICY.md). A key you enter under
Settings goes only to the service it is for.

## The camera

The mountain view shows the camera's picture under the mountains' outlines, and the night
sky shows it behind the stars if you switch that on. The app asks for the camera the first
time you do either. The picture is only shown: it is never
saved, looked into or sent.

## Your own street photos

Photos you add under "My own photos" are copied into the app and stay there. The app asks
to see where they were taken, to put them on the map. Nothing of them leaves the phone
unless you connect a Panoramax account, say that the photos are yours to publish and send
them. Panoramax then publishes them for everybody under CC BY-SA 4.0, with faces and number
plates blurred. The account's token is kept on the phone until you disconnect it.

## Your location

The app asks for your location only when you tap My Location or open the mountain view or the night sky. It is used on the device
to put you on the globe, to draw the mountains and the stars round you, to work out when the space station passes over you, and to turn
the compass's magnetic north into true north. It is
never sent anywhere: the pass prediction runs on the device from CelesTrak's published
orbit. Search results do not use your location.

## Motion sensors

The compass and the motion sensors are read only while "the map turns with your phone",
"Look around with your phone" or the cardboard viewer is on, and only on the device.

## Files

KML and KMZ files you open are read on the device and kept in the app's cache. The
places you save stay in the app's own folder. The
run log (renderer, frame times, download errors) stays on the device until you share
it yourself from Settings. Pictures and links you share go only where you send them.

## Storage

Downloaded tiles are kept in the app's own storage (2 GB by default) so places you
visited load quickly and work offline. Removing the app removes them.
