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
| Borders and names | GlobeCraft's archives on GitHub | the tiles in view |
| Night lights | NASA GIBS | the tiles in view |
| Search | Nominatim (OpenStreetMap) | the words you search for |
| Space station orbit | CelesTrak | nothing but the request |
| Aircraft | ADSB.lol, The OpenSky Network | the area in view |
| Clouds | Matt Eason's Live Cloud Maps | nothing but the request |
| Rain radar | RainViewer | nothing but the request |

## Your location

The app asks for your location only when you tap My Location. It is used on the device
to put you on the globe and to work out when the space station passes over you. It is
never sent anywhere: the pass prediction runs on the device from CelesTrak's published
orbit. Search results do not use your location.

## Motion sensors

The compass and the motion sensors are read only while "the map turns with your phone"
or "Look around with your phone" is on, and only on the device.

## Files

KML and KMZ files you open are read on the device and kept in the app's cache. The
places you save stay in the app's own folder. The
run log (renderer, frame times, download errors) stays on the device until you share
it yourself from Settings. Pictures and links you share go only where you send them.

## Storage

Downloaded tiles are kept in the app's own storage (2 GB by default) so places you
visited load quickly and work offline. Removing the app removes them.
