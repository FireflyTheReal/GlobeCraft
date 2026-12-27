# Data Sources (formerly Add Data)

Every source GlobeCraft can show, ready to switch on, and the layers the user adds:
web maps and points and lines, next to GlobeCraft's own layers. Roadmap 2.1–2.4;
reworked 2026-11-29 (Julien: adding data is not needed, have it ready).

## Opening it

- Ribbon → Layers → My data → **Data Sources**, File → **Data Sources…**, Command
  Search, or Layers pane → My data (`ui.addData`, id kept for saved shortcuts).
- The assistant uses `data.add` with a library `preset`, or a `url` and its `kind`
  (`tiles`, `wms`, `arcgis`, `features`). Commands take web addresses only; files on this computer
  are added through the window.

## The window

| Tab | What it holds | Notes |
| --- | --- | --- |
| Sources | The built-in layers that download their data (terrain, buildings, street-level photos, roads, traffic, the live feeds), then the library (`user_data/presets.rs`) by category | One switch each. A built-in source's switch is its layer's (`layer.show`); a library source's adds its layer the first time (`data.add`), then shows or hides it (`data.show`). Licence, commercial use and longevity under each library source; a source that takes a key (traffic: TomTom; street photos: Mapillary, optional) has its key field in its row. `data-sources.yml` fetches a sample from each library source |
| Living Atlas | A search of Esri's ArcGIS Living Atlas of the World: its map and image services open to anyone (2026-12-22), each with its publisher, terms and page | `data.atlas` opens it with a search; Add is `data.add` with `kind` `arcgis`, which takes any public `MapServer` or `ImageServer` address. A service is asked first how it is drawn: its ready tiles where they are Web Mercator's, else a picture per tile, no finer than its pixels. Left out: services needing an account, and those that only hand out values (LERC tiles). Its legend is the service's own list |
| Services | Looks into a service or an open data portal for its layers (2026-12-27): an address of one's own, or one of nine listed (`user_data/services.rs`, `CATALOGUES`): HDX, GovData, data.gov.uk, Open Canada, NASA GIBS, swisstopo, Weather Canada, Earth Search, basemap.at | Reads WMS, WMTS, XYZ and TileJSON, ArcGIS folders with their map, image and feature services, OGC API Features, CKAN portals and STAC collections; each layer with its publisher and licence as the service tells them. **Look** opens a service that a portal names. `data.services` opens it with an address and words. Scenes of a STAC collection are asked for the part of the globe in view |
| Keys | Every service that takes a key | The same page as Settings → Keys |
| Web map (advanced) | XYZ or WMTS REST tiles; a WMS | Template placeholders: `{z}`, `{x}`, `{y}`, `{-y}` (TMS), `{bbox}` (EPSG:3857 metres, for WMS), `{date}` (yesterday, UTC). WMS: Load layers reads GetCapabilities. Test fetches the tile under 0°, 0° at level 2 |
| Points and lines (advanced) | GeoJSON, GPX, CSV from a file or URL | CSV finds `lat`/`latitude`/`y` and `lon`/`lng`/`longitude`/`x` columns and `,` `;` tab or `|`. A URL can reload every N minutes. Test reads it and counts points and lines |

KML and KMZ open into My Places (Open KML…, under the two forms).

## Layers pane

My data lists the layers top of the drawing order first: visibility, opacity, up and
down, zoom to the area (feature layers), remove, and the credit. Loading and errors show
under the layer. The list is saved as `user_layers` in `settings.json`.

## Drawing

- Web maps (`user_data/raster.rs`): tiles for the view, at most 8 downloads at a time
  and 384 tiles kept per layer; coarser loaded tiles stand in. All visible web maps are
  projected into one image (`weather::project_user_rasters`, 1,280 pixels wide, 640
  while dragging) drawn over the imagery and under the borders.
- Features (`user_data/vector.rs`): up to 2 million vertices; lines clipped to the view,
  points with names kept 70 points apart, at most 150 names per layer.

- Services that hand out their features in pages (OGC API Features, ArcGIS feature
  services) are read up to 30 pages far.

Limits: Web Mercator only (no polar views, no WMTS in another projection); GeoParquet and
Cloud-optimised GeoTIFF are not read.
