# GlobeCraft: Elevation, LiDAR & 3D Sources Beyond Mapterhorn

Compiled Nov–Dec 2026 (ten research rounds plus hands-on endpoint checks). Live doc: https://claude.ai/artifact/NMdy454JdqtiVEM9NRvU6W

## Every country: Europe A–L

This section lists every source found across all research rounds. "Not researched" means nothing was checked, so Mapterhorn's GLO‑30 stays your best known option.

| Country | Mapterhorn | Sources found | Access / endpoint | Licence |
| --- | --- | --- | --- | --- |
| Albania | 30 m | ASIG MDT 2015–2017: 2 m DTM + DSM + contours, national; "MDT 3D" layer | WMTS `geoportal.asig.gov.al/service/wmts?request=GetCapabilities`; viewer `geoportal.asig.gov.al/map/` | "Copyright": confirmed not open: licence field "copyright", data behind CAS / e-Albania login |
| Andorra | 30 m | Datasets exist (TechnicalGIS: restricted) | — | Not open |
| Austria | 1 m (Burgenland 5 m) | BEV ALS-DGM Höhenraster 1 m DTM + DSM, national, ±0.5 m; Tirol 0.5 m DGM + DOM; Oberösterreich 0.5 m DGM/DOM; Salzburg 1 m; Kärnten only 5 m open. BEV COGs: 50 km tiles, EPSG:3035, annual (2019, 2023+), index data.bev.gv.at/download/ALS/ALS\_Kacheluebersicht.zip. Vienna: 1 m DGM, 0.5 m DOM, LOD2.1 roof model for \~200,000 buildings (CC BY 4.0, "Datenquelle: Stadt Wien - data.wien.gv.at", wien.gv.at/MA41datenviewer/public/). basemap.at: 1 m hillshade only, no open 3D terrain | BEV whole-Austria COG download (annual mosaic); Tirol GeoTIFF per 1:2,000 sheet + "Gelände Tirol" REST/WMS/WCS | CC BY 4.0 (BEV, OÖ, Salzburg); Tirol free |
| Belarus | 30 m | Nothing open; state-controlled | — | None known |
| Belgium: Flanders | 1 m | DHMV II 1 m/5 m DTM + DSM, 25 cm hillshade, raw LAZ (2013–15); 3D GRB LOD1 buildings (2016, WMS geo.api.vlaanderen.be/3DGRB/wms) | WCS `geo.api.vlaanderen.be/el-dtm/wcs`, `geo.api.vlaanderen.be/el-dsm/wcs`, `geo.api.vlaanderen.be/DHMV/wcs` | Modellicentie Gratis Hergebruik v1.0; credit "Bron: Digitaal Vlaanderen" |
| Belgium: Wallonia | 0.5 m | SPW LiDAR 2021–22: 0.5 m MNT (DTM), 0.5/1 m MNS (DSM), classified LAZ per province; photogrammetric MNS 0.5 m (2022). Download/Atom: geoservices.wallonie.be/geotraitement/spwdatadownload/get/\<uuid> (MNT a004e570-99d6-4fe5-b83d-49b774409278, MNS 5a4c28fe-d30c-493e-861e-a80ebc703b64, LAZ ab14b035-c9b0-4c79-a2b6-36811fca96a1), EPSG:3812/31370 — CC BY 4.0, "Source : Service public de Wallonie (SPW)" | — | — |
| Belgium: Brussels | 0.5–1 m | UrbIS 3D Constructions: 3D buildings + structures (solids/faces), EPSG:31370, monthly, Atom feed on datastore.brussels — CC0. 1 m UrbIS DTM (WMS Urbis:Altitude2019) reported CC0, unverified | — | — |
| Bosnia & Herzegovina | 30 m | FBiH: FGU DMR 5 m (2012, entity-wide); LiDAR DTM 1 m in river corridors (2018, 3,288 km²). Republika Srpska: nothing open | FGU geoportal WMS/WCS (endpoint unconfirmed) | Confirmed view-only: "no restriction on public viewing", site "all rights reserved"; katastar.ba/servisi lists the 5 m DEM WMS/WCS per municipality but publishes no URLs (login/registration on the page; checked 4 Dec 2026) |
| Bulgaria | 30 m | Ministry of Defence sells DEMs ≥10 m (service no. 941); AGKK publishes none | Paid order | Paid |
| Croatia | 30 m | DGU INSPIRE Elevation ATOM, 84 GeoTIFF tiles, likely 25 m grid; 2022–23 LiDAR 1 m DMR (DTM) + DMP (DSM) for a fee; Zagreb DMR 2012 WMS | ATOM `geoportal.dgu.hr/services/atom/el-cov/xml`; 1 m via request/registered WMS; `geoportal.zagreb.hr/Public/TopoDMR_Public/MapServer/WMSServer` | ATOM open (high-value dataset); 1 m paid/registration |
| Cyprus | 1 m | DLS e-service (Jan 2026): DTM, DSM, contours, buildings | `portal.dls.moi.gov.cy` | Closed: authorised users only, 1 GB/day, price list €17/km² + VAT, no reuse licence |
| Czechia | 5 m | DMR5G 2 m DTM; DMP1G DSM (100% since 2016); GrayscaleHillshade WMS; cached 3D variant | `ags.cuzk.gov.cz/arcgis2/rest/services/dmr5g/ImageServer`, `.../dmp1g/ImageServer`, `ags.cuzk.gov.cz/arcgis/rest/services/3D/dmr5g/ImageServer`; Float32, EPSG:5514, Bpv; max 15000×4100 px | CC BY 4.0 |
| Denmark | 0.4 m | DHM Terræn + Overflade (DSM) 0.4 m; point cloud; QuickDHM; depth model 2024 with shading | Dataforsyningen downloads + services; OGC API `api.dataforsyningen.dk/ogcapi/features/elevation_inspire` | Open (verify) |
| Denmark: Faroe | 10 m | 2 m elevation dataset, 100% coverage (TechnicalGIS) | Lead: Umhvørvisstovan | Open (credit Umhvørvisstovan) via foroyakort.fo, but the 2 m DSM is ArcticDEM-derived and the DTM is 10 m: no real upgrade |
| Denmark: Greenland | 2 m | ArcticDEM v4.1 2 m DSM | See Polar | CC BY 4.0 |
| Estonia | 1 m | 1 m DTM WCS; LoD1 + LoD2 for all 800,000+ buildings | `teenus.maaamet.ee/ows/wcs-dtm`; CityGML, GDB, OBJ, SLPK on the Maa- ja Ruumiamet geoportal | Open (CC BY 4.0 equivalent) |
| Finland | 2 m | NLS Laserkeilausaineisto 0,5 p: classified point clouds 2008–2019 and 2020– (thinned from 5 p/m²), 3×3 km LAZ, EPSG:3067; full 5 p/m² at €0.026/km² | NLS file service; mirror `nic.funet.fi/index/geodata/mml/laserkeilaus/` | CC BY 4.0 (0.5 p); 5 p paid |
| France | 5 m; 0.5/1 m partial | LiDAR HD MNT, MNS, MNH 0.5 m; hillshade WMTS; classified COPC point clouds | WMS-R `data.geopf.fr/wms-r`; COPC `data.geopf.fr/telechargement/download/LiDARHD-NUALID/...copc.laz` (CORS \*, Range); index `.../lidarhd_fxx_ept/vpc/index.vpc` | Licence Ouverte 2.0 |
| Germany | 1 m; BW 0.25 m | basemap.de LoD2 3D Tiles; Schummerung hillshade WMTS (5 m DGM5); state LoD2 open data | `sgx.geodatenzentrum.de/gdz_basemapde_3d_gebaeude/lod2_4326_null.json` (+ `_dgm5`, 3857, 4326); `sgx.geodatenzentrum.de/wmts_basemapde/1.0.0/WMTSCapabilities.xml` | CC BY 4.0 / dl-de/by-2.0; states vary |
| Greece | 30 m | Ktimatologio 2 m DTM (with LSO25 orthophotos) and older 5 m DEM: free to the public sector only; nothing on data.gov.gr | — | None known |
| Hungary | 30 m | Veszprém 25 m free only; DDM5 5 m paid | Lechner data portal | Paid |
| Iceland | 10 m | ÍslandsDEM v1.0: 2 m corrected ArcticDEM mosaic (within 3 m horizontal, 1 m vertical; tiles at atlas.lmi.is/mapview/?application=DEM, LMÍ free-data terms); glacier LiDAR 2007–12; raw ArcticDEM 2 m | LMÍ; PGC | CC BY 4.0 |
| Ireland | 30 m | GSI LiDAR DTM/DSM 0.13–2 m, patchy; hillshade ArcGIS layers | data.gov.ie | CC BY 4.0 |
| Italy: national | 10 m | MASE PST 1 m DTM + DSM (\~half of Italy); IRPI‑CNR HR‑DTM 5 m (low value) | `sim.mase.gov.it` cart | CC BY 4.0 |
| Italy: South Tyrol | 2.5 m | 0.5 m DTM (\~1,480 km²) | WCS `geoservices9.civis.bz.it/geoserver/ows`, coverage `p_bz-Elevation__DigitalTerrainModel-0.5m` | CC0 |
| Italy: Trentino | 5 m | 0.5 m DTM | ESRI ASCII at `siatservices.provincia.tn.it/stemdata/2014_lidar_dtm_asc/` | CC BY 4.0 |
| Italy: Emilia‑Romagna | 10 m | 0.5 m DTM (2022–26) | WCS `servizigis.regione.emilia-romagna.it/wcs/dtmrer2023_24` | CC BY 4.0 |
| Italy: Friuli VG | 10 m | 1 m DTM | `irdat.regione.fvg.it` | IODL 2.0 |
| Italy: Sardinia | 1 m partial | 1 m DTM mosaic | WCS `webgis.regione.sardegna.it/geoserverraster/ows` | CC BY 4.0 |
| Italy: Tuscany | 10 m | 1 m river DTM (MASE); 2019–21 1 m DTM/DSM | MASE WMS; Regione Toscana | 2019–21 CC BY‑NC‑SA: avoid |
| Italy: Valle d'Aosta | 2 m | DTM/DSM 2005 at 0.5 m (6% of the region, river corridors); DTM/DSM 2008 at 2 m (rest); aggregated 2 m (whole region); DTM 2022 Dora Baltea; EPSG:23032 orthometric + WGS84 ellipsoidal versions. Download mappe.regione.vda.it/pub/geonavitg/geodownload.asp?carta=DTM05 \| DTM08 \| DTM0508 \| DTM2022\_DORA, no registration. CC BY | Regional download | Verify |
| Italy: other regions | 2–10 m | Veneto: PST-A 1 m DTM/DSM in river corridors (2008–10, 2014/16), CC BY 4.0, WMS wms.pcn.minambiente.it/ogc?map=/ms\_ogc/WMS\_v1.3/servizi-LiDAR/LIDAR\_VENETO.map (rendered; TIFF listed on data.europa.eu); Regione Veneto 5 m LiDAR-derived DTM over most of the region (idt2.regione.veneto.it, no registration, IODL 2.0 portal default). PST-A per-region WMS confirmed (CC BY 4.0, river/coastal corridors only, 2008–13): LIDAR\_ABRUZZO, LIDAR\_VENETO, LIDAR\_EMILIA\_ROMAGNA (1x1 + 2x2), LIDAR\_LOMBARDIA, LIDAR\_LIGURIA, LIDAR\_PIEMONTE, LIDAR\_SARDEGNA, LIDAR\_TOSCANA (1x1), LIDAR\_FRIULI\_VENEZIA\_GIULIA (2x2 DSM); layers EL.LIDAR.\<REGION>.<1x1\|2x2>.\<DTM\|DSM\_FIRST\|DSM\_LAST>; Sicily + Calabria (Capo Rizzuto only) 4 m land-sea DTM (AMP\_LiDAR\_Multibeam\_Sicilia.map / \_Calabria.map; Sicily surveyed 2012, CC BY 4.0 confirmed). Same PST-A family also confirmed for LIDAR\_LAZIO, \_CAMPANIA, \_PUGLIA, \_CALABRIA, \_MARCHE, \_BASILICATA, \_MOLISE, \_UMBRIA (+ 2014 layers), \_VALLE\_DAOSTA (1 m rivers; Calabria and Puglia rivers order I–IV; 2 m coastal strip; tile index WMS QU\_Lidar.map; also ArcGIS MapServers e.g. pcn.minambiente.it/arcgis/rest/services/dtm/LiDAR\_Lazio/MapServer). The WMS is preview only (live test 4 Dec 2026: FORMAT=image/tiff returns 3-band 8-bit RGB, not heights); real 1 m heights come as GeoTIFF (EPSG:4326) from sim.mase.gov.it/portalediaccesso/mappe/#/viewer/new (free, no registration documented, ZIP per selected area; old e-mail/payment procedure obsolete; new portal sim.mase.gov.it/pst/ with expanded coverage since 10 Nov 2026). Credit "© Ministero dell'Ambiente e della Sicurezza Energetica – Geoportale Nazionale, CC BY 4.0". Regional extras: Basilicata 5 m LiDAR DTM + DSM (RSDI WMS rsdi.regione.basilicata.it/rbgeoserver2016/maps\_dtm/EL.ElevationGridCoverage/wms, IODL 2.0); Napoli metro (CMN) 1 m DTM + DSM (\~4 pts/m², 15 cm vertical, 2009–12; 5,451 ESRI ASCII tiles of 500×500 m at sit.cittametropolitana.na.it/downloads.php, server has an incomplete SSL chain), CC BY-SA 4.0: keep in a separate archive; Campania MASE 1 m DTM and 4 m land-sea DTM (AMP\_LiDAR\_Multibeam\_Campania.map, 2012–14) confirmed CC BY 4.0; Puglia \~8 m CTR-derived DTM (sit.puglia.it, IODL 2.0, not LiDAR); Calabria 5 m DTM (2007–08 flight, bicubic resample) via FTP geoportale.regione.calabria.it DTM5X5, IODL 2.0 by site default; Lazio 5 m photogrammetric DTM 2002–03 (DXF, EPSG:3004), CC BY 4.0, geoportale.regione.lazio.it/cartografia/2002\_2003\_DTM\_5MT\_DXF/ (weak upgrade); Molise, Marche, Umbria MASE only | — | — |
| Kosovo | 30 m | AKK DEM + DSM for whole territory (2022) | Geoportal view/order | Not open |
| Latvia | 20 m | Open: LAS point cloud + 20 m DTM. Paid: 5 m DTM, 1 m DTM/DSM (confirmed July 2025) | LĢIA | Build your own 1 m DTM from the open LAS |
| Liechtenstein | 30 m | swissSURFACE3D; swisstopo terrain covers it | `3d.geo.admin.ch` | swisstopo OGD |
| Lithuania | 30 m | NŽT DTM‑LT 1 m (TechnicalGIS: restricted) | HNIT-Baltic ImageServer | Confirmed non-commercial and ArcGIS-only, no redistribution; raw 2025 LAZ (2.3 TB, partial) on request under state rules |
| Luxembourg | 0.5 m | BD-L-Lidar2024: >30 pts/m² colourised classified point cloud (126 billion points), MNT + MNS COG, hillshade; LiDAR 2019 0.5 m MNS; trees and power lines. COG: download.data.public.lu/resources/bd-l-lidar2024-releve-3d-du-territoire-luxembourgeois/20241223-093912/MNS\_Lidar2024.tif; potree viewer — CC0 | — | — |

## Every country: Europe M–Z

| Country | Mapterhorn | Sources found | Access / endpoint | Licence |
| --- | --- | --- | --- | --- |
| Malta | 30 m | Planning Authority 1 m DTM + DSM from LiDAR (2012, 2018) | WCS `malta.coverage.wetransform.eu` | CC BY‑NC‑ND 4.0: do not redistribute |
| Moldova | 30 m | AGCC/INGEOCAD DTM 2021, southern zone, photogrammetric (0.5 m accuracy, 2 m in forest) | WMS `geodata.gov.md/geoserver/DTM/wms`, layer `DTM:DTM_2021_Sud` | "No limitations to public access"; raw licence unconfirmed |
| Monaco | 30 m | Covered by IGN LiDAR HD (France) | IGN as France | Licence Ouverte 2.0 |
| Montenegro | 30 m | DTM on geoportal WMS | Download only by in-person authorisation (eUprava service 494), fees | Paid / request |
| Netherlands | 5 m partial; Caribbean 0.5 m | AHN4 0.5 m DTM + DSM; AHN5/6; AHN COPC; 3D BAG; Kadaster 3D Basisvoorziening via OGC API 3D GeoVolumes api.pdok.nl/kadaster/3d-basisvoorziening/ogc/v1 (quantized-mesh DTM full download 12.23 GB; 3D Tiles \~73 GB on request; CityJSON; DSM point clouds 20/8 cm); no open photo-textured national mesh | WCS `service.pdok.nl/rws/ahn/wcs/v1_0` (`dtm_05m`, `dsm_05m`) or `.../rws/actueel-hoogtebestand-nederland/wcs/v1_0`; PDOK Atom COGs; AHN Dataroom; `data.3dbag.nl/v20250903/cesium3dtiles/lod22/tileset.json` | AHN CC0; 3D BAG, Kadaster CC BY 4.0 |
| North Macedonia | 30 m | AKN 20 m ASCII DEM sold per 1:25,000 sheet (205 sheets); LiDAR portal with sample DTM/DSM/point-cloud tiles only ("will be publicly available") | `aknlidarappprod.katastar.gov.mk` | Paid; LiDAR pending |
| Norway | 1 m | NDH 1 m DTM; DTM WCS; DOM (surface) WCS; NHM DOM WCS | `wcs.geonorge.no/skwms1/wcs.hoyde-dtm_somlos`, `.../wcs.hoyde-dom_somlos`, `.../wcs.hoyde-dom-nhm-25833` | CC BY 4.0 |
| Norway: Svalbard | 20 m | ArcticDEM v4.1 2 m DSM | See Polar | CC BY 4.0 |
| Poland | 5 m; 1 m partial | NMT 1 m DTM; NMPT DSM; ShadedRelief WMTS/WMS | WCS `mapy.geoportal.gov.pl/wss/service/PZGIK/NMT/GRID1/WCS/DigitalTerrainModelFormatTIFF`; DSM `.../NMPT/GRID1/WCS/DigitalSurfaceModel`; WMTS `.../NMT/GRID1/WMTS/ShadedRelief`; EPSG:2180; send a User-Agent | CC BY 4.0 |
| Portugal (mainland) | 0.5 m partial | DGT LiDAR 2024–25: 0.5 + 2 m DTM and DSM; LAZ 10 pts/m² RGB+NIR; \~90% released | `cdd.dgterritorio.gov.pt` (\~200 km² per download) | Unrestricted open data |
| Portugal: Madeira, Azores | 10 m / 30 m | Madeira: 5 m photogrammetric DTM 2018/19, whole archipelago (RMSE 0.15 m), irig-storage.madeira.gov.pt/irig-catalogo/mdt\_5m.zip (MDT\_2m.zip checked 4 Dec 2026: one uncompressed 513 MB MDT\_2m.tif in a 460 MB zip, 2 m pixels per its .tfw, UTM zone 28N origin 287862 E / 3666228 N, nodata −999; same CC BY 4.0 record. mdt\_5m.zip holds separate Madeira, Porto Santo, Desertas and Selvagens TIFFs); 10 m WCS geoservices.madeira.gov.pt/geoserver/EL\_modelodigitalterreno\_madeira10m/wcs; CC BY 4.0. Azores: 0.5 m satellite DTM (2020, VRICON) — commercial use forbidden, so not usable | — | — |
| Romania | 0.5 m partial | LAKI MNT \~30,000 km² free (Arad, Bihor, Hunedoara, Alba) | `geoportal.ancpi.ro` (ASCII, EPSG:3844, link by e-mail) | Free, terms unclear |
| Russia | 30 m | Nothing open; Arctic: ArcticDEM 2 m | PGC | CC BY 4.0 (Arctic only) |
| San Marino, Vatican | 30 m | Inside Italian mosaics; Sonny's DTM for Italy includes them at \~1″ (marginal) | sonny.4lima.de | CC BY 4.0 |
| Serbia | 30 m | RGZ DMT 5/10/25 m national; 1 m LiDAR DMT for Tisa floodplain (\~2,920 km², 2012) | RGZ order | Paid (state fees) |
| Slovakia | 1 m | ÚGKK DMR 5.0 (DTM) + DMP 1.0 (DSM) 1 m, national (2017–23); DMR 6.0 / DMP 2.0 0.5 m for completed lots (2022–26); classified point clouds | Government cloud ZIPs; ZBGIS MAPKA export (2–4 km²); point clouds by order form | CC BY 4.0 |
| Slovenia | 0.5 m | CLSS 2023–25: whole country rescanned — classified point cloud (GKOT), DMR, DMP, hillshades; older LSS 2011–15 (1 m DMR, LAZ) | `clss.si` (no registration); eVode `gis.arso.gov.si/evode/` | GURS: Creative Commons 4.0, commercial use with attribution |
| Spain | 2 m; 0.5 m partial | 3rd coverage 0.5 m MDT + MDS COG; RGBI LAZ ≥5 pts/m²; older RGB LAZ; MDT WCS; IGN Terrain-RGB XYZ (z15) + quantized-mesh (coarser) | CNIG download centre; INSPIRE WCS; community COPC mirror (Flai) | CC BY 4.0 |
| Spain: regions | — | Catalonia (ICGC): 0.5 m DTM 2021–23 + 8 pts/m² LAZ; Barcelona AMB 25 cm DTM + DSM (2022); coastal DTM/DSM 0.5/1 m; MET-2/5/15; visors.icgc.cat/appdownloads, datacloud.icgc.cat (EPSG:25831); CC BY 4.0. Basque Country (geoEuskadi): 1 m MDT, MDS, MDEH + LAZ (2008/2012/2017, annual updates); WCS www.geo.euskadi.eus/geoeuskadi/services/U11/WCS\_KARTOGRAFIA/MapServer/WCSServer, downloads www.geo.euskadi.eus/lidar/DatosDescarga/; CC BY (credit "Eusko Jaurlaritza / Gobierno Vasco. geoEuskadi"). Navarra (IDENA): 2 m MDT/MDS 2024 (possible 50 cm 2017 layer); WCS idena.navarra.es/ogc/wcs, filescartografia.navarra.es/6\_MDE/; CC BY 4.0. Valencia (ICV): 1 m MDT, MDS, MDSn, MDSE (buildings), MDSV (vegetation) from LiDAR 2015–17, 32-bit GeoTIFF per MTN50 sheet (EPSG:25830), descargas.icv.gva.es + WMS terramapas.icv.gva.es; CC BY 4.0 (credit "Producto derivado de LiDAR-PNOA 2017 CC-BY 4.0 scne.es"). Andalusia (REDIAM): 2 m MDT + MDS 2014–15 + LAZ; CC BY 4.0. Galicia (IET/Xunta): LiDAR LAS + rasters at mapas.xunta.es/visores/descargas/; checked 4 Dec 2026: the IET download viewer links straight to files with no licence step, and the 2015–16 LiDAR tiles are PNOA files (PNOA\_2015\_GAL-W\_…\_ORT-CLA-COL), so CNIG's CC BY 4.0 applies; safest to take them from CNIG directly. Canaries (GRAFCAN): 2.5 m LiDAR model view-only WMS idecan1.grafcan.es/ServicioWMS/MTL, downloads paid and non-redistributable (use CNIG). CNIG now also lists MDT01 and MDT50cm. Madrid: CNIG MDT 0.5 m COG (3rd coverage, provisional v1, CC BY 4.0 compatible, credit "MDT50cm-cob3 \[year\] CC-BY 4.0 scne.es"); IDEM Elevaciones WMS idem.comunidad.madrid/geoidem/Elevaciones/wms (CC BY 4.0, "Fuente de los datos: Comunidad de Madrid"); LiDAR 2016 1.6 pts/m²; Cesium 3D viewer idem.madrid.org/visor/3D/ (municipal models view-only). Madrid city LOD2 3D buildings (SLPK/I3S; Multipatch, OBJ, FBX by district; EPSG:25830; 2025) at geoportal.madrid.es/fsdescargas/IDEAM\_WBGEOPORTAL/CARTOGRAFIA/CARTOGRAFIA\_ACTUALIZADA/3D\_EDIFICACIONES\_CONSTRUCCIONES/I3S\_SLPK/MODELADO\_3D\_MADRID.zip, no registration, datos.madrid.es terms (CC BY 4.0, confirmed on datos.madrid.es). Balearics: SITIBSA LiDAR 2014 is tariff/contract-only, use CNIG. Catalonia streaming: quantized-mesh geoserveis.icgc.cat/servei/catalunya/icgc5m/terrenys/ (also icgc2m), terrain-RGB geoserveis.icgc.cat/servei/catalunya/contextmaps-terreny-5m-rgb/wmts/{z}/{x}/{y}.png, "©ICGC, CC-BY"; 3D buildings in Referencial topogràfic territorial v1.0 (GeoPackage 3D, CC BY 4.0); no public 3D Tiles; beta LOD1 GeoJSON tiles betaserver.icgc.cat/lod/edificis\_sencers\_cat\_LEVELS\_14-16\_MERCATOR/GEOJSON/{z}/{x}/{y}.geojson (unstable) | — | — |
| Sweden | 1 m | Markhöjdmodell 1 m DTM COG via STAC; Laserdata skog point cloud; Laserdata NH (licensed); Ythöjdmodell DSM (ordered) | STAC `api.lantmateriet.se/stac-hojd/v1` (`dtm-cog`); data `dl1.lantmateriet.se/hojd/data`; free Geotorget order | 1 m DTM CC BY 4.0 (per STAC); laser skog CC0 |
| Switzerland | 2 m; 0.5 m partial; Zürich 0.25 m | Quantized-mesh terrain; swissBUILDINGS3D; swissTLM3D; vegetation 3D; swissSURFACE3D point cloud | `3d.geo.admin.ch/ch.swisstopo.terrain.3d/v1/layer.json`; `.../ch.swisstopo.swissbuildings3d.3d/v1/tileset.json`; `.../ch.swisstopo.vegetation.3d/v1/tileset.json` | swisstopo OGD |
| Ukraine | 30 m | No open DEM: Derzhgeokadastr lists the DEM as a core NSDI dataset (2020 NSDI law) but offers no download or WMS; wartime geodata restrictions likely; TechnicalGIS atlas: none known | — | None known |
| UK: England | 1 m | EA LIDAR Composite DTM 1 m (\~99%) + DSM; WMTS/WMS/WCS | data.gov.uk / DEFRA | OGL v3 |
| UK: Scotland | 1 m | Scottish Public Sector LiDAR phases 1–6 + national programme 2025–27: DTM/DSM COGs + LAZ (0.5–1 m) | `s3://srsp-open-data/` (eu-west-2, no sign-in); `remotesensingdata.gov.scot` | OGL v3, except Phase 2 LAZ (non-commercial) |
| UK: Wales | 1 m | National 1 m DTM COG | `dmwproductionblob.blob.core.windows.net/cogs/lidar/wales_dtm_32bit_cog.tif` | OGL v3 |
| UK: Northern Ireland | 30 m | OSNI 1 m DTM/DSM (\~14%); HED 0.125–0.2 m; 2021 coastal DTM | opendatani.gov.uk | OGL |

## Every country: North America, Central America, Caribbean

| Country | Mapterhorn | Sources found | Access / endpoint | Licence |
| --- | --- | --- | --- | --- |
| Canada | 2 m partial | HRDEM Mosaic 1 m (LiDAR) + 2 m (ArcticDEM-derived) DTM and DSM; DSM hillshade; CanElevation LiDAR COPC; MRDEM-30 (no upgrade) | STAC `datacube.services.geo.ca/stac/api/search?collections=hrdem-mosaic-1m,hrdem-mosaic-2m` (also `hrdem-lidar`, `hrdem-arcticdem`; probe `/api/`, `/pgstac/api/`); COGs `datacube-prod-data-public.s3.amazonaws.com/store/elevation/hrdem/...`, `s3://canelevation-dem/`; WMS/WCS `datacube.services.geo.ca/ows/elevation`; EPSG:3979, CGVD2013 | OGL‑Canada |
| USA (lower 48) | 10 m; 1 m partial | 3DEP DTM ImageServer; Planetary Computer DSM, DTM, DTM-native, HAG, COPC, intensity; EPT point clouds; raw LAZ | `elevation.nationalmap.gov/arcgis/rest/services/3DEPElevation/ImageServer/exportImage`; Planetary Computer STAC (SAS token); `s3://usgs-lidar-public` | Public domain |
| USA: coasts | 10 m | NOAA NGS 1 m topobathy DEMs; CUDEM 1/9″ topobathy, 1/3″ and 3″ bathymetry; coastal COPC + EPT | `noaa-nos-coastal-lidar-pds.s3.amazonaws.com/dem/stac/catalog.json`, `.../laz/stac/catalog.json`, `.../entwine/stac/catalog.json`; NAVD88 (Geoid18 / GEOID12B) | Public domain |
| USA: Alaska | 10 m | 3DEP; NOAA CUDEM; ArcticDEM 2 m DSM from 2007–2021 images (public, CC BY 4.0; data from June 2022 on is restricted and not public) | As above; ArcticDEM: see Polar | Public domain; ArcticDEM CC BY 4.0 |
| USA: Hawaii, Puerto Rico, USVI, Guam | 10 m | 3DEP; NOAA CUDEM topobathy | As above | Public domain |
| Mexico | 30 m | CEM 3.0 \~15 m nationwide; LiDAR MDE alta resolución 5 m DTM ("terreno") + DSM ("superficie") + 1.5 m DSM, partial (\~658,390 km², \~⅓ of Mexico, 2008–17), 1:10,000 sheets in UTM | `inegi.org.mx/app/geo2/elevacionesmex/` (87,919 items); CEM WMTS `gaia.inegi.org.mx/geoserver/gwc/service/wmts/rest/cem_dinamico:terranium/...` (custom RGB) | INEGI Términos de Libre Uso: copy, distribute, adapt; credit "Fuente: INEGI, \<product>" |
| Guatemala, Honduras, El Salvador, Nicaragua, Panama | 30 m | No open national DEM finer than 30 m located; the mapping agencies (IGN Guatemala, IGN Honduras, CNR El Salvador, INETER Nicaragua, IGN Tommy Guardia Panama) publish none online; TechnicalGIS atlas: none known | — | — |
| Belize | 30 m | CHARIM GeoNode hazard layers and topographic derivatives; 1 catalogued non-open dataset | `charim-geonode.net` | Per layer |
| Costa Rica | 30 m | Research NASADEM vegetation-corrected DTM (2022 paper); 1 catalogued non-open dataset | — | Not open |
| Haiti | 30 m | CNIGS/World Bank 1.5 m LiDAR DTM (TechnicalGIS: partial open, 2 datasets) | OpenTopography VRT | OpenTopography: "Use License: Not Provided" (data.gov's CC BY 4.0 is a harvest default): stream only, or get permission. 2010 RIT/ImageCat Haiti LiDAR is public domain |
| Dominica, Grenada, St Lucia, St Vincent | 30 m | CHARIM GeoNode: hazard layers, partial LiDAR-derived DEMs (St Vincent DEM incomplete, patched with SRTM); no open point clouds | `charim-geonode.net` (GeoTIFF/WMS for some layers) | Per layer |
| Dominican Republic, Cuba, Jamaica, Bahamas, Trinidad & Tobago, Barbados, St Kitts & Nevis, Antigua & Barbuda | 30 m | No open LiDAR or DEM located; unlike the World Bank CHARIM islands, no donor-funded LiDAR is published for these; TechnicalGIS atlas: none known | — | — |
| Aruba, Curaçao, Bonaire, Sint Maarten, Saba, St Eustatius | 0.5 m | Already matched | — | — |
| Guadeloupe, Martinique | 30 m | IGN LiDAR HD (overseas programme) | IGN as France | Licence Ouverte 2.0 |

## Every country: South America

One layer applies to the whole continent: **ANADEM**, a 30 m bare-earth DTM. It is GLO‑30 with the vegetation bias removed using GEDI and machine learning, made by ANA/UFRGS. It is not finer than Mapterhorn, but it is better under forest. It comes as a single 66 GB COG, or as MGRS tiles from OpenTopography and Google Earth Engine, under CC BY 4.0. GEDTM30 (global, CC BY 4.0) is an alternative.

| Country | Mapterhorn | Sources found | Access / endpoint | Licence |
| --- | --- | --- | --- | --- |
| Argentina | 30 m | IGN aerophotogrammetric MDE 5 m, sub-metre vertical accuracy, partial (flight blocks); MDE-Ar v2.1 30 m (no upgrade); ANADEM | Argenmap viewer (free download by block) | Free; TechnicalGIS records CC BY 4.0 |
| Bolivia | 30 m | ANADEM only (TechnicalGIS: none known) | OpenTopography | CC BY 4.0 |
| Brazil | 30 m | ANADEM; São Paulo city LiDAR 2017 (10 pts/m², 1,544 km²) + 2020: 0.5 m MDT/MDS + LAZ via download.geosampa.prefeitura.sp.gov.br (CC BY-SA 4.0 per SMUL; download layers 125 = MDT 2020, 719 = MDS 2020); São Sebastião 2 m DTM (Zenodo); Santa Catarina: 1 m photogrammetric MDT + MDS statewide (2010–12) via sigsc.sc.gov.br and geolab.faed.udesc.br (GeoLab terms: free incl. commercial and derived products, credit "Governo de Santa Catarina – IDESC / SEPLAN"; login required); Rio de Janeiro city: LiDAR 2019 (8 pts/m²) DTM resampled to 5 m, CC BY 4.0, rendered MapServer only (2019/2024 full-resolution DTM/DSM and 3D are internal), MapServer pgeo3.rio.rj.gov.br/arcgis/rest/services/Cartografia/Modelo\_Digital\_de\_Terreno\_\_Lidar\_2019\_\_escala\_1\_10\_000\_/MapServer; Niterói 1 m + 2 m DTM 2019 (Zenodo 15608807: mdt\_niteroi\_1m.tif, mdt\_niteroi\_2m.tif; CC BY 4.0); Pernambuco PE3D 1 m MDT/MDS statewide (1:1,000 in 17 cities), free with registration at pe3d.pe.gov.br, but the terms forbid passing data to third parties: exclude. São Paulo state MDE is 30 m (contour-derived, no gain). Espírito Santo Mapeamento ES 2012–15: DTM (545) + DSM (546) 10×10 km ERDAS IMG tiles via URL lists on geobases.es.gov.br (2 m photogrammetric; files under one.s3.es.gov.br/pr-geobases-public/MAP\_ES\_2012\_2015/; "Public Domain" tag with contradictory boilerplate, credit IEMA/GEOBASES). IBGE MDE is a DSM at 1:25k/1:50k (TIF/ASCII via FTP, see IBGE below). Distrito Federal: nothing found. Belo Horizonte: PRODABEL LiDAR point clouds (MDT/MDS) by sheet + MDT 2015 at prefeitura.pbh.gov.br/bhgeo/acervo-cartografico ("all rights reserved", licence unclear). Paraná: only 1 m contours from COPEL 2012 LiDAR; statewide IAT LiDAR (4 pts/m²) in production in 2026. Bahia: tender documents only. IBGE MDE (photogrammetric DSM, checked 4 Dec 2026): RJ25 20 m, SC25 40 m, SPMGGO50 20 m XYZ grids on geoftp.ibge.gov.br ("all files here are public", no licence; RJ25 includes a list of classified sheets) — marginal, superseded in SC by the 1 m state DTM | GeoSampa; Zenodo 16903678 | São Paulo CC BY-SA 4.0 (separate archive); Rio CC BY 4.0; Espírito Santo public domain; Santa Catarina free with attribution; PE3D no redistribution |
| Chile | 30 m | ANADEM; IDE Chile regional ALOS PALSAR "12.5 m" mosaics on geoportal.cl (upsampled radar DEM, no real gain; credit the provider); CEDEUS Santiago DEM "no re-distribución"; no open Santiago/Valparaíso LiDAR found | — | Restricted |
| Colombia | 30 m | ANADEM; IGAC open national DEM is only SRTM 30 m (higher-res in government-only or MoD tiers); Bogotá 0.5 m LiDAR DTM/DSM is CC BY-NC-SA (exclude); Bogotá 5 m DTM CC BY-SA | — | — |
| Ecuador | 30 m | SIGTierras MDT 3 m (Sierra) / 4 m (Costa) / 5 m (Amazonía), 2010–14, 88% of the country: 10 m resample downloadable after registration (CC BY-SA, datosabiertos.gob.ec); full resolution by office request only | — | — |
| Guyana, Paraguay, Peru | 30 m | ANADEM only. Peru: IGN Perú "DEM y Regiones del Perú" WMS on GeoIDEP (checked 4 Dec 2026: rendered MapServer only, legend −314 to 6,764 m, copyright "IGN", no resolution, source or licence in its metadata; "DEM12" suggests ALOS 12.5 m, which is resampled radar, not a real gain; no raw heights, so unusable for terrain); CENEPRED SIGRID: 169 drone DSM/DTM patches (e.g. Lurín, Chillón, Chosica) at sigrid.cenepred.gob.pe/sigridv3/drones, all rights reserved; MINAM only ASTER 30 m; no open national DEM or Lima LiDAR | OpenTopography | CC BY 4.0 |
| Suriname, Venezuela | 30 m | ANADEM only | OpenTopography | CC BY 4.0 |
| Uruguay | 30 m | IDEuy national 2.5 m photogrammetric MDT (2017–18, \~5×5 km tiles) + urban MDT/MDS for 86 localities; catalogodatos.gub.uy dataset ide-ortoimagen-mdt-de-cobertura-nacional; "Licencia de DAG de Uruguay" = Licencia de Datos Abiertos Uruguay (Decreto 54/017): free use and distribution with attribution | IDEuy | — |
| French Guiana | 30 m | ANADEM; excluded from IGN LiDAR HD ("discussions still to be held") | — | — |
| Falklands, South Georgia | 30 m | REMA covers sub-Antarctic islands | PGC | CC BY 4.0 |

## Every country: Asia and Middle East

| Country | Mapterhorn | Sources found | Access / endpoint | Licence |
| --- | --- | --- | --- | --- |
| Japan | 1, 5, 10 m | PLATEAU 3D city models (LOD1/LOD2, textured) + PLATEAU Terrain quantized-mesh; GSI terrain-RGB 1/5/10 m (re-based to 2024 datum on 31 Mar 2026) | `api.plateauview.mlit.go.jp/datacatalog/plateau-datasets`; `tile.plateauview.mlit.go.jp/terrain/layer.json`; `cyberjapandata.gsi.go.jp/xyz/dem_png`, `dem5a_png`, `dem1a_png` | PLATEAU CC BY 4.0; GSI terms |
| South Korea | 30 m | NGII builds 1/5/10 m DEMs; "public DEM" downloads after login, historically 90 m (security policy); 3D buildings restricted; V-World 3D not yet checked | `map.ngii.go.kr` (login) | Public DEM: free, "no restriction on scope of use" (data.go.kr); but only 90 m (RMSE 6.2 m); NGII holds 5 m, barred from release by security law. V-World 3D: key required, 3D data classed "restricted", 3D data API closed in 2019. Seoul S-Map 3D (600,000 buildings): KOGL Type 4 (non-commercial, no derivatives), on request only. Skip Korea |
| North Korea, Macau, Mongolia, China | 30 m | Nothing open: China and North Korea treat fine elevation data as classified (survey/defence-restricted); Macau and Mongolia publish no DEM; TechnicalGIS lists one non-open Chinese dataset | — | — |
| Taiwan | 20 m | MOI 20 m DTM + DSM, 100 m DEM open; ≤5 m and LiDAR classified. NLSC national 3D buildings (LOD1, refined; 4.4 million buildings; all except Taipei City), annual since 2019 | `dtm.moi.gov.tw`; 3D Tiles / I3S streaming at `3dmaps.nlsc.gov.tw` (no application); download (KMZ, I3S, b3dm) needs Citizen Digital Certificate, 9 frames/day | DTM: Open Government Data License v1; 3D: free, attribution "內政部國土測繪中心" |
| Hong Kong | 30 m | CEDD 2020 LiDAR 0.5 m DTM (3,253 tiles) + DSM (3,315 tiles), Float32; Lands Dept 5 m DTM (±5 m) | `bulkdata.csdi.gov.hk/cedd/lidar/2020dtm/<sheet>.zip`, `.../2020dsm/...` (index: CSDI FeatureServer `cedd_rcd_1629267205233_87895`); LERC tiles `tiles.arcgis.com/tiles/6j1KwZfY2fZrfNMR/arcgis/rest/services/HK_DTM/ImageServer/tile/{z}/{y}/{x}` | DATA.GOV.HK / CSDI terms ("as is"; free commercial reuse, but users must indemnify the Government and terms may change without notice; Mapterhorn accepted it in PR #218) |
| Singapore | 30 m | SLA LiDAR, DSM, DTM, 3D mesh — government only | — | Closed |
| Indonesia | 30 m | BIG DEMNAS 0.27″ (\~8 m), national, EGM2008, fused IFSAR + TerraSAR-X + ALOS PALSAR (DSM-like), 2018 | `tanahair.indonesia.go.id/demnas/` (account); BIG ImageServer | Only licence text: "open; not to be used at scales larger than 1:50,000": legal review before caching |
| Philippines | 30 m | LiPAD (Phil-LiDAR) 1 m DTM/DSM, LAZ, orthophotos for river basins — request-only for government/research/academic; Taal Open LiDAR (DTM, DSM, LAZ within 20 km of Taal) open | LiPAD request + EULA; Taal open download | Taal: cite UP TCAGP + Phil-LiDAR; rest restricted |
| India | 30 m | CartoDEM 30 m free; 10 m paid; 2.5 m CartoDSM restricted | Bhuvan; Bhoonidhi | 30 m free |
| Nepal | 30 m | Geopera 0.5 m DSM event patches | Event-specific | Verify |
| Bangladesh, Bhutan, Pakistan, Afghanistan, Sri Lanka, Maldives | 30 m | Nothing open finer than 30 m (CartoDEM 30 m covers some) | — | — |
| Malaysia, Thailand, Vietnam, Cambodia, Laos, Myanmar, Brunei, Timor‑Leste | 30 m | No open national DEM finer than 30 m located (JUPEM Malaysia, RTSD/GISTDA Thailand and the Vietnamese, Cambodian, Lao, Myanmar, Brunei and Timorese agencies publish none online); TechnicalGIS atlas: none known; Google Open Buildings 2.5D for building heights | Earth Engine / GCS | CC BY 4.0 or ODbL |
| Israel | 10 m | Closed: Survey of Israel DTM is a commercial MAPI product; GSI 25 m DTM academic-only within Israel; data.gov.il MAPI layers forbid commercial use | — | — |
| Palestine, Jordan, Lebanon, Syria | 30 m | No open DEM finer than 30 m located; TechnicalGIS atlas: none known | — | — |
| Turkey | 30 m | HGM sells data; nothing open | — | Paid |
| Saudi Arabia | 30 m | GEOSA National Geospatial Platform needs registration; internal 3 m GASGI DTM; nothing open | — | Paid |
| UAE, Qatar, Bahrain, Kuwait, Oman, Yemen | 30 m | Dubai Digital Twin (195,000+ buildings) not downloadable; Dubai Pulse building floor-count CSVs (licence "notspecified"); Abu Dhabi AD-SDI portal: no open DEM or 3D found (commercial only); Qatar CGIS national DEM and LOD2 3D model: government-only via GISnet | — | — |
| Iran, Iraq | 30 m | Nothing open: fine elevation data held by defence/survey agencies without an open licence; TechnicalGIS atlas: none known | — | — |
| Georgia, Armenia, Azerbaijan | 30 m | No open DEM finer than 30 m located; TechnicalGIS atlas: none known | — | — |
| Kazakhstan, Uzbekistan, Kyrgyzstan, Tajikistan, Turkmenistan | 30 m | No open DEM finer than 30 m: not produced at fine resolution or survey-restricted; TechnicalGIS atlas: none known | — | — |
| Russia (Asian part) | 30 m | Arctic: ArcticDEM 2 m; rest restricted | PGC | CC BY 4.0 |

## Every country: Africa

Every African country can use three layers. **Google Open Buildings 2.5D** gives building heights at \~4 m, 2016–2023 (CC BY 4.0 or ODbL). **Meta/WRI CHM v2** gives 1 m canopy height (CC BY 4.0). **GEDTM30** is a 30 m ML bare-earth DTM (CC BY 4.0). These add buildings and vegetation, not finer terrain.

| Country | Mapterhorn | Sources found | Access / endpoint | Licence |
| --- | --- | --- | --- | --- |
| Rwanda | 10 m | Already in Mapterhorn | — | — |
| South Africa | 30 m | Cape Town: open 10 m bare-earth DEM (2015) download + 5 m contours (2021/23 LiDAR); the 5 m GLM2019 LiDAR DEM is view-only (MapServer, export disabled); raw point clouds on request; NGI 25 m DEM (partial); SUDEM 2 m (paid); Kruger NP 0.25 m DEM (2018, CEDA); Johannesburg LiDAR/DEM (2015, 2018, 2022–23): free but request-only, no licence; eThekwini: contours only, no licence; Tshwane: open data portal, no DEM found | Cape Town Open Data Portal; FeatureServer `citymaps.capetown.gov.za/agsext/rest/services/Theme_Based/Open_Data_Service/FeatureServer/161`; NGI Geoportal; `data.ceda.ac.uk/neodc/dem/kruger/v1.0/` | Cape Town open-data terms; NGI free; SUDEM paid |
| Réunion | 30 m | IGN LiDAR HD 0.5 m MNT, MNS, MNH (downloadable since June 2025) + classified point clouds; ≥10 pulses/m² | cartes.gouv.fr; WFS `data.geopf.fr/wfs/ows` layers `IGNF_MNT-LIDAR-HD:dalle`, `IGNF_MNS-LIDAR-HD:dalle`, `IGNF_NUAGES-DE-POINTS-LIDAR-HD:dalle` | Licence Ouverte 2.0 |
| Mayotte | 30 m | IGN LiDAR HD in programme (check tile availability) | Tracking map `macarte.ign.fr/carte/mThSup/diffusionMNxLiDARHD` | Licence Ouverte 2.0 |
| Ethiopia | 30 m | Data restricted (TechnicalGIS) | — | Restricted |
| Morocco, Algeria, Tunisia, Libya, Egypt | 30 m | Egypt: map publication needs military approval (Decree 1013/1971), the 2025 Open Data Policy excludes security-sensitive data, and the Egyptian Survey Authority makes digital maps only on commission; NARSS has no public data portal. Morocco (ANCFCC): no open DEM. Algeria, Tunisia, Libya: none located. TechnicalGIS atlas: none known | — | — |
| Mauritania, Mali, Niger, Chad, Sudan, South Sudan | 30 m | No open national DEM located; TechnicalGIS atlas: none known | — | — |
| Senegal, Gambia, Guinea‑Bissau, Guinea, Sierra Leone, Liberia, Côte d'Ivoire, Burkina Faso, Ghana, Togo, Benin, Nigeria (Lagos 2009 20 cm LiDAR and 5 m DEM held by the Surveyor-General, not shared; OSGoF 20 m SPOT DEM on request), Cabo Verde | 30 m | No open DEM finer than 30 m: Nigeria's OSGoF 20 m SPOT DEM only on request; Lagos 2009 20 cm LiDAR held by the Surveyor-General; Accra's GARID LiDAR (2022) unpublished; the rest: none located (TechnicalGIS: none known) | — | — |
| Cameroon, CAR, Equatorial Guinea, Gabon, Congo, DR Congo, São Tomé & Príncipe | 30 m | No open national DEM located (TechnicalGIS: none known); GEDTM30 for bare earth | OpenTopography | CC BY 4.0 |
| Eritrea, Djibouti, Somalia, Kenya, Uganda, Tanzania, Burundi | 30 m | No open DEM finer than 30 m (Survey of Kenya DEMs are 250 m and 30″); drone imagery only, no published DSMs (Zanzibar ZMI CC BY 4.0, Ramani Huria, Open Cities Africa CC BY 4.0 on Source Cooperative); Digital Earth Africa DEMs are just GLO-30. Nairobi: only Kibera 2 m contours (2015 LiDAR, hub.tumidata.org) and paid Ramani "Citi LiDAR"; Accra: GARID LiDAR delivered to government in 2022, unpublished; Kenya national: best open DEM is RCMRD's 30 m SRTM (ODbL) | OpenAerialMap | — |
| Angola, Zambia, Malawi, Mozambique, Zimbabwe, Botswana, Namibia, Lesotho, Eswatini | 30 m | No open national DEM located (TechnicalGIS: none known) | — | — |
| Madagascar, Mauritius, Seychelles, Comoros | 30 m | No open national DEM located (TechnicalGIS: none known) | — | — |

## Every country: Oceania, Antarctica, Arctic

| Country / territory | Mapterhorn | Sources found | Access / endpoint | Licence |
| --- | --- | --- | --- | --- |
| Australia: national | 5 m partial | GA 5 m LiDAR DEM (236 surveys 2001–15, >245,000 km²) | `services.ga.gov.au/gis/rest/services/DEM_LiDAR_5m_2025/MapServer` (rendered only); Earth Engine `AU/GA/AUSTRALIA_5M_DEM` | CC BY 4.0 |
| Australia: NSW | 5 m partial | 1–2 m LiDAR DEM COG (1 km tiles); LAZ 1.4 | ELVIS (15 GB/order); portal.spatial.nsw.gov.au/server/rest/services/NSW\_Elevation\_and\_Depth\_Theme/MapServer; 1 m DEM ImageServers with WCS on gis.mdba.gov.au; NSW Spatial Digital Twin (nsw.digitaltwin.terria.io, 546,206 buildings): Spatial Services material is CC BY 4.0 unless stated; Digital Twin 3D layers are permission-controlled and their per-dataset licences are not published; City of Sydney's 3D model is licensed from AAM and can't be shared | CC BY 4.0 (some listings CC BY 3.0 AU); credit "© State of New South Wales (Spatial Services)" |
| Australia: Victoria | 5 m partial | State LiDAR in ELVIS. Melbourne: 2018 3D textured photomesh (OBJ, LOD13–20, 7.5 cm, 9.7 GB) + photogrammetric point cloud (LAS) on data.melbourne.vic.gov.au, CC BY 3.0 AU; Development Activity Model SketchUp massing, CC BY 4.0 | ELVIS | CC BY‑NC: do not ship |
| Australia: Queensland | 5 m partial | 0.5/1 m LiDAR DEM ImageServer spatial-img.information.qld.gov.au/arcgis/rest/services/Elevation/QldDem/ImageServer (+ DEM\_TimeSeries\_AllUsers with WMS/WCS), plus 30–250 m bathymetry; LiDAR older than 3 years free via ELVIS; LAS in AHD + ellipsoidal; DSM/CHM fee-based; Brisbane's Virtual Brisbane 3D model is internal only | ELVIS | CC BY-SA: keep in a separate archive; DSM paid |
| Australia: Tasmania | 2 m partial | Already in Mapterhorn | — | — |
| Australia: SA, WA, ACT, NT | 5 m partial | ACT 2020 LiDAR (12 pulses/m², LAS 1.4 + 1 m AHD DEM; credit "(c) Australian Capital Territory and Aerometrex Limited") and SA LiDAR DTMs + 5 m DEM via elevation.fsdf.org.au; WA Landgate DEMs/LiDAR paid (personal/transactional licence); NT: GA 5 m LiDAR-derived DEM (merged projects, continually updated), CC BY 4.0 via ELVIS (eCat 22be4b55-2471-4320-e053-10a3070a5236) | ELVIS | ACT, SA CC BY 4.0; WA paid |
| New Zealand | 1 m partial | LINZ 1 m DEM + DSM COGs with STAC; DSM hillshade; Terrain-RGB XYZ | `nz-elevation.s3-ap-southeast-2.amazonaws.com/catalog.json`; `basemaps.linz.govt.nz/v1/tiles/elevation/WebMercatorQuad/{z}/{x}/{y}.png?pipeline=terrain-rgb&api=…` (key) | CC BY 4.0 |
| New Caledonia | 30 m | DITTT BDALTI-NC 10 m DTM, whole territory (\~2 m vertical); SHOM bathymetric DTM with WMS; DITTT LiDAR not open | Georep open-data portal (ASC/GDB); data.gouv.fr | Licence Ouverte; credit "Gouvernement de la Nouvelle-Calédonie / D.I.T.T.T." |
| French Polynesia | 30 m | MNT PF: island DTMs (photogrammetric/satellite stereo, LiDAR for some islands, e.g. 1 m on Tahiti and Moorea), 36 GeoTIFFs (2020, one 2025) on data.gouv.fr dataset modeles-numeriques-de-terrain-mnt-des-iles-de-la-polynesie-francaise, CC BY; Tefenua 100 m EEZ bathymetry (2017), Licence Ouverte | — | — |
| Wallis & Futuna | 30 m | No open DTM located: a French territory, but outside IGN LiDAR HD; TechnicalGIS: none known | — | — |
| Papua New Guinea, Fiji, Solomon Islands, Vanuatu, Samoa, Tonga, Kiribati, Tuvalu, Nauru, Micronesia, Marshall Islands, Palau | 30 m | No open national DEM located; SPC/PCRAFI (World Bank Pacific risk programme) LiDAR not published as an open download; TechnicalGIS atlas: none known | — | — |
| Guam, Northern Mariana Islands, American Samoa | 10 m | 3DEP; NOAA CUDEM | As USA | Public domain |
| Antarctica | 30 m | REMA v2 2/10/32 m DSM (5,801 2 m tiles); strips 2009–2024 | STAC `stac.pgc.umn.edu/api/v1/` (`rema-mosaics-v2.0-2m/10m/32m`); static root `pgc-opendata-dems.s3.us-west-2.amazonaws.com/pgc-data-stac.json` | CC BY 4.0 (ellipsoidal) |
| Arctic (Greenland, Svalbard, Canadian/Russian Arctic, Iceland, northern Scandinavia) | 2–30 m | ArcticDEM v4.1 2/10/32 m DSM (9,126 2 m tiles); strips 2007–2024 | `s3://pgc-opendata-dems/arcticdem/mosaics/`; STAC `arcticdem-mosaics-v4.1-2m`; `data.pgc.umn.edu/elev/dem/setsm/ArcticDEM/mosaic/latest` | CC BY 4.0 (public mosaics include Alaska from 2007–2021 images; Alaska data from June 2022 on is restricted and not public) |
| Non-polar (EarthDEM) | — | EarthDEM 2 m DSM 60°N–60°S | US-federal users only; small public subset on AWS | Restricted |

"None located" means ten research rounds (to 4 Dec 2026) found nothing open, corroborated by the TechnicalGIS LiDAR atlas (174 of 237 countries "none known", reviewed 27 Oct 2026). It does not prove that nothing exists. Every cited page is listed in the Sources tab.

## Mapterhorn baseline

Mapterhorn is a bare-earth DTM only. It is served as Terrarium WebP PMTiles: GLO‑30 at z0–12, then regional LiDAR from z13. Everything not listed below is plain 30 m.

| Resolution | Regions |
| --- | --- |
| 0.25–0.5 m | Baden-Württemberg, Zürich, Denmark (0.4 m), Wallonia, Luxembourg, Slovenia, Dutch Caribbean; partial in France, Spain, Portugal, Romania and Switzerland |
| 1 m | Germany, Austria, Flanders, Cyprus, Estonia, Norway, Sweden, Slovakia, UK (England, Scotland, Wales), Japan; partial in USA, New Zealand, Poland and Sardinia |
| 2–5 m | Finland, Spain (country-wide), Switzerland (country-wide), Greenland, Tasmania, Sicily, Aosta, Bozen; Czechia, Poland, France, Lombardia, Piemonte and Trentino at 5 m; Canada 2 m partial; Australia 5 m partial |
| 10–20 m | Iceland, Israel, Italy (country-wide), Rwanda, Madeira, Faroe, USA (country-wide); Latvia, Taiwan and Svalbard at 20 m |
| 30 m (GLO‑30 only) | Ireland, Northern Ireland, Lithuania, Hungary, Croatia, Greece, the Balkans, Latin America, Africa except Rwanda, most of Asia, Antarctica |

Coverage as listed on [mapterhorn.com](https://mapterhorn.com/). Open upstream work: AHN 0.5 m (PR #287), the Scottish national programme (#371) and Italy HR‑DTM (#304). Check these before building a duplicate pipeline.

## Terrain upgrades by region

These DTMs (some with a DSM) beat Mapterhorn in their region, under licences safe for an open-source globe unless marked. Streamable means tiles can be pulled on demand; download means pre-processing into PMTiles.

| Region | Mapterhorn | Upgrade | Access | Licence |
| --- | --- | --- | --- | --- |
| Portugal (mainland) | 0.5 m partial | DGT LiDAR 2024–25: 0.5/2 m DTM+DSM, LAZ 10 pts/m² RGB+NIR (\~90% released) | Download, `cdd.dgterritorio.gov.pt` (\~200 km²/request) | Open, unrestricted |
| Spain | 2 m / 0.5 m partial | CNIG 3rd coverage: 0.5 m MDT+MDS COG; RGBI LAZ | Download, CNIG centre; unofficial COPC mirror (Flai) | CC BY 4.0 |
| Netherlands | 5 m partial | AHN 0.5 m DTM/DSM | Stream: `service.pdok.nl/rws/ahn/wcs/v1_0` (AHN4); AHN5/6 from AHN Dataroom | CC0 |
| Italy, South Tyrol | 2.5 m | 0.5 m DTM (settlements) | Stream: WCS `geoservices9.civis.bz.it/geoserver/ows` | CC0 |
| Italy, Emilia‑Romagna | 10 m | 0.5 m DTM (2022–26) | Stream: WCS `servizigis.regione.emilia-romagna.it/wcs/dtmrer2023_24` | CC BY 4.0 |
| Italy, Trentino | 5 m | 0.5 m DTM | Download, ESRI ASCII at `siatservices.provincia.tn.it` | CC BY 4.0 |
| Italy, national | 10 m | MASE PST 1 m DTM + DSM (\~half of Italy: rivers, coasts) | Download cart `sim.mase.gov.it` (legacy WMS/WCS don't serve 1 m) | CC BY 4.0 |
| Italy, Friuli VG | 10 m | 1 m DTM | Download, `irdat.regione.fvg.it` | IODL 2.0 |
| Poland | 5 m (1 m partial) | GUGiK NMT 1 m nationwide + NMPT DSM | Stream: WCS/WMTS at `mapy.geoportal.gov.pl/wss/service/PZGIK/NMT/GRID1/` | CC BY 4.0 |
| Czechia | 5 m | ČÚZK DMR5G 2 m DTM + DMP1G DSM | Stream: `ags.cuzk.gov.cz/arcgis2/rest/services/dmr5g/ImageServer` | CC BY 4.0 |
| Scotland | 1 m | 0.5 m LiDAR phases 1–6; national programme 2025–27 | Download, `remotesensingdata.gov.scot` | OGL (verify) |
| Ireland | 30 m | GSI LiDAR 0.13–2 m DTM/DSM, patchy | Download | CC BY 4.0 |
| Northern Ireland | 30 m | OSNI 1 m DTM/DSM (\~14%) | Download (ASCII) | OGL |
| Latvia | 20 m | Self-gridded \~1 m DTM from free point cloud | Download LAS (1 m rasters paid) | Free open data |
| Romania | 0.5 m partial | LAKI MNT, \~30,000 km² (Arad, Bihor, Hunedoara, Alba) | Download by e-mail link, `geoportal.ancpi.ro` | Free, terms unclear |
| Croatia | 30 m | DGU 1 m DMR/DMP | By request only | Free on request, non-standard |
| USA | 1–10 m DTM | 3DEP 1 m DSM; 0.5 m project DTMs | Stream: Planetary Computer COGs (SAS token) | Public domain |
| Canada | 2 m partial | HRDEM 1–2 m DTM + DSM | Stream: COG + STAC `datacube.services.geo.ca/stac/api` | OGL-Canada |
| Mexico | 30 m | INEGI CEM 15 m nationwide; LiDAR 5 m DTM/DSM partial | Stream (custom-RGB WMTS) / download | INEGI Libre Uso (verify) |
| Hong Kong | 30 m | CEDD 0.5 m DTM | Stream: ImageServer Float32 | DATA.GOV.HK (verify) |
| Indonesia | 30 m | BIG DEMNAS \~8 m | ImageServer | No licence: view-only |
| Australia | 5 m partial | NSW 1–2 m COG; other states via ELVIS | Download, ELVIS (15 GB cap) | CC BY (Victoria CC BY‑NC) |
| New Zealand | 1 m partial | LINZ 1 m DEM + DSM | Stream: COG + STAC `s3://nz-elevation` | CC BY 4.0 |
| South America | 30 m | ANADEM 30 m ML bare-earth (better under forest, not finer) | COG via OpenTopography | CC BY 4.0 |
| Arctic / Antarctica | 30 m / Svalbard 20 m | ArcticDEM v4.1 and REMA v2: 2/10/32 m DSMs | Stream: COG + STAC `stac.pgc.umn.edu/api/v1/` | CC BY 4.0 (Alaska data from June 2022 on is not public) |

No open upgrade beyond GLO‑30 was found for Taiwan, Singapore, South Korea, India (CartoDEM is 30 m free), Hungary, Greece or South Africa (NGI 25 m). Mapterhorn already equals the national data for Germany, Austria, Switzerland, Denmark, Sweden, Norway, Finland, Estonia, England, Wales and Japan; there the upgrade is DSM or buildings.

## 3D buildings, surface models and point clouds

These add what a DTM can't: roofs, trees and structures. Keep extruded buildings on the DTM layer, never on a DSM, or roofs are counted twice.

| Kind | Source | Format / endpoint | Licence |
| --- | --- | --- | --- |
| Buildings | 3D BAG (Netherlands), LoD1.2/1.3/2.2 | 3D Tiles 1.1: `data.3dbag.nl/v20250903/cesium3dtiles/lod22/tileset.json` (versioned URL) | CC BY 4.0 |
| Buildings | Kadaster 3D Basisvoorziening (NL) | 3D Tiles, quantized-mesh terrain via PDOK | CC BY 4.0 |
| Buildings + vegetation | swisstopo swissBUILDINGS3D, TLM3D, vegetation | 3D Tiles + quantized-mesh at `3d.geo.admin.ch` | swisstopo OGD |
| Buildings | basemap.de LoD2 (Germany) | 3D Tiles: `sgx.geodatenzentrum.de/gdz_basemapde_3d_gebaeude/lod2_4326_null.json` | CC BY 4.0 / dl-de/by-2.0 |
| Buildings | PLATEAU (Japan), LOD1/LOD2, textured in many cities | 3D Tiles via the catalogue API `api.plateauview.mlit.go.jp/datacatalog/` (URLs change yearly) | CC BY 4.0 |
| Buildings | Estonia, all 800,000+ buildings in LoD1/LoD2 | CityGML, OBJ, SLPK (convert to 3D Tiles yourself) | CC BY 4.0 equivalent |
| DSM | USA 3DEP, France IGN MNS 0.5 m, LINZ 1 m, Canada HRDEM, AHN, ČÚZK DMP1G | COG / WMS-R / WCS / ImageServer | Public domain to CC BY |
| DSM | Denmark DHM Overflade 0.4 m; Norway DOM (`wcs.geonorge.no/skwms1/wcs.hoyde-dom_somlos`); Flanders `geo.api.vlaanderen.be/el-dsm/wcs` | WCS / download | Open (verify each) |
| Canopy height | IGN MNH 0.5 m; Meta/WRI CHM v2 1 m global | WMS-R; COG at `s3://dataforgood-fb-data/forests/` | Licence Ouverte; CC BY 4.0 |
| Point clouds | USGS 3DEP EPT (`s3://usgs-lidar-public`), Planetary Computer COPC | EPT, COPC | Public domain |
| Point clouds | IGN LiDAR HD (classified, no colour) | COPC by HTTP range; discover tiles via `data.geopf.fr/chunk/telechargement/download/lidarhd_fxx_ept/vpc/index.vpc` | Licence Ouverte 2.0 |
| Point clouds | AHN4/5 COPC; NOAA coastal COPC/EPT; CanElevation COPC; swissSURFACE3D; Sweden Laserdata skog | COPC / EPT / LAZ | CC0 to CC BY |
| Point clouds | Spain PNOA 3rd coverage (RGBI colour); Portugal (RGB+NIR) | LAZ download | CC BY 4.0; open |

## Bathymetry and global layers

Mapterhorn has no bathymetry. The quickest drop-in is a Terrarium bathymetry tileset, because it decodes exactly like Mapterhorn.

| Layer | What it adds | Access | Licence |
| --- | --- | --- | --- |
| Open Waters Seascape | Terrarium bathymetry tiles | `tiles.openwaters.io` | CC BY 4.0, "© Open Water Software, LLC"; TileJSON tiles.openwaters.io/seascape/raster.json (Terrarium WebP, z0–18, live 4 Dec 2026); mosaic of 23 sources (EMODnet 2024, GBR30, swissBATHY3D lakes, Bodensee 3 m, Lake Tahoe 10 m); datums not normalised; not for navigation |
| EMODnet DTM 2024 | \~115 m European seas (LAT datum) | WMTS `tiles.emodnet-bathymetry.eu`; GeoTIFF | Open, attribution |
| GEBCO 2024 | 15″ global land + ocean | Download; via EMODnet WMTS | Free |
| NOAA topobathy | US coasts: NGS 1 m DEMs, CUDEM 1/9″ (\~3 m) | COG + STAC `noaa-nos-coastal-lidar-pds.s3.amazonaws.com/dem/stac/catalog.json` | US federal, public domain |
| Google Open Buildings 2.5D | Building heights, \~4 m, Global South | Earth Engine / GCS | CC BY 4.0 or ODbL |
| Overture buildings | Global footprints + heights (already used) | GeoParquet | ODbL |
| GEDTM30 | 30 m ML bare-earth, global | COG via OpenTopography | CC BY 4.0 |

National seabed grids found in round 4:

- **Norway (Kartverket):** 5/25/50 m seabed DTMs (TIFF/XYZ); Atom nedlasting.geonorge.no/geonorge/ATOM-feeds/SjoTerrengmodellerDTM50\_AtomFeedTIFF.xml, WCS and shaded-relief WMS; 2 m North Sea grids on order. CC BY 4.0, not for navigation.
- **France (SHOM):** HOMONIM 100 m façade DEMs (incl. Réunion), 20 m coastal topo-bathymetry, Litto3D; WMS services.data.shom.fr and INSPIRE packages. Licence Ouverte 2.0.
- **Denmark (DDM 2024):** 50 m mean depth over the Danish EEZ; WMS wms/ddm on Dataforsyningen. Own terms: free, commercial use allowed, credit "Contains data from the Danish Geodata Agency, Denmark's Depth Model, 50 m resolution", not for navigation.
- **New Caledonia (SHOM):** façade bathymetric DTM with WMS, Licence Ouverte 2.0.
- **Not yet checked:** nothing major. GLOBathy is confirmed CC0 on figshare (modelled lake depths, 1 arc-second). Found in rounds 5–6: BSH North Sea/Baltic 50 m DTM (German EEZ, EPSG:25832, DHHN2016; record dated 28 Aug 2026; a 10 m Baltic DTM is also listed) (WCS geoseaportal.de/geoserver/ELC\_INSPIRE/ows — disabled as of 4 Dec 2026 ("Service Raster is disabled"); use the ZIP gdi.bsh.de/de/data/Elevation-Bathymetry.zip or the WMS gdi.bsh.de/mapservice\_gs/ELC\_INSPIRE/wms (live), DL-DE-BY 2.0, "Quelle: Bundesamt für Seeschifffahrt und Hydrographie"); BSHC Baltic 500 m v0.9.3 (WMS data.bshc.pro/ogc/bsbd-0.9.3, CC BY 3.0, avoid NC v0.0.4); NOAA Great Lakes \~90 m (ncei.noaa.gov/maps/grid-extract/, no US copyright, credit NCEI); LINZ 1–5 m depth models (data.linz.govt.nz layers 119565, 116615, 116014, 114913, 116675, 116727, 116596; index layer 95574; tif/ascii in UTM, approx. LAT; LDS itself only holds indexes (351 NZ surface models plus third-party, SW Pacific and Antarctic indexes); grids 0.5–50 m, many supplied on request; no streaming endpoint; CC BY 4.0; NIWA 2016 250 m is NC, NIWA/CANZ 2008 250 m CC BY 3.0 NZ); Italy MASE 4 m land-sea DTM (Calabria, Campania MPAs); UKHO ADMIRALTY Marine Data Portal (4,000+ surveys, OGL v3 unless stated; the UKHO Bathymetry Data Licence is OGL v3 plus "not for navigation" and a fixed credit); AusSeabed (portal.ga.gov.au/persona/marine, CC BY 4.0); swissBATHY3D (1–2 m lakebeds, open with attribution, elevations not depths); Rijkswaterstaat 20 m coast + Vaklodingen (GeoTIFF + WCS geo.rijkswaterstaat.nl/services/ogc/gdr/bodemhoogte\_20mtr/ows, CC0, NAP); GLOBathy lakes (assumed CC0).

None of ALOS AW3D30, NASADEM, TanDEM‑X 30/90, GEDI or ICESat‑2 beats GLO‑30 for visual terrain. EarthDEM 2 m is restricted to US federal users, apart from a small public subset.

## Licensing

The licence class decides the caching policy. Only the safe class may be cached on disk and shipped with the app.

| Class | Sources | Caching |
| --- | --- | --- |
| Safe (CC0 / CC BY / OGL / public domain) | AHN, South Tyrol, Sweden laser data (CC0); Sweden 1 m DTM (CC BY 4.0 per STAC, CC0 per older pages); Trentino, Emilia‑Romagna, Sardinia, MASE PST, CNIG Spain, GUGiK, ČÚZK, Estonia 3D, 3D BAG, PLATEAU, basemap.de, LINZ, NSW, GA 5 m, ArcticDEM/REMA, ANADEM, GEDTM30, Meta CHM (CC BY); IGN (Licence Ouverte); UK, Northern Ireland, Canada (OGL); Friuli VG (IODL 2.0); Portugal (unrestricted); USGS, NOAA (public domain) | Persistent cache, prefetch, attribution overlay |
| Share-alike | Overture buildings; optionally Google Open Buildings (ODbL) | Attribution; redistributed caches must stay ODbL |
| Use with care | Romania LAKI, Croatia DGU (request-based); Korea NGII (KOGL where published); Mexico INEGI, Hong Kong, Scotland (terms to verify) | Local import only; keep request records |
| Excluded | FABDEM, Lithuania DTM-LT, Victoria (ELVIS), Tuscany 2019–21, Malta 1 m (NC-ND), Scotland Phase 2 LAZ (non-commercial); Cyprus, Greece, Israel, Haiti (no reuse licence); Bogotá 0.5 m (NC-SA); GRAFCAN Canarias (paid); Korea finer than 90 m and V-World 3D (security-restricted); Azores 0.5 m, Seoul S-Map, WA Landgate, NIWA 250 m 2016, BSHC v0.0.4, SITIBSA Balearics, Pernambuco PE3D, Qatar CGIS, Lagos LiDAR, CENEPRED drone patches, Albania ASIG, Bosnia FBiH DMR, Nairobi/Accra LiDAR, Saudi GEOSA, Egypt (map publication needs military approval), City of Sydney 3D (AAM licence); Taiwan ≤5 m, Singapore, Copernicus EEA‑10, ArcticDEM Alaska from June 2022 on (restricted, not public); Hungary DDM5 (paid); Indonesia DEMNAS (no licence) | Not in default builds |
| Commercial, no caching | Google Photorealistic 3D Tiles, Cesium ion, MapTiler, Mapbox Terrain‑DEM, Esri World Elevation | User-supplied key, live stream only, memory/HTTP cache only, show required logos |

## Endpoint health and corrections

The statuses below come from documentation and user reports from 2025–26, not from live requests. Smoke-test every endpoint in CI before release.

| Endpoint | Current URL | Encoding / CRS | Status |
| --- | --- | --- | --- |
| ČÚZK DMR5G | `ags.cuzk.gov.cz/arcgis2/rest/services/dmr5g/ImageServer` | Float32, EPSG:5514, Bpv | **Moved** from `.cuzk.cz` |
| basemap.de 3D | `sgx.geodatenzentrum.de/gdz_basemapde_3d_gebaeude/lod2_4326_null.json` (+ `_dgm5`, 3857, 4326 variants) | 3D Tiles, ECEF | **New official host**; old `web3d` beta URLs unknown |
| PDOK AHN | `service.pdok.nl/rws/ahn/wcs/v1_0` | GeoTIFF, EPSG:28992/3857 | **Frozen at AHN4** |
| GSI Japan | `cyberjapandata.gsi.go.jp/xyz/dem_png`, `dem5a_png`, `dem1a_png` | RGB PNG, (128,0,0) = no data | **Heights re-based 31 Mar 2026**: purge older caches |
| IGN Géoplateforme | `data.geopf.fr/wms-r`; COPC under `.../LiDARHD-NUALID/` | Lambert‑93 / IGN69 | Live; most LiDAR HD WFS layers removed end of 2026 |
| Lantmäteriet | `api.lantmateriet.se/stac-hojd/v1` | COG, SWEREF 99 TM / RH 2000 | Live; free Geotorget order needed |
| GUGiK | `mapy.geoportal.gov.pl/wss/service/PZGIK/NMT/GRID1/...` | EPSG:2180 | Live; some clients need a User-Agent |
| swisstopo | `3d.geo.admin.ch/...` | Quantized-mesh, 3D Tiles | Live |
| 3D BAG | `data.3dbag.nl/v20250903/...` | 3D Tiles 1.1, meshopt | Live; store version as config |
| PLATEAU | via catalogue API | 3D Tiles | Live; hashed URLs change yearly |
| LINZ | `nz-elevation.s3-ap-southeast-2.amazonaws.com/catalog.json` | COG, EPSG:2193 | Live, no auth |
| NRCan HRDEM | `datacube.services.geo.ca/stac/api/` (also `/api/`, `/pgstac/api/`) | COG, EPSG:3979, CGVD2013 | Live; API path ambiguous |
| PGC | `stac.pgc.umn.edu/api/v1/` + static root | COG | Live |
| NOAA coastal | `noaa-nos-coastal-lidar-pds.s3.amazonaws.com/dem/stac/catalog.json` | COG | Live |
| EMODnet | `tiles.emodnet-bathymetry.eu/wmts/1.0.0/WMTSCapabilities.xml` | PNG WMTS | Likely live |
| Untested | Wales COG, CEDD ImageServer, INEGI WMTS, openwaters.io | — | Unknown |

**Live check, 4 Dec 2026** (built-in browser on your Mac):

- **OK:** Mapterhorn TileJSON; PDOK AHN WCS; ČÚZK DMR5G ImageServer (EPSG:5514); GUGiK ShadedRelief WMTS; swisstopo quantized-mesh; LINZ nz-elevation STAC; NRCan HRDEM STAC (items under /pgstac/api/); PGC ArcticDEM STAC; 3D BAG v20250903; EMODnet WMTS; Open Waters raster TileJSON; Lantmäteriet dtm-cog STAC (licence link: Lantmäteriet's high-value-dataset terms); ICGC quantized-mesh; Kadaster 3D Basisvoorziening OGC API; Basque WCS; Queensland QldDem ImageServer; Madeira WCS; Flanders DSM WCS; Norway DOM WCS; Estonia DTM WCS; South Tyrol WCS; Emilia-Romagna WCS; Rijkswaterstaat WCS; Rio MapServer; IGN wms-r (incl. Réunion RGR92UTM40S layers) and LiDAR HD VPC index; GSI dem\_png tiles; INEGI terranium tiles; PLATEAU catalogue API.
- **Range reads OK (COG streaming works):** Wales DTM COG (48.6 GB), Luxembourg MNS 2024 COG (42.8 GB), BEV Austria 1 m tile (12.3 GB), Madeira zips.
- **Changed:** basemap.de 3D buildings: lod2\_4978\_null.json now 404; use lod2\_4326\_null.json (OK), lod2\_4326\_dgm5.json or lod2\_3857\_null.json. basemap.de also offers terrain-RGB: sgx.geodatenzentrum.de/gdz\_basemapde\_3d\_gelaende/dgm5\_3857\_rgb.json → sg.geodatenzentrum.de/gdz\_basemapde\_3d\_gelaende/dgm5\_rgb\_tiles/{z}/{x}/{y}.png (DGM5, 5 m).
- **Down:** BSH ELC\_INSPIRE WCS ("Service Raster is disabled"; WMS works).
- **Not reachable from the browser pane:** NOAA's noaa-nos-coastal-lidar-pds S3 bucket (blocked before loading; the old coast.noaa.gov STAC paths return 404). Test from CI.

Other corrections to round 1: Spain's PNOA has no official COPC or API. Italy's legacy MASE WMS/WCS does not return 1 m heights. Sweden's 1 m DTM is not anonymous CC0.

## Integration plan for GlobeCraft

Keep Mapterhorn as the base pyramid. Add a registry of regional overlays that win per tile by priority, and push bulk-open data upstream to Mapterhorn wherever possible.

1. **Source registry (TOML/JSON).** Each entry records:
   - `id`, a coverage polygon, `priority` and min/max zoom.
   - `kind`: dtm, dsm, topobathy, buildings, mesh or pointcloud.
   - `protocol`: cog\_stac, wcs, esri\_imageserver, wmts\_rgb, quantized\_mesh, tiles3d, copc or ept.
   - `crs` and `vertical_datum`.
   - `licence_class` and an attribution string.
   - `version`, for 3D BAG and PLATEAU.
   - `health_url`, for the CI probes.
2. **Decoders:**
   - Float32/Int16 GeoTIFF/COG with HTTP range reads.
   - Terrarium, Mapbox RGB and GSI PNG.
   - LERC, or request `format=tiff` instead.
   - Quantized-mesh 1.0.
   - 3D Tiles 1.1 / glTF, with meshopt, KHR\_mesh\_quantization and EXT\_mesh\_features.
   - COPC/EPT via the `laz`/`las` crates.
   - Offline importers for ESRI ASCII, CityGML/OBJ and I3S.
3. **Datums.** Convert everything to one reference at ingest, using PROJ geoid grids. Local datums include NAP, IGN69, Bpv, RH 2000, CGVD2013, NAVD88 (per-project geoid), AHD and GSI 2024. ArcticDEM and REMA are already ellipsoidal.
4. **Blending.**
   - Feather source edges over 32–64 px, with per-pixel nodata fallback.
   - Request WCS/ImageServer tiles at 514×514 with a 1 px border, for seamless normals.
   - Morph heights across level changes, as PR #12 already does for shading.
5. **Layers.** Treat the DTM and a "Surface (DSM)" toggle as separate pyramids. Compute hillshade from the DEM; use pre-baked agency hillshades only as fallback imagery.
6. **Caching by licence class.** Follow the Licensing table. Set a descriptive User-Agent and throttle national servers.
7. **Work order:**
   1. Fix the ČÚZK and basemap.de URLs, and purge GSI tiles cached before April 2026.
   2. Portugal 0.5 m and Spain 0.5 m (pre-process to PMTiles).
   3. Stream the AHN, Poland, Czechia and Italian 0.5 m WCS endpoints.
   4. NOAA topobathy and EMODnet/GEBCO bathymetry.
   5. 3D Tiles buildings: 3D BAG, swisstopo, basemap.de, PLATEAU; then Estonia, converted.
   6. The DSM layer: 3DEP, IGN, LINZ, HRDEM, ArcticDEM/REMA.
   7. ANADEM as the forest DTM for South America.

### Implementation status (8 Dec 2026)

Built (`crates/globecraft-data/src/tiles/regional.rs`, `sources.json` ids 11 to 16): the registry is `sources.json` itself. Each regional model is a `regional_elevation` source with a `bbox` access, coverage boxes and an optional `nodata` value. Licence classes are kept in the notes and in `CREDITS.md`.

- **Streamed now:** AHN 0.5 m, GUGiK NMT 1 m, ČÚZK DMR 5G (new `arcgis2` host), South Tyrol 0.5 m, Emilia-Romagna 0.5 m (its WCS is an ArcGIS ImageServer; `exportImage` used) and Queensland QldDem (CC BY-SA, cache only).
- **Added the same day:** USGS 3DEP (The National Map's dynamic ImageServer: 1 m where flown, 1/3″ elsewhere), IGN RGE ALTI 1 m (Géoplateforme WMS-R as float GeoTIFF), and PGC's ArcticDEM and REMA mosaic ImageServers at 2 m. These cover the plan's COG sources for the USA and the poles without a COG reader. ArcticDEM and REMA are over the ellipsoid; PGC's EGM2008 service gives the geoid per tile (16 × 16), which is taken off before storing. ArcticDEM is used only on treeless land, and not in Alaska, where 3DEP gives a bare-earth model. (Corrected 11 Dec: the public ArcticDEM over Alaska, from 2007–2021 images, is CC BY 4.0; only data from June 2022 on is restricted, per PGC's DEM product guide.) NRCan's HRDEM mosaic WCS (`datacube.services.geo.ca/wrapper/ogc/elevation-hrdem-mosaic`) answered 502 to every GetCoverage on 8 Dec, so Canada waits for the COG reader. On 9 Dec it answered in about 1.2 s a tile and was added (`regional_hrdem`, DTM and DSM); its WCS 1.1 grid puts samples on the box's edges, so the template asks for the pixels' centres (`{cxmin}`…`{res}`). No COG reader was needed.
- **Surface (DSM), 8 Dec:** `layer.surface` swaps AHN, ČÚZK and IGN to their surface models (AHN4 dsm_05m, DMP 1G, MNS), kept apart on disk (`surface/`); ArcticDEM is a surface model anyway. The 3D buildings are switched off with it, and on again only by turning the surface off, so roofs are never doubled (the plan's rule). The Flanders DSM WCS answered 403 behind its gateway; Norway's DOM WCS has no EPSG:3857 output; Denmark's needs a token.
- **Emilia-Romagna, 8 Dec:** its 2022 and 2025–26 flights and Bologna's 2023 city model join 2023–24 (each leaves gaps the others fill, newest laid last).
- **Seafloor, 8 Dec:** `layer.seafloor` (off by default, Julien's choice) lays Open Waters' Terrarium depths into the elevation tiles where Mapterhorn stands at the sea's surface (≤ 0.5 m, so a coarse bathymetry texel never cuts a cliff coast). Mapterhorn has no tiles over the open sea; there its finest coarser tile, or sea level, stands under the depths. Heights below sea level are kept everywhere meanwhile (the Dead Sea, polders). The CPU march goes on below the sea's surface to an 11 km floor; the GPU walk stops at the surface, so the CPU draws the relief while the Seafloor is shown (GPU support is a follow-up). Live: the Mid-Atlantic at zoom 6 goes from 0 to −5,248 m.
- **HTTP/1.1:** South Tyrol's GeoServer sends a tile over HTTP/2 in so many small frames that the h2 client closes the connection as a flood. The regional terrain client speaks HTTP/1.1 only.
- **No reprojection on our side:** every one of them projects to EPSG:3857 on request. This is the plan's preferred route, so no PROJ grids are needed for these.
- **Vertical datums:** left as served (NAP, PL-KRON86-NH, Bpv and so on). The differences to Mapterhorn's mix are well under a metre, and the 32-texel feather hides them.
- **Gaps:** gaps in a DTM (buildings, water: AHN covers half of central Amsterdam) are filled from the model itself up to about 300 m wide, so cities are not left to the base.
- **Seams:** requests are 512 pixels with no border, matching Mapterhorn's texel grid instead of the plan's 514. The relief reads across tile edges already.
- **Fixes in the work order:** ČÚZK's URL is fixed (`arcgis2`). basemap.de's `lod2_4326_null.json` is already what the probe uses. GSI tiles are not used by the app, so there is nothing to purge.
- **3D Tiles buildings, 9 Dec:** step 5 of the work order (`crates/globecraft-data/src/building_models/`). The Buildings layer draws 3D BAG (LoD2.2), basemap.de LoD2, swissBUILDINGS3D and PLATEAU (each prefecture's LoD2 composite without textures; Miyazaki's LoD1) in place of Overture's blocks wherever a model's tile has loaded; Data Sources › Buildings has a switch for each (`data.buildings`). Tilesets are read as the view comes near (external tilesets grafted as reached), tiles chosen by screen-space error, nearest first, at most 700,000 triangles. Decoders: our own glb/b3dm reader, `meshopt` for EXT_meshopt_compression (3D BAG) and `draco-core` for KHR_draco_mesh_compression (swisstopo, PLATEAU), approved by Julien on 8 and 9 Dec. Each building stands on the app's own ground under its middle, from its lowest point, so ellipsoid, geoid and basemap.de's "height zero" all fit without a geoid model. Textures (PLATEAU's photographed facades) are not read; roofs show the frame's imagery as the blocks' do. Estonia (step 5's last) needs converting and was not done.

- **Alaska, 11 Dec:** Julien: "Make a switch for alaska bare earth or 2m surface entirely". `regional_arcticdem_alaska` is the first opt-in terrain model (`opt_in` in `sources.json`: off until switched on in Data Sources › Earth › Terrain, saved by code in `regional_terrain_off`, which now lists the models switched away from their default). On, ArcticDEM's 2 m surface is laid over 3DEP's bare earth across all of Alaska (the Aleutians across 180° and the panhandle south of 60° N included); off, Alaska keeps 3DEP. Checked live: Denali's z14 tile answers 5,749–6,202 m over the ellipsoid.
- **New Zealand, 10 Dec:** `regional_linz` streams LINZ's national 1 m DEM (and DSM with `layer.surface`) straight from the public `nz-elevation` bucket: 424 NZ Topo50 sheets (24 × 36 km) as cloud-optimised GeoTIFFs in NZTM2000 with 512-pixel LERC tiles. A map tile's pixels are projected to NZTM (Krüger series, checked against PROJ to 1 mm), the sheet and the overview no finer than the tile's texels are picked, and only the internal tiles needed are read by HTTP range (`tiles/sheets.rs`, `tiles/cog.rs`; LERC decoded with `lerc-rs`, approved by Julien on 10 Dec). From this cloud machine 1.2–3 s a tile. No basemaps API key is needed.

Portugal and Spain 0.5 m: nothing to build (checked 10 Dec). Mapterhorn already carries them: `pt` (DGT 0.5 m), `ptmadeira`, `es2a`–`es2c` (MDT02, 2 m) and `esmdt50a`–`d` (CNIG MDT 0.5 m third coverage, partial; release 0.0.12, #293). Its tiles answer down to zoom 17 over Lisbon, Porto, Madrid and Sevilla, so GlobeCraft shows them through its own relief. Mapterhorn also has `nz` (423 of LINZ's 424 sheets) but stops at zoom 16 there; `regional_linz` adds zoom 17, the DSM and the last sheet. Still open: COG/STAC streaming (LINZ, 3DEP, ArcticDEM/REMA, NOAA, Wales, ANADEM), bathymetry (Open Waters as an opt-in Seafloor layer, Julien 8 Dec), the DSM layer, 3D Tiles buildings and point clouds. Julien approved `tiff`, `gltf` + `meshopt` and `las` + `laz` on 8 Dec 2026.

## Open questions

- [ ] NOAA coastal S3 STAC: answers from the cloud fetcher (served as binary/octet-stream); the CI probe confirms it on each run.
- [ ] Peru IGN DEM: rendered-only with "Copyright IGN" — closed as unusable for terrain; the email to idep@ign.gob.pe is optional.
- [ ] IBGE MDE: licence not stated; ask cartografia@ibge.gov.br before using RJ25.
- [ ] Bosnia FBiH: checked logged in on 4 Dec 2026 — no URLs; web services need a written request, are charged by tariff and may be used only for the stated purpose. Closed: not usable.
- [ ] CI probe live on main (PRs #15 and the probe fix): 39 endpoints every Monday, on demand and on changes; first green run 4 Dec 2026: 38/39 answered, 0 unexpected failures (BSH WCS known down).

Resolved on 4 Dec 2026: Egypt and Kenya (nothing open finer than 30 m), Santa Catarina terms, City of Sydney (not shareable), Italy PST portal (free GeoTIFF, EPSG:4326, CC BY 4.0; sheet size not published), Madeira 2 m file, Galicia licence, MASE WMS output, basemap.de URL change, BSH WCS outage, and the endpoint checks.

## Sources

- [Mapterhorn coverage](https://mapterhorn.com/) · [Mapterhorn PR #287 (AHN)](https://github.com/mapterhorn/mapterhorn/pull/287) · [Issue #371 (Scotland)](https://github.com/mapterhorn/mapterhorn/issues/371) · [Issue #304 (Italy)](https://github.com/mapterhorn/mapterhorn/issues/304)
- [Iconem Terrain Viewer national datasets](https://terrain-viewer.iconem.com/docs/features/national-datasets/)
- [DGT Portugal LiDAR](https://www.dgterritorio.gov.pt/levantamento-lidar-de-portugal-continental-0) · [CNIG Spain elevation models](https://centrodedescargas.cnig.es/CentroDescargas/modelos-digitales-elevaciones) · [Italy regional open LiDAR (TerraTrace)](https://terratrace.si/lidar/italy/open-data)
- [ČÚZK DMR5G ImageServer](https://ags.cuzk.gov.cz/arcgis2/rest/services/dmr5g/ImageServer) · [GUGiK NMT](https://www.geoportal.gov.pl/en/dane/numeryczny-model-terenu) · [IGN LiDAR HD offer](https://data.geopf.fr/annexes/ressources/documentation/Offre_Produit_LiDAR_2025-08.pdf) · [Lantmäteriet Markhöjdmodell API](https://geotorget.lantmateriet.se/geodataprodukter/markhojdmodell-nedladdning-api)
- [swisstopo 3D Tiles](https://docs.geo.admin.ch/visualize-data/3d-tiles.html) · [basemap.de 3D documentation](https://sgx.geodatenzentrum.de/web_public/gdz/dokumentation/deu/basemap.de_3d.pdf) · [basemap.de licence](https://sgx.geodatenzentrum.de/public/gdz/lizenz/deu/nutzungsbedingungen_basemapde.pdf) · [3D BAG web services](https://docs.3dbag.nl/en/delivery/webservices/) · [PLATEAU 3D Tiles](https://docs.plateauview.mlit.go.jp/datasets/3d-tiles/) · [Estonia 3D buildings](https://maaamet.ee/uudised/hoonete-3d-mudelid-nuud-kattesaadavad-avaandmetena)
- [USGS 3DEP on Planetary Computer](https://planetarycomputer.microsoft.com/dataset/group/3dep-lidar) · [NRCan HRDEM STAC](https://nrcan.github.io/CanElevation/stac-dem-mosaics/) · [LINZ elevation usage](https://github.com/linz/elevation/blob/master/docs/usage.md) · [NOAA coastal lidar registry](https://github.com/awslabs/open-data-registry/blob/main/datasets/noaa-coastal-lidar.yaml)
- [PGC DEM products and licence](https://www.pgc.umn.edu/guides/stereo-derived-elevation-models/pgc-dem-products-arcticdem-rema-and-earthdem/) · [ArcticDEM](https://www.pgc.umn.edu/data/arcticdem/) · [EarthDEM access](https://www.pgc.umn.edu/data/earthdem)
- [ANADEM on OpenTopography](https://portal.opentopography.org/datasetMetadata?otCollectionID=OT.082025.4674.1) · [Copernicus CCM access rules (EEA‑10)](https://dataspace.copernicus.eu/news/2025-7-4-updates-ccm-data-license-access-rules) · [Taiwan MOI DTM](https://dtm.moi.gov.tw/Home/About) · [Open urban data Singapore](https://ual.sg/project/open-urban-data-singapore/)
