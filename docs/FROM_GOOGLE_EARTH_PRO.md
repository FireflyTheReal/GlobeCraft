# Coming from Google Earth Pro

Google ends the downloads of Google Earth Pro on 25 June 2027; installed copies keep working
([Google's notice](https://support.google.com/earth/answer/168344)). This page tells where things
are in GlobeCraft, and what is different or missing.

## Bring your places

**File › Google Earth's Places** opens a copy of everything in Google Earth Pro's My Places on the
same computer: folders, placemarks with their icons and styles, paths, polygons, pictures on the
ground, 3D models, photos standing in the landscape, pictures fixed to the screen, tours and network
links. A window then tells how much came and names what did not. Google Earth's own file is only read.

From another computer: in Google Earth Pro, right-click My Places, Save Place As, and open the KMZ
file here with **File › Open KML**.

Not read: photos cut into thousands of tiles for a server. They stay in the file as long as you do not
save over it. On 3D models a picture's see-through parts are drawn as if they were not.

## Where things are

| In Google Earth Pro | In GlobeCraft |
| --- | --- |
| Search panel | The search box at the top, or Ctrl+K (⌘K) for every command |
| Placemark, path, polygon | Explore › Places; paths and polygons with the ruler, kept as places |
| Image overlay | Explore › Picture on the Ground |
| 3D model | Explore › Places › 3D Model: COLLADA (`.dae`), binary glTF (`.glb`) or a KMZ file with one; turned, scaled and raised in the Places pane |
| Photo in the landscape | Taken over from KML; Show the Photo opens it in the photo viewer |
| Ruler: line, path, polygon | Explore › Ruler; Close Shape gives the area, and Volume the earth in it |
| Elevation profile | Elevation Profile, for the ruler's line |
| Viewshed | Viewshed, for a placemark |
| Historical imagery | Map › Wayback: Esri's releases since 2014, two of them side by side |
| Sunlight and time slider | The timeline at the bottom, with the terrain's shadows |
| Street View | The figure under the navigator, or right-click › Street View Here |
| Record a tour, Movie Maker | Explore › Tour; Export Tour Movie |
| Save Image, Print | Screenshot, or Poster with title, legend and scale (PNG, PDF) |
| Sky, Moon, Mars | Space › Night Sky, and the worlds with their own maps and places |
| Layers | The Layers pane, and Data Sources for a library of open data |
| Network link | Network Link, refreshed as often as you say |
| Import of Shapefiles and tables | Drop a Shapefile (`.shp` or its ZIP), GeoPackage, CSV with coordinates, GPX or GeoJSON on the window |
| Addresses from a table | Drop a CSV with addresses on the window, or Explore › Places › Address Table: one address a second, 1,000 rows at most |
| Flight simulator | Explore › Navigate › Flight Simulator: a light aeroplane or a jet, in the air or from a runway, with keys or a controller |

## What is different

- **Imagery.** Google's pictures and photographed 3D cities belong to Google and cannot be used here.
  GlobeCraft shows Esri's imagery and open sources, 3D buildings from open data (measured models
  where countries publish them) and terrain down to 1 m where there are surveys.
- **Street photos.** They come from Panoramax and, with a free key, Mapillary. Large parts of France,
  Belgium and the Netherlands are covered well, many other places little. A photo has a button that
  opens Google's Street View of the same spot in the browser. Your own photos can be added too.
- **Older pictures** go back to 2014, not to the 1930s.
- **Not there yet:** directions (0.12).
