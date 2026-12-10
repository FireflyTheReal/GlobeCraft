# Elevation research: sources (all rounds)

Companion to [ELEVATION_SOURCES.md](ELEVATION_SOURCES.md). Every portal, service, document and dataset cited across the ten research rounds and the hands-on checks (Nov–Dec 2026), grouped by region. Licences and resolutions are in the main file. Links were live when checked; agencies move URLs often (basemap.de, BSH and IGN already did).

## Global and baseline

- Mapterhorn: [mapterhorn.com](https://mapterhorn.com), [GitHub](https://github.com/mapterhorn/mapterhorn) (issues list the regional sources it ingests)
- Copernicus DEM GLO-30/GLO-90: [AWS open data](https://registry.opendata.aws/copernicus-dem/), [Copernicus Contributing Missions](https://spacedata.copernicus.eu)
- GEDTM30 global bare-earth DTM (OpenGeoHub, Zenodo); FABDEM (Univ. Bristol, CC BY-NC-SA)
- ANADEM South America bare-earth DTM (UFRGS/ANA)
- TechnicalGIS global LiDAR atlas (country-by-country "none known" list, reviewed 27 Oct 2026)
- Google Open Buildings 2.5D (building heights, Global South)
- PGC: [ArcticDEM / REMA / EarthDEM](https://www.pgc.umn.edu/data/), [STAC](https://polargeospatialcenter.github.io/stac-browser/), user guide
- GEBCO grid: [gebco.net](https://www.gebco.net); GLOBathy lake bathymetry (figshare)
- Digital Earth Africa: [digitalearthafrica.org](https://www.digitalearthafrica.org)
- OpenAerialMap, Zanzibar Mapping Initiative, World Bank Open Cities Africa
- Iconem (3D heritage scans), Overture/OSM buildings

## Europe

- **Netherlands:** [PDOK AHN](https://www.pdok.nl), [3D BAG](https://3dbag.nl), Kadaster 3D Basisvoorziening, [data.overheid.nl 3D tiles](https://data.overheid.nl), Rijkswaterstaat bathymetry (WCS)
- **Belgium:** Digitaal Vlaanderen DHMV II (WCS), Wallonia Géoportail LiDAR, Brussels UrbIS 3D
- **Luxembourg:** [data.public.lu](https://data.public.lu) LiDAR COGs
- **France:** [IGN LiDAR HD and RGE ALTI](https://geoservices.ign.fr), IGN wms-r and VPC, IGN DOM coverage, SHOM bathymetry ([data.shom.fr](https://data.shom.fr))
- **Germany:** [basemap.de](https://basemap.de) (LoD2 3D and DGM5 terrain-RGB, licence PDFs), state open-data portals (NRW, Bavaria, Thuringia, Saxony, Brandenburg, Berlin, Hamburg, Bremen INSPIRE), BSH bathymetry (WMS and ZIP; WCS disabled)
- **Switzerland:** [swisstopo swissALTI3D / swissSURFACE3D / swissBUILDINGS3D / swissBATHY3D](https://www.swisstopo.admin.ch)
- **Austria:** BEV ALS DTM/DSM COGs, [basemap.at](https://basemap.at), Vienna open data, Land Tirol tiris
- **Czechia:** [ČÚZK](https://geoportal.cuzk.cz) DMR 5G / DMP 1G
- **Poland:** [GUGiK geoportal](https://www.geoportal.gov.pl) NMT/NMPT
- **Slovakia:** ÚGKK ZBGIS LiDAR DMR 5.0
- **Hungary:** Lechner Tudásközpont
- **Slovenia:** ARSO/GURS LiDAR (eVode)
- **Croatia:** DGU geoportal
- **Italy:** MASE Piano Straordinario di Telerilevamento (sim.mase.gov.it download, WMS RGB-only, manual and geocorsi tutorial); regional portals: South Tyrol, Valle d'Aosta, Veneto, Emilia-Romagna, Tuscany (CC BY-NC-ND), Lazio, Campania terramare, Naples CMN lidar_cmn (CC BY-SA), Puglia, Basilicata, Calabria, Sicily terramare
- **Spain:** [CNIG Centro de Descargas](https://centrodedescargas.cnig.es) (PNOA LiDAR, MDT50cm), PNOAExplorer, datos.gob.es PNOA, ICGC Catalonia terrain, Basque GeoEuskadi, Galicia Xunta (PNOA, CC BY 4.0), ICV Valencia, REDIAM Andalusia, GRAFCAN Canaries, IDEIB Balearics, Madrid IDEM and 3D buildings, Madrid datos
- **Portugal:** DGT LiDAR, Madeira IRIG (MDT_2m.zip, WCS, catalogue), Azores
- **UK and Ireland:** Defra Survey Data Download, Scottish LiDAR (AWS), Welsh LiDAR COGs (DataMapWales), OSNI, GSI Ireland LiDAR, UKHO ADMIRALTY bathymetry (CoreTrustSeal)
- **Nordics and Baltics:** [Denmark Dataforsyningen DHM](https://dataforsyningen.dk), Faroe Islands, [Kartverket / Geonorge WCS](https://www.geonorge.no), [Lantmäteriet](https://www.lantmateriet.se), [NLS Finland](https://www.maanmittauslaitos.fi), Iceland LMÍ ÍslandsDEM, Estonia Maa- ja Ruumiamet, Latvia LĢIA, Lithuania (CC BY-NC)
- **Southeast Europe:** Greece Ktimatologio, Cyprus DLS, Malta MSDI (CC BY-NC), Romania ANCPI, Bulgaria, Serbia RGZ, Montenegro, North Macedonia AKN, Albania ASIG, Kosovo AKK, Bosnia FBiH katastar.ba (request-only), Moldova
- **Seas:** EMODnet Bathymetry, Copernicus Open Waters, BSHC Baltic

## North America and Caribbean

- **USA:** [USGS 3DEP](https://www.usgs.gov/3d-elevation-program) (AWS EPT/COPC), NOAA Digital Coast and CUDEM, NOAA Great Lakes bathymetry
- **Canada:** [NRCan HRDEM / CanElevation](https://open.canada.ca)
- **Mexico:** INEGI continuo de elevaciones and LiDAR (terms PDFs)
- **Caribbean:** World Bank CHARIM LiDAR (Dominica, Grenada, St Lucia, St Vincent, Belize), Haiti LiDAR

## South America

- **Brazil:** IBGE MDE (terms page; 20/40/20 m), São Paulo GeoSampa (MDT/MDS, ODbL), DataGEO SP, Rio de Janeiro data.rio, Niterói (Zenodo), PE3D Pernambuco, Santa Catarina SIGSC/GeoLab (IDESC/SEPLAN attribution), Belo Horizonte BHGEO, IAT Paraná, Bahia tender docs, IDE-DF
- **Others:** Argentina IGN, Chile geoportal.cl and CEDEUS, Colombia IGAC/IDECA Bogotá (CC BY-NC), Ecuador SIGTierras, Peru GeoIDEP / IGN MapServer and CENEPRED (rendered only), Uruguay IDEuy (open by decree)

## Asia and Middle East

- **Japan:** [GSI elevation tiles](https://maps.gsi.go.jp/development/), [PLATEAU](https://www.mlit.go.jp/plateau/)
- **Korea:** NGII, MOLIT V-World, Seoul S-Map, data.go.kr
- **Taiwan:** MOI DEM on data.gov.tw, NLSC 3D
- **Hong Kong:** CSDI portal LiDAR and 3D
- **Singapore:** SLA / URA 3D
- **India:** Bhuvan / NRSC CartoDEM (30 m)
- **Indonesia:** DEMNAS (BIG)
- **Philippines:** LiPAD / Phil-LiDAR (UP DREAM), Taal
- **Israel:** Survey of Israel open data
- **Gulf:** Dubai Pulse, Abu Dhabi, Qatar CGIS / GISnet (government-only), Saudi GEOSA FAQ (registration; GASGI 3 m DTM internal)

## Africa

- **South Africa:** NGI, Cape Town open data LiDAR, Johannesburg, eThekwini, Tshwane
- **East Africa:** Kigali, Kenya RCMRD 30 m SRTM (ODbL), WRI Kenya, Nairobi Kibera drone (TUMI, KUSP docs), Ramani Huria
- **West and North Africa:** Ghana GARID (Accra LiDAR, unpublished), Lagos OSSG (proprietary), ESA Egypt notes, Ahram on Egypt's 2025 Open Data Policy

## Oceania

- **Australia:** [Geoscience Australia ELVIS](https://elevation.fsdf.org.au), NSW Spatial Services and Digital Twin (copyright page), Queensland (CC BY-SA), Victoria (CC BY-NC), ACTmapi, South Australia, WA Landgate, NT DEM, Melbourne photomesh, Brisbane, AusSeabed
- **New Zealand:** [LINZ Data Service](https://data.linz.govt.nz) (layers and indexes), LINZ/NIWA bathymetry
- **Pacific:** New Caledonia DITTT / Géorep, French Polynesia Tefenua and data.gouv.fr, SPC/PCRAFI

## Licence and access evidence for "none located" rows

- TechnicalGIS atlas: 174 of 237 countries "none known" (27 Oct 2026)
- Egypt: Decree 1013/1971 (military approval for maps); 2025 Open Data Policy exclusions
- Bosnia: katastar.ba terms (written request, fees, purpose-limited)
- Peru: IGN MapServer "Copyright IGN", no licence
- City of Sydney: Right to Know request (no open LiDAR)
- Qatar GISnet, Saudi GEOSA, Turkey HGM (paid), China/Russia/Iran/North Korea (classified)
