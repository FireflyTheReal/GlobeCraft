# Credits

GlobeCraft only shows the world because many people and organisations publish their
maps, data and code openly. Thank you. Please respect each service's terms of use;
the app shows the matching attribution on screen while a source is in use.

## Project

- **GlobeCraft** by Julien Foss ([@FireflyTheReal](https://github.com/FireflyTheReal)), MIT licence.
- Based on **[EarthCraft](https://github.com/therichronicles/EarthCraft)** by
  @therichronicles and @PixelSoftwareStudios (MIT). Its copyright notice is kept in
  [LICENSE](LICENSE).

## Logo

| Source | Used for | Terms |
| --- | --- | --- |
| Bohème Star projection by Dr.-Ing. Rolf Böhm ([boehmwanderkarten.de](https://www.boehmwanderkarten.de/kartographie/is_netze_stars.html)) | The geometry of both logos: Bloom (5 tips) and the app icon (infinitely many tips), computed by `scripts/generate_logos.py` | Projection formulas published by the author |
| [Natural Earth](https://www.naturalearthdata.com/) 1:110m physical land | The continents in the logos, downloaded by the logo script from the official site | Public domain |
| [Manrope](https://github.com/sharanda/manrope) by Mikhail Sharanda | The GlobeCraft wordmark, converted to outlines | SIL Open Font License 1.1 |
| [Barlow](https://github.com/jpt/barlow) by Jeremy Tribby | The text of the Android app (Regular, Medium and SemiBold); its licence is in the app (`licences/Barlow-OFL.txt`) | SIL Open Font License 1.1 |

## Typeface

| Source | Used for | Terms |
| --- | --- | --- |
| [Open Sans](https://github.com/googlefonts/opensans) by the Open Sans Project Authors | The desktop's interface and map names ([assets/fonts](assets/fonts)) | SIL Open Font License 1.1 |

## Imagery and terrain

| Source | Used for | Terms |
| --- | --- | --- |
| [Esri World Imagery](https://www.arcgis.com/home/item.html?id=10df2279f9684e4a9f6a7f08febac2a9) — Esri, Maxar, Earthstar Geographics and the GIS user community | Satellite basemap | Esri terms of use; attribution shown in the app |
| [Sentinel-2 cloudless 2016](https://s2maps.eu) by EOX IT Services GmbH (contains modified Copernicus Sentinel data 2016 & 2017) | Open satellite basemap, offline regions | CC BY 4.0 |
| [Esri World Imagery Wayback](https://livingatlas.arcgis.com/wayback/) | Historical imagery by date | Esri terms of use |
| [OpenStreetMap](https://www.openstreetmap.org/copyright) contributors | Streets basemap, place details, road geometry (Overpass) | ODbL; [tile usage policy](https://operations.osmfoundation.org/policies/tiles/) |
| [OpenTopoMap](https://opentopomap.org/about) | Topographic basemap | CC BY-SA; data © OpenStreetMap contributors, SRTM |
| [Mapterhorn](https://mapterhorn.com/) | 3D terrain elevation | See the Mapterhorn attribution page (Copernicus DEM and national elevation models) |
| [AHN](https://www.ahn.nl/), Rijkswaterstaat, via PDOK | Netherlands 0.5 m terrain over Mapterhorn | CC0 |
| [NMT](https://www.geoportal.gov.pl/), Główny Urząd Geodezji i Kartografii | Poland 1 m terrain over Mapterhorn | CC BY 4.0 |
| [DMR 5G](https://geoportal.cuzk.gov.cz/), ČÚZK | Czechia 2 m terrain over Mapterhorn | CC BY 4.0 |
| [DTM](https://geoservices9.civis.bz.it/), Autonome Provinz Bozen – Südtirol | South Tyrol 0.5 m terrain over Mapterhorn | CC0 |
| [DTM RER 2022, 2023–24 and 2025–26, and Bologna's 2023 DTM](https://geoportale.regione.emilia-romagna.it/), Regione Emilia-Romagna | Emilia-Romagna 0.5 m terrain over Mapterhorn | CC BY 4.0 |
| [QldDem](https://www.qld.gov.au/environment/land/title/mapping), State of Queensland | Queensland 1 m terrain over Mapterhorn | CC BY-SA 4.0 (streamed and cached on the user's computer only) |
| [3DEP](https://www.usgs.gov/3d-elevation-program), U.S. Geological Survey (The National Map) | USA terrain, up to 1 m, over Mapterhorn | Public domain |
| [RGE ALTI](https://geoservices.ign.fr/rgealti), IGN, via the Géoplateforme | France 1 m terrain over Mapterhorn | Licence Ouverte 2.0 |
| [Open Waters Seascape](https://openwaters.io/charts/seascape#license) — © Open Water Software, LLC (EMODnet, GEBCO and lake surveys) | The Seafloor (sea depths under the water's colour) | CC BY 4.0; not for navigation |
| [ETOPO 2022](https://www.ncei.noaa.gov/products/etopo-global-relief-model), NOAA National Centers for Environmental Information, via the NOAA PIFSC ERDDAP | Coarse global heights (5′ grid, to both poles) for 3D terrain while offline or when the terrain server fails | Public domain (U.S. Government work) |
| [ArcticDEM](https://www.pgc.umn.edu/data/arcticdem/) and [REMA](https://www.pgc.umn.edu/data/rema/), Polar Geospatial Center (NSF-OPP awards 1043681, 1559691, 1542736 and 1810976); EGM2008 geoid via PGC | Arctic (outside Alaska) and Antarctic 2 m terrain over Mapterhorn | CC BY 4.0 |
| [HRDEM Mosaic](https://open.canada.ca/data/en/dataset/0fe65119-e96e-4a57-8bfe-9d9245fba06b), Natural Resources Canada | Canada 1–2 m terrain and surface over Mapterhorn | Open Government Licence – Canada |
| [New Zealand LiDAR 1 m DEM and DSM](https://github.com/linz/elevation), Toitū Te Whenua Land Information New Zealand | New Zealand 1 m terrain and surface over Mapterhorn | CC BY 4.0 |
| [NASA GIBS](https://nasa-gibs.github.io/gibs-api-docs/) | Night lights layer (VIIRS Black Marble 2016); the polar caps past the Web Mercator limit (the Arctic: Blue Marble with shaded relief and bathymetry, EPSG:3413; the Antarctic: MODIS Terra true colour of 21 December 2025, EPSG:3031), streamed and, at about 1.6 km a pixel, built into the app (`crates/globecraft-render/assets/polar/`) | NASA imagery is not copyrighted; credit NASA Earth Observatory / GIBS |
| [NASA SVS 4851](https://svs.gsfc.nasa.gov/4851/) — NASA/Goddard Space Flight Center Scientific Visualization Studio | Milky Way background (bundled, reduced) | NASA media guidelines; see [assets/sky/README.md](assets/sky/README.md) |
| [HYG Database 4.1](https://github.com/astronexus/HYG-Database) — David Nash | Stars of the phone's night sky: places, brightness, distances, names (bundled, reduced) | CC BY-SA 4.0; see [assets/stars](crates/globecraft-data/assets/stars/README.md) |
| [AT-HYG Database 3.2](https://github.com/astronexus/ATHYG-Database) — David Nash | The faint stars of the phone's night sky drawn nearer (bundled, reduced) | CC BY-SA 4.0; see [assets/stars](crates/globecraft-data/assets/stars/README.md) |
| [OpenNGC](https://github.com/mattiaverga/OpenNGC) — Mattia Verga | Galaxies, nebulae and star clusters of the phone's night sky (bundled, reduced) | CC BY-SA 4.0; see [assets/stars](crates/globecraft-data/assets/stars/README.md) |
| [ESO](https://www.eso.org/public/images/), [ESA/Hubble](https://esahubble.org/images/) and [NOIRLab](https://noirlab.edu/public/images/) picture archives | 176 pictures of galaxies, nebulae and clusters in the phone's night sky (bundled; turned, cut and faded) | CC BY 4.0; who took each stands in [sky-pictures.tsv](crates/globecraft-data/assets/stars/sky-pictures.tsv) and on its card |
| [CGI Moon Kit](https://svs.gsfc.nasa.gov/4720/) — NASA's Scientific Visualization Studio, LRO; Mars: USGS Astrogeology; Jupiter: NASA/JPL/Space Science Institute; Saturn: [Solar System Scope](https://www.solarsystemscope.com/textures/) | The discs of the Moon and the planets drawn near (bundled, reduced) | Public domain; Jupiter free with the credit; Saturn CC BY 4.0; see [assets/planets](crates/globecraft-render/assets/planets/README.md) |
| [JPL Horizons](https://ssd.jpl.nasa.gov/horizons/) | The orbits of the planets' moons are fitted to it | Public domain |
| [d3-celestial](https://github.com/ofrohn/d3-celestial) — © 2015 Olaf Frohn | The constellations' figures and names (bundled) | BSD-3-Clause; [licence](crates/globecraft-data/assets/stars/d3-celestial-LICENSE.txt) |
| [Yale Bright Star Catalogue, 5th revised edition](http://tdc-www.harvard.edu/catalogs/bsc5.html) — Hoffleit & Warren, Yale University Observatory; copy by the Harvard-Smithsonian CfA Telescope Data Center | The 9,096 naked-eye stars (bundled, reduced) | Freely distributed by its compilers and NASA HEASARC / CDS; see [crates/globecraft-render/assets/stars/README.md](crates/globecraft-render/assets/stars/README.md) |
| [HYG Database 4.1](https://github.com/astronexus/HYG-Database) — David Nash | Stars of the night sky: places, brightness, distances, names (bundled, reduced) | CC BY-SA 4.0; see [assets/stars](crates/globecraft-data/assets/stars/README.md) |
| [AT-HYG Database 3.2](https://github.com/astronexus/ATHYG-Database) — David Nash | The faint stars of the night sky drawn nearer (bundled, reduced) | CC BY-SA 4.0; see [assets/stars](crates/globecraft-data/assets/stars/README.md) |
| [OpenNGC](https://github.com/mattiaverga/OpenNGC) — Mattia Verga | Galaxies, nebulae and star clusters of the night sky (bundled, reduced) | CC BY-SA 4.0; see [assets/stars](crates/globecraft-data/assets/stars/README.md) |
| [ESO](https://www.eso.org/public/images/), [ESA/Hubble](https://esahubble.org/images/) and [NOIRLab](https://noirlab.edu/public/images/) picture archives | 176 pictures of galaxies, nebulae and clusters in the night sky (bundled; turned, cut and faded) | CC BY 4.0; who took each stands in [sky-pictures.tsv](crates/globecraft-data/assets/stars/sky-pictures.tsv) and on its card |
| [CGI Moon Kit](https://svs.gsfc.nasa.gov/4720/) — NASA's Scientific Visualization Studio, LRO; Jupiter: NASA/JPL-Caltech/SSI/SwRI/MSSS/ASI/INAF/JIRAM/Björn Jónsson; Saturn: [Solar System Scope](https://www.solarsystemscope.com/textures/); the others by world | The pictures of the worlds that come with the app | Public domain, CC BY 3.0 (Jupiter), CC BY 4.0 (Saturn, Uranus, Neptune) or free with the credit; see [assets/planets](crates/globecraft-render/assets/planets/README.md) |
| [Solar Dynamics Observatory](https://sdo.gsfc.nasa.gov/data/) — Courtesy of NASA/SDO and the AIA, EVE, and HMI science teams | Today's pictures of the Sun | Public domain (NASA) |
| [JPL DE440](https://ssd.jpl.nasa.gov/planets/eph_export.html) — NASA/JPL-Caltech | The places of the Sun and the Moon at the eclipses (`scripts/eclipses.py`) | Public domain |
| [Five Millennium Catalogs of Eclipses](https://eclipse.gsfc.nasa.gov/) — Eclipse Predictions by Fred Espenak, NASA's GSFC | What the eclipses worked out here were held against (nothing of it is in the app) | Free with the credit |
| [USNO Earth orientation](https://maia.usno.navy.mil/) — US Naval Observatory | The turning of the Earth, measured and forecast | Public domain |
| [Cassini UVIS](https://pds-rings.seti.org/cassini/uvis/) — NASA/JPL-Caltech/LASP, PDS Ring-Moon Systems Node, COUVIS_8001 | How dense Saturn's rings are (`scripts/saturn_rings.py`) | Public domain |
| [NOAA Space Weather Prediction Center](https://www.swpc.noaa.gov/) | The aurora forecast; sunspots, flares and the index Kp in the Sun's tab | US Government work, public domain |
| [JPL Horizons](https://ssd.jpl.nasa.gov/horizons/) and the [Small-Body Database](https://ssd.jpl.nasa.gov/tools/sbdb_query.html) — NASA/JPL-Caltech | The orbits of the planets' moons are fitted to Horizons; 11,848 orbits of asteroids and comets (bundled), the comets of now and the asteroids passing the Earth (live) | Public domain |
| [d3-celestial](https://github.com/ofrohn/d3-celestial) — © 2015 Olaf Frohn | The constellations' figures and names (bundled) | BSD-3-Clause; [licence](crates/globecraft-data/assets/stars/d3-celestial-LICENSE.txt) |
| [NASA Solar System Treks](https://trek.nasa.gov/) — NASA/JPL-Caltech; the maps by NASA, USGS Astrogeology, ASU (LROC), CNSA/CLEP (Chang'e 2), JHUAPL and Carnegie (MESSENGER), DLR, SSI, UCLA/MPS/IDA (Dawn), LPI and the University of Arizona | The imagery of the Moon, Mercury, Venus, Ceres, Vesta and the moons of Jupiter and Saturn | Public domain or free with the credit, which the globe shows |
| Mars: [CTX mosaic](https://murray-lab.caltech.edu/CTX/) — NASA/JPL/MSSS/The Murray Lab; served by Esri; heights [HRSC and MOLA blended](https://astrogeology.usgs.gov/search/map/mars_mgs_mola_mex_hrsc_blended_dem_global_200m), NASA, ESA/DLR/FU Berlin, USGS | Mars's imagery of 5 m and its relief | Free with the credit; Esri's terms of use for the service |
| [LRO LOLA](https://astrogeology.usgs.gov/search/map/moon_lro_lola_dem_118m) — NASA/GSFC, USGS Astrogeology | The Moon's relief (`scripts/moon_heights.py`) | Public domain |
| [Tianwen-1 MoRIC](https://clpds.bao.ac.cn/en/web/enmanager/mars1) — CNSA/CLEP, NAOC/GRAS; Liu et al. 2024 (doi 10.1016/j.scib.2024.04.045); tiles by the [CDS](https://alasky.cds.unistra.fr/), Université de Strasbourg/CNRS | Mars in true colour (`scripts/world_maps.py`) | The CDS's tiles ODbL 1.0, and so is our archive of them; credit NAOC/GRAS |
| [USGS Astrogeology](https://astrogeology.usgs.gov/) — NASA MESSENGER, Magellan, Dawn (DLR), Cassini (M. Bland), New Horizons and Voyager 2 (P. Schenk, LPI) | Heights of Mercury, Venus, Ceres, Vesta, Enceladus, Pluto and Charon; the maps of Pluto, Charon, Triton and Titan (`scripts/world_maps.py`) | Public domain |
| [NAIF](https://naif.jpl.nasa.gov/) shape kernels and the [PDS Small Bodies Node](https://pdssbn.astro.umd.edu/) — NASA/JPL-Caltech; NEAR, Hayabusa (JAXA; Gaskell), OSIRIS-REx (UA), Lucy (SwRI), DART (JHUAPL), New Horizons (Porter et al. 2024), Deep Impact, EPOXI; ESA/Rosetta/MPS for OSIRIS Team; ESA/Mars Express (DLR); Psyche: Shepard et al. 2021; Cassini: Hyperion and ten small moons of Saturn by P. Thomas (Saturn Small Moon Shape Models V1.0), Phoebe by Weirich, Gaskell et al. (doi:10.26033/3k3c-5713) | The true shapes of 28 small worlds (`scripts/shapes.py`) | Free with the credit |
| [Gazetteer of Planetary Nomenclature](https://planetarynames.wr.usgs.gov/) — IAU, USGS Astrogeology | 15,543 names of places on 17 worlds (bundled) | Public domain |
| [Wikidata](https://www.wikidata.org/) | Which Wikipedia articles tell of them (bundled) | CC0 |

## Borders and place names

| Source | Used for | Terms |
| --- | --- | --- |
| [OpenStreetMap](https://www.openstreetmap.org/copyright) contributors | Every border from country to municipality, disputed lines, place names | ODbL |
| [OpenMapTiles](https://openmaptiles.org/) schema, served by [OpenFreeMap](https://openfreemap.org/) | Vector tiles carrying those borders and names | OpenMapTiles CC BY 4.0; OpenFreeMap free service, attribution shown in the app |
| [Natural Earth](https://www.naturalearthdata.com/) | Countries and major cities (1:110m, bundled), shown before the first tile arrives and used to find the country under the camera; Antarctica's land and ice shelves (1:50m), which the time zone workflow divides into the continent's time sectors; France's outline (1:10m, simplified, bundled), which keeps IGN's relief inside France; the map of the sea (1:10m land, 1:50m lakes, bundled) a ship's way is worked out on | Public domain |
| [timezone-boundary-builder](https://github.com/evansiroky/timezone-boundary-builder) | Time zones (from OpenStreetMap), simplified by the time zone workflow | ODbL |
| [Overture Maps Foundation](https://docs.overturemaps.org/attribution/) buildings: OpenStreetMap contributors, Microsoft ML Building Footprints, Google Open Buildings, Esri Community Maps and national sources | The Buildings layer: outlines, heights and floor counts, streamed from Overture's PMTiles | ODbL; attribution shown in the app |
| [Panoramax](https://panoramax.fr/) contributors | The Street-level photos layer: where photos were taken, and a picked photo | Mostly CC BY-SA 4.0 (each photo's licence and producers are shown with it) |
| [Mapillary](https://www.mapillary.com/) contributors | The same layer, with the user's key | CC BY-SA 4.0; Mapillary's terms. Their logo on each photo is their own artwork, taken unchanged from [mapillary-js](https://github.com/mapillary/mapillary-js) (MIT) |
| [Wikimedia Commons](https://commons.wikimedia.org/) contributors | The Photos of places layer: where photos were taken, and a picked photo | Each photo's own licence, shown with its author and a link to its page |
| [Panomax](https://www.panomax.com/) and the cameras' owners | Live webcams layer: 360° and wide panoramas | © Panomax and the camera's owner; shown live with a link to the camera |
| [Foto-Webcam.eu](https://www.foto-webcam.eu/) | Live webcams layer: Alpine cameras | © Foto-Webcam.eu and the operators; each picture links to its camera's page |
| [Fintraffic Digitraffic](https://www.digitraffic.fi/en/road-traffic/) | Live webcams layer: Finnish road-weather cameras | CC BY 4.0 |
| [DGT](https://nap.dgt.es/) (Dirección General de Tráfico) | Live webcams layer: Spanish road cameras (DATEX II) | DGT terms; credited in the app |
| [NZ Transport Agency Waka Kotahi](https://www.nzta.govt.nz/) | Live webcams layer: New Zealand road cameras | NZTA terms; credited in the app |
| [Transport for London](https://tfl.gov.uk/info-for/open-data-users/) | Live webcams layer: London JamCams | Powered by TfL Open Data |
| [USGS Volcano Hazards Program](https://volcview.wr.usgs.gov/) | Live webcams layer: volcano cameras (Alaska, Cascades, Hawaii, Yellowstone) | Public domain |
| [GeoNet](https://www.geonet.org.nz/) | Live webcams layer: New Zealand volcano cameras | GeoNet data policy; credited in the app |
| [USGS HIVIS](https://apps.usgs.gov/hivis/) | Live webcams layer: river cameras at stream gauges | Public domain |
| [Caltrans](https://cwwp2.dot.ca.gov/documentation/cctv/cctv.htm) | Live webcams layer: California highway cameras | Public |
| [Virginia DOT (511 Virginia)](https://511.vdot.virginia.gov/) | Live webcams layer: Virginia road cameras | VDOT terms; credited in the app |
| [Open Data Hub (NOI Techpark)](https://opendatahub.com/) | Live webcams layer: South Tyrol and Dolomites cameras, A22 Brenner motorway | CC0 records; pictures by each camera's operator, credited in the app |
| [Roundshot](https://www.roundshot.com/) (Seitz Phototechnik) | Live webcams layer, when turned on: 360° livecams | © Roundshot and each camera's owner; credited and linked in the app. Roundshot shares its pictures with others through partners (Windy among them), so the service is off by default |
| [Delaware DOT (DelDOT)](https://deldot.gov/map/) | Live webcams layer: Delaware road cameras (live video, and a still from it) | Public; credited in the app |
| [Maryland DOT SHA, CHART](https://chart.maryland.gov/) | Live webcams layer: Maryland road cameras (live video, a still from it) | Public data feeds; credited in the app |
| [NYC DOT](https://webcams.nyctmc.org/) | Live webcams layer: New York City traffic cameras | Public; credited in the app |
| [City of Toronto](https://open.toronto.ca/dataset/traffic-cameras/) | Live webcams layer: RESCU traffic cameras | Open Government Licence – Toronto |
| [City of Calgary](https://data.calgary.ca/) | Live webcams layer: traffic cameras | Open Government Licence – City of Calgary |
| [DriveBC / DataBC](https://catalogue.data.gov.bc.ca/dataset/6b39a910-6c77-476f-ac96-7b4f18849b1c) | Live webcams layer: British Columbia highway cameras with their direction | Open Government Licence – British Columbia |
| [Transport Department, HKSAR (DATA.GOV.HK)](https://data.gov.hk/en-data/dataset/hk-td-tis_2-traffic-snapshot-images) | Live webcams layer: Hong Kong traffic snapshots | DATA.GOV.HK terms of use, attribution |
| [LTA via data.gov.sg](https://data.gov.sg/) | Live webcams layer: Singapore traffic images | Singapore Open Data Licence 1.0 |
| [ARSO](https://meteo.arso.gov.si/) | Live webcams layer: Slovenian weather cameras ("Vir: ARSO") | Free reuse with credit |
| [MET Norway](https://obs-view.met.no/obswebcam/) | Live webcams layer: station cameras | Published for free use outside MET |
| [AviationWX.org](https://aviationwx.org/) | Live webcams layer: airfield cameras with headings and their recent frames | Free tier with attribution: "Weather data from AviationWX.org" |
| [Vegagerðin](https://www.vegagerdin.is/) | Live webcams layer: Icelandic road cameras | Open WFS; the source must be credited |
| CARS 511 maps (Colorado DOT, Minnesota DOT, NYSDOT), Iteris maps (South Dakota, Montana, South Carolina DOTs), TxDOT ITS | Live webcams layer, when turned on | Their maps' own feeds, no published terms; credited in the app, off by default |
| FAA Weather Camera Program, Statens vegvesen (NLOD), 511 Nova Scotia, SANRAL i-TRAFFIC | Live webcams layer, with credentials the user asks each for | Each service's terms; credited in the app |
| [Iowa DOT](https://www.511ia.org/), [Illinois DOT](https://www.gettingaroundillinois.com/) | Live webcams layer: road cameras (Iowa's live video too) | CC BY 4.0 (Iowa); CC BY-SA 2.0 (Illinois) |
| [City of Austin](https://data.austintexas.gov/d/b4k4-adkb), [City of Vancouver](https://opendata.vancouver.ca/explore/dataset/web-cam-url-links/) | Live webcams layer: traffic cameras | Public domain (Austin); Open Government Licence – Vancouver |
| [NOAA NDBC](https://www.ndbc.noaa.gov/buoycams.shtml), [NOAA GML](https://gml.noaa.gov/obop/) | Live webcams layer: buoy cameras, observatory cameras | US Government work, public domain |
| [Japan Meteorological Agency](https://www.data.jma.go.jp/vois/data/obs/volcam/volcam.php) | Live webcams layer: volcano cameras and their last hour | JMA website terms (Government of Japan Standard Terms of Use, CC BY 4.0 compatible): "Source: Japan Meteorological Agency website" |
| North Dakota DOT, MoDOT, Seattle DOT, Kentucky Transportation Cabinet (GoKY, TRIMARC), New Mexico DOT (NMRoads), Monteput / Government of Montenegro (IPCamLive) | Live webcams layer, when turned on | Their maps' own feeds or cameras shown for viewing, no published terms; credited in the app, off by default |
| National Park Service, City of Ottawa, DriveNC (NCDOT), OnTheSnow (Mountain News Partner API) | Live webcams layer, with the user's key or certificate | Each service's terms (Ottawa: Open Government Licence – City of Ottawa); credited in the app |
| [U.S. Antarctic Program](https://www.usap.gov/videoclipsandmaps/) (NSF), [AMRDC](https://amrdc.ssec.wisc.edu/) (University of Wisconsin–Madison, NSF; NIWC) | Live webcams layer: Antarctic station and weather-station cameras | US Government work (USAP); AMRDC asks for acknowledgement; credited in the app |
| [British Antarctic Survey](https://www.bas.ac.uk/data/our-data/images/webcams/), [Australian Antarctic Division](https://www.antarctica.gov.au/antarctic-operations/webcams/) | Live webcams layer, when turned on: research-station cameras | © UKRI/BAS and © Commonwealth of Australia: personal, non-commercial viewing only; off by default |
| [Trafikverket](https://data.trafikverket.se/) | Live webcams layer, with the user's key: Swedish road cameras | Trafikverket open data terms |
| WSDOT, OHGO (Ohio DOT), TripCheck (Oregon DOT), Live Traffic NSW (CC BY), QLDTraffic (CC BY 4.0), Korea ITS, and the IBI "511" sites | Live webcams layer, with the user's own key for each | Each service's API terms; credited in the app |
| [Via Lietuva (eismoinfo.lt)](https://eismoinfo.lt/) | Live webcams layer, when turned on: Lithuanian road cameras | Its website's list; credited in the app |
| [Windy Webcams](https://www.windy.com/webcams) | Live webcams layer, with the user's key: worldwide webcams | "Webcams provided by windy.com"; Windy's API terms |

## Search

| Source | Used for | Terms |
| --- | --- | --- |
| [Nominatim](https://nominatim.org/) (OpenStreetMap) | Place and address search | ODbL; [usage policy](https://operations.osmfoundation.org/policies/nominatim/) |
| [Photon](https://photon.komoot.io/) by komoot | Search suggestions while typing | ODbL data; fair use |
| [Wikimedia Commons](https://commons.wikimedia.org/) | Photo search (opens in the browser) | Per-file licences |

## Live layers

| Source | Used for | Terms |
| --- | --- | --- |
| [OpenSky Network](https://opensky-network.org/) | Aircraft positions | Non-commercial use, rate-limited; attribution |
| [ADSB.lol](https://www.adsb.lol/) | Aircraft positions near you, the picked flight's track | ODbL |
| [VRS standing data](https://github.com/vradarserver/standing-data), published by ADSB.lol | Where flights go from and to | CC0 |
| [CelesTrak](https://celestrak.org/) | Satellite orbital elements (stations, GNSS, weather and brightest groups) | Free to use with attribution |
| [OpenSeaFeed](https://openseafeed.com/) | Ship (AIS) positions | Service terms |
| [EUMETSAT](https://www.eumetsat.int/) | Meteosat (MTG) lightning flashes with the user's own key, and live MTG GeoColour pictures (EUMETView) | EUMETSAT data policy |
| [Open Waters AIS](https://openwaters.io/ais/) (Open Water Software, LLC) | Ship (AIS) positions in and around the view when OpenSeaFeed fails, without an account; each source's attribution (AISHub, aisstream.io, BarentsWatch under NLOD, …) is shown with its ships | Per source; personal use free |
| [Wikidata](https://www.wikidata.org/) | The world's ports: UN/LOCODEs, positions and names (bundled), which a ship's reported destination is matched with | CC0 |
| [Fintraffic Digitraffic](https://www.digitraffic.fi/) | Finnish ship positions (fallback) | CC BY 4.0 |
| [RainViewer](https://www.rainviewer.com/) | Precipitation radar | Free for personal, educational and small community use; attribution |
| [Matt Eason's cloud map](https://clouds.matteason.co.uk/) (from EUMETSAT and other satellite data) | Global clouds | Attribution |
| [TomTom](https://developer.tomtom.com/) | Traffic flow (your own API key) | TomTom terms |
| [GDACS](https://www.gdacs.org/) — Global Disaster Alert and Coordination System (European Commission JRC, UN OCHA), from JTWC, NHC and the regional centres' advisories | Tropical cyclones: tracks, forecast cones, wind radii | Free use with credit (GDACS terms) |
| [NOAA GOES-R Geostationary Lightning Mapper](https://registry.opendata.aws/noaa-goes/) — GOES-19 and GOES-18 GLM L2 flashes, NOAA Open Data Dissemination on AWS | Lightning: the last five minutes of flashes | US government data, no restrictions; NOAA credited |
| [IGN LiDAR HD](https://geoservices.ign.fr/lidarhd) — Institut national de l'information géographique et forestière, classified airborne LiDAR as Entwine Point Tiles | Point clouds: the LiDAR points round the view, close up over France | Licence Ouverte 2.0 (Etalab); IGN credited |
| [3D BAG](https://3dbag.nl/) by tudelft3d and 3DGI, from the Dutch BAG and AHN | Buildings: the Netherlands' buildings as built (LoD2.2), in place of the blocks | CC BY 4.0 |
| [basemap.de 3D](https://basemap.de/) — Bund and Länder, provided by the BKG | Buildings: Germany's LoD2 buildings, in place of the blocks | CC BY 4.0; © basemap.de / BKG |
| [swisstopo swissBUILDINGS3D](https://www.swisstopo.admin.ch/en/landscape-model-swissbuildings3d-3-0-beta) | Buildings: Switzerland's buildings, in place of the blocks | swisstopo open data: free use with credit |
| [PLATEAU](https://www.mlit.go.jp/plateau/), Ministry of Land, Infrastructure, Transport and Tourism of Japan | Buildings: Japanese cities' LoD2 buildings, in place of the blocks | CC BY 4.0 (PLATEAU site policy) |
| [Maa- ja Ruumiamet](https://geoportaal.maaamet.ee/eng/spatial-data/geo3d/3d-data-p836.html) (Estonian Land and Spatial Development Board), 3D buildings LoD2 (service of March 2025) | Buildings: Estonia's LoD2 buildings, in place of the blocks | [Open data licence](https://geoportaal.maaamet.ee/opendata-licence) (2025): credit the board, the dataset and its date |
| [shapefile](https://github.com/tmontaigu/shapefile-rs) and [proj4rs](https://github.com/3liz/proj4rs) | Shapefiles, and the national grids they come in | MIT; MIT or Apache-2.0 |
| [draco-core](https://github.com/Filyus/draco-rust) and [meshoptimizer](https://github.com/zeux/meshoptimizer) (Rust `meshopt`) | Decoding the national building models' compressed meshes | Apache-2.0; MIT |
| [OpenAQ](https://openaq.org/) — air quality measurements gathered from government and research monitors | Air quality: each station's newest PM2.5 reading (with the user's key) | OpenAQ terms; each provider's licence (mostly CC BY 4.0); OpenAQ and its providers credited |
| [NASA GIBS](https://nasa-gibs.github.io/gibs-api-docs/), GHRSST MUR (JPL PO.DAAC) | Sea ice of the day (library) | NASA open data |

## AI assistant providers

The assistant talks only to the provider you choose, with your own key: Anthropic,
OpenAI, Google Gemini, OpenRouter, Ollama or any OpenAI-compatible server.

## Code

GlobeCraft is built with Rust and many open-source crates (egui/eframe, glam, rayon,
reqwest, tokio, rstar, geo-index, fluent, kml, rusqlite and others); their licences are
listed by `cargo about` or in each crate. [sofars](https://crates.io/crates/sofars)
(IAU SOFA routines) is licensed as described in
[assets/sky/sofars-LICENSE.txt](assets/sky/sofars-LICENSE.txt).
Satellite positions are predicted with [sgp4](https://crates.io/crates/sgp4) (MIT), a
Rust port of the SGP4 model of Vallado et al., *Revisiting Spacetrack Report #3* (2006).
Webcams' live video is decoded with [openh264](https://crates.io/crates/openh264)
(BSD-2-Clause), which builds Cisco's [OpenH264](https://github.com/cisco/openh264)
(BSD-2-Clause) from source. Cisco's H.264 patent licence covers only the binaries Cisco
distributes, not builds from source; whoever ships GlobeCraft builds is responsible for
H.264 patent licensing where it applies.

### RustGIS

GlobeCraft's interface design and AI assistant are adapted from
[RustGIS](https://github.com/opengeos/RustGIS) (commit `446bc512`), © the RustGIS
contributors, licensed under the Apache License, Version 2.0. The full licence text is in
[licenses/RustGIS-Apache-2.0.txt](licenses/RustGIS-Apache-2.0.txt).

Files containing adapted RustGIS code say so in their module documentation:

| GlobeCraft file | Adapted from (RustGIS) | Changes |
| --- | --- | --- |
| `crates/globecraft-assistant/src/provider.rs` | `crates/assistant/src/provider.rs` | Removed the OpenAI Responses API, the ChatGPT sign-in and the Anthropic server-side fallback; GlobeCraft presets |
| `crates/globecraft-assistant/src/compact.rs` | `crates/assistant/src/compact.rs` | GlobeCraft summary prompt; Responses reasoning removed |
| `crates/globecraft-assistant/src/agent.rs` | `crates/assistant/src/agent.rs` | Rewritten around a `Host` trait; no subagents, skills, local agents or MCP |
| `crates/globecraft-assistant/src/tools.rs` | `crates/assistant/src/tools.rs` (output budgeting) | GlobeCraft tools over the command catalog |
| `apps/globecraft/src/app/ui/theme.rs` | `crates/ui-egui/src/theme.rs` | GlobeCraft brand colour, globe canvas, scalable text |
| `apps/globecraft/src/app/ui/icons.rs` | `crates/ui-egui/src/icons.rs` | RustGIS logo removed; globe, live-layer and GlobeCraft icons added |
| `apps/globecraft/src/app/ui/widgets.rs` | `crates/ui-egui/src/widgets.rs` | Commands resolved from GlobeCraft's catalog |
| `apps/globecraft/src/app/ui/ribbon.rs` | `crates/ui-egui/src/ribbon.rs` | GlobeCraft tabs and groups |
| `apps/globecraft/src/app/ui/chrome.rs` | `crates/ui-egui/src/chrome.rs` | Place search and GlobeCraft status bar |
| `apps/globecraft/src/app/ui/panes.rs` | `crates/ui-egui/src/panes.rs` | Layers/Places/Globe and Assistant/Measure panes |
| `apps/globecraft/src/app/ui/palette.rs` | `crates/ui-egui/src/chrome.rs` (Command Search) | Layers, basemaps and worlds as entries; asks the assistant |
| `apps/globecraft/src/app/ui/assistant_pane.rs` | `crates/ui-egui/src/assistantpane.rs` | No sign-in, skills or agent threads |

The RustGIS name and logo are not used.

```
Copyright the RustGIS contributors

Licensed under the Apache License, Version 2.0 (the "License");
you may not use these files except in compliance with the License.
You may obtain a copy of the License at

    http://www.apache.org/licenses/LICENSE-2.0

Unless required by applicable law or agreed to in writing, software
distributed under the License is distributed on an "AS IS" BASIS,
WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
See the License for the specific language governing permissions and
limitations under the License.
```
