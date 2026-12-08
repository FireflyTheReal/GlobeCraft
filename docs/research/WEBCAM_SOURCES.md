# GlobeCraft: Live Webcam Sources

Compiled 4–7 Dec 2026 (eleven research rounds plus hands-on endpoint checks). Same structure as [ELEVATION_SOURCES.md](ELEVATION_SOURCES.md): per-country tables first, then the global networks, formats, licences, endpoint health, integration plan and open questions.

**Bottom line:** Windy Webcams API v3 is the worldwide baseline (70,507 cams, 126 countries with at least one). On top of that come keyless official feeds (Digitraffic, Caltrans, TfL, DelDOT HLS, USGS AshCam and others) and three panorama networks with public camera lists and full pose: Panomax (701 cams), Foto-Webcam.eu (407) and Roundshot (per-operator lists). Almost everything is JPEG polling every 1–10 minutes; real video (HLS) exists for DelDOT, Statens vegvesen and a few others. Unsecured private cameras (Insecam/Shodan-style directories) are excluded on principle.

**Round 4 (5 Dec 2026):** South Tyrol's Open Data Hub `WebcamInfo` is the best new keyless list (2,012 entries; 124 CC0 cameras with a direct picture, now in the app). German traffic webcams are switched off **nationwide**, Länder included, for security reasons since 2022, which explains Autobahn GmbH's empty list. Roundshot has a global list, but it is not public (partner API behind login and IP whitelist); its terms route redistribution through sharing partners such as Windy.

**Rounds 5 and 6 (6 Dec 2026):** the keyless wins are North American and Asian city/state feeds: Maryland CHART (516 cameras, Wowza HLS), NYC DOT (975), Toronto RESCU (336, OGL-Toronto), Calgary (221, OGL-Calgary), DriveBC (1,045 in the DataBC CSV, OGL-BC, a compass `orientation` on every camera), Hong Kong TD (1,013), ARSO Slovenia (196 cameras at 50 stations, one per view direction) and MET Norway (13). USGS HVO's Hawaiian cameras are in AshCam at 0, 0, and the `…/hvo/cams/{CAM}/images/M.jpg` stills answer (19 cameras, up to 3840 × 2160). Every IBI "511" site now needs a free key (Ontario too), as do WSDOT, OHGO, TripCheck, NSW, QLDTraffic (its shared public key is over quota) and Korea ITS. Singapore stays at 8 cameras for good (LTA notice, 30 Jun 2026). Closed: ASFINAG (contract only), Thai DOH (session scraping), Bulgaria (camera data an "official secret"), Serbia (embedding refused), Romania (aggregators only), FL511 (no public key route), Michigan RIDE (business login). Windy: archive pictures only on the paid Professional tier (€9,990 a year); the free tier links or embeds the player. Feratel: the Open Data Hub's licence does not cover `Webcamurl`, so its pictures are left out.

**Round 7 (6 Dec 2026):** Castle Rock's CARS platform serves each state's cameras keyless as GeoJSON (`api-511x-{co,mn,nysdot}.carsprogram.org/cameras/map-features`; checked here: Colorado 999 sites / 1,265 views, Minnesota 1,540 / 1,954, New York 2,901 / 2,904 of which 1,076 are NYC DOT's own); Minnesota and New York streams are H.264 Main in MPEG-TS, Colorado's are fragmented MP4 (`_vo_sfm4s`). Iteris CDNs serve South Dakota (40 sites, 173 cameras, "looking south"), Montana (38, `direction`) and South Carolina (802, HLS 720×480 MPEG-TS plus `image_url`). TxDOT's ITS website lists 4,390 cameras in 25 districts (`GetCctvStatusListByDistrict`), snapshots as base64 JPEG (`GetCctvSnapshotByIcdId`); undocumented. AviationWX.org: 115 cameras at 55 airfields (109 its own), `approximate_heading`, 24-hour `/history`, 50 requests a minute keyless. Vegagerðin: 499 cameras (`gis:vefmyndavel_2024_1`, `SLOD` pictures, "séð til …" directions on 95). Trafikverket: free self-serve key, `Direction` in degrees, `PhotoUrl?type=fullsize` keyless. Manitoba and Saskatchewan are IBI sites (key). Closed: Montréal (its CSV now redirects to Québec 511 behind Cloudflare; donnees.montreal.ca denies access), Arkansas (HLS signed with CloudFront key pairs), Houston TranStar (terms forbid linking images), Macau DSAT (anti-bot), TxDOT skyvdn HLS (401), COtrip GraphQL (retired), Tasmania (4 cameras, no feed), Taiwan freeway (MJPEG over plain HTTP and unreachable from the cloud workspace), 511NY developer API (key by reviewed request; its cameras come keyless through CARS), AAD and INGV (permission needed). Built with keys had by email or request (6 Dec 2026, untested): FAA WeatherCams (`weathercams.faa.gov/api/redistributable/sites`, Bearer token; field names from its web app: `siteId`, `siteName`, `latitude`, `longitude`, `cameras[].cameraId`, `cameraBearing`, `mapWedgeAngle`, `currentImages[].imageUri`), Statens vegvesen DATEX II (`GetCCTVSiteTable`, HTTP Basic), 511 Nova Scotia (`511.novascotia.ca`, IBI) and SANRAL i-TRAFFIC (`www.i-traffic.co.za/api/v2/get/cameras`, IBI). The 511NY developer API is gone (511ny.org now serves the CARS app for `/api/…`).

**Rounds 8 to 10 (7 Dec 2026, checked here the same day):** keyless and in the app: Iowa DOT (ArcGIS `Traffic_Cameras_View`, 1,248 cameras, CC BY 4.0, 687 with HLS in fragmented MP4 at `video.iowadot.gov`), Illinois DOT's Gateway layer (`TrafficCamerasTM_Public`, 3,815 rows read 1,000 at a time; `SnapShot` on `cctv.travelmidwest.com` and `www.lakecountypassage.com`, `CameraDirection` N…NW, `TooOld`; CC BY-SA 2.0), the City of Austin (Socrata `b4k4-adkb`, 1,009 rows, 824 `TURNED_ON`, `screenshot_address` on `cctv.austinmobility.io`, public domain), the City of Vancouver (ODS `web-cam-url-links`, 221 intersection pages whose `cameraimages/*.jpg` are read from each page, OGL-Vancouver), NOAA NDBC BuoyCAMs (`kml/buoycams_as_kml.php`, 164 stations, 60 with a picture in the last three days; `buoycam.php?station=` six-camera strips, public domain), JMA volcano cameras (`volcam.php` lists 95 cameras at 49 volcanoes; each page's `file_array` names its pictures every 2 minutes for about an hour; summits from `www.jma.go.jp/bosai/volcano/const/volcano_list.json`; JMA website terms, CC BY 4.0 compatible) and NOAA GML (five fixed JPEGs, public domain, 15 minutes). Opt-in, as their maps' own feeds without published terms: North Dakota DOT (`travelfiles.dot.nd.gov/geojson_nc/cameras.json`, 190 sites with 814 views, one per way they look), MoDOT (`StreamingCams2.json`, 454 cameras, 228 with HLS on `sfs03-traveler.modot.mo.gov` or `s2.ozarkstrafficoneview.com`; the rest go through its map's API, 403), Seattle DOT (`web.seattle.gov/Travelers/api/Map/Data`, 395 city cameras on `www.seattle.gov/trafficcams/images/`; its 264 WSDOT cameras come with the WSDOT key) and Montenegro (Monteput's IPCamLive aliases `sozina`, `matesevo`, `smokovac` through the documented `snapshot.php?alias=`; places approximate). With the user's key: DriveNC (`www.drivenc.gov`, IBI, `Invalid Key` without), the National Park Service (`developer.nps.gov/api/v1/webcams`, `X-Api-Key`, self-serve; its `images` are the pictures each webcam's page shows, not always current) and the City of Ottawa (list keyless at `traffic.ottawa.ca/map/service/camera`, 403 city cameras numbered below 2000; pictures only from `/opendata/camera?c={number}&certificate=…` with a certificate from its request form; its terms ask public apps to serve images from the developer's own servers, which a per-user certificate in a desktop app does instead). Fragmented-MP4 HLS (`#EXT-X-MAP`, `moof`/`trun`/`mdat`) now plays in the app, so Iowa's and Colorado's (`publicstreamer{N}.cotrip.org`, CMAF `.cmfv`) streams play too; OpenH264 has to be left to hand pictures over itself (forcing a flush after each packet ran it out of picture buffers on these single-reference streams). Second pass the same evening, built opt-in: Kentucky through the layer its GoKY app reads (`services2.arcgis.com/CcI36Pduqd0OR4W9/…/trafficCamerasCur_Prd`, 256 cameras, 243 `snapshot`s now on `https://www.trimarc.org`; the older `kygisserver` layer still has `http://` ones only), NMRoads through `servicev5.nmroads.com/RealMapWAR/GetCameraImage?cameraName=` (HTTPS, 182 enabled cameras; its list's `snapshotFile` stays plain HTTP); with a licensed key: OnTheSnow (Mountain News Partner API, `x-api-key` sold through its sales team; `/resorts/webcams` has no place, so `/resorts/profile` `location.latitude`/`longitude` is joined by resort id; pictures on `ots-webcams.s3.amazonaws.com` name their time, so the newest is asked for again through `/resort/{id}/webcams`). Vancouver now shows every view: 221 pages give 850 pictures. Closed or not built: Lexington's 108 cameras in the same app (stills on a Wowza host at port 1935, outside the app's no-port rule), GoKY's road-weather cameras (a token in the app's code), WYDOT (its new map hides its feed addresses obfuscated in the code: not decoded), Alabama ALGO (behind Imperva Incapsula bot protection), Portland PBOT (layer 204 has no picture addresses), CENAPRED Popocatépetl (`www1.cenapred.unam.mx` fails and `www.cenapred.unam.mx` answers 403 from a home connection too; the public views come through Webcams de México's YouTube streams) and Indonesia's BPJT (does not load from a home connection either), MAGMA Indonesia (CC BY-NC-ND, robots.txt disallows; ask PVMBG), INGV-OE (no list or licence; ask), MeteoSwiss (locations only), the Icelandic Met Office (HTML only), ESO (HTML only), Bergfex (blocks scrapers), Portland PBOT (no licence), OnTheSnow (partner key; its webcam answer has no coordinates, so resorts would need a second list), and the national met services (DWD, GeoSphere, SMHI, DMI, KNMI, FMI, ECCC), which publish observations but no cameras.

**Round 11 (7 Dec 2026, every endpoint checked here; polar stations, Latin America, Africa, Asia, Oceania, ski platforms):** the polar stations are the yield. **US Antarctic Program** (NSF): 7 live cameras (McMurdo `arrivalHeights`, `boreSite`, `aimsCam`; South Pole `aro`, `darksector`; Palmer `palmer`, `penguin`); `https://www.usap.gov/components/webcams.cfc?method=outputCurrentCamImage&cameraLocation={McMurdo|South Pole|Palmer}&camera={id}` answers `{file},Live,{status}` and the picture is `https://www.usap.gov/videoclipsandmaps/SouthPoleWebcam/{file}` (rotating names, so asked for when shown; 15–90 s); US Government work. **British Antarctic Survey**: `https://files.bas.ac.uk/webcams/pub/{rothera,halley,bird_island,kep,signy,nyalesund,sda}/latest/latest.jpg` (half-hourly; `sda` is the RRS Sir David Attenborough, moving), with a browsable archive `…/{station}/archive/{YYYY}/{MM}/data/{station}-01-{ISO time}.jpg` every 30 minutes; BAS's copyright statement allows research and personal use only, nothing commercial without permission: opt-in, shown for viewing. **Australian Antarctic Division**: Casey, Davis, Mawson (10 minutes) and Macquarie Island (last picture 8 Oct 2026); the newest picture is only named on each station's page (`https://images.antarctica.gov.au/webcams/{casey,davis,mawson,macca}/{YYYY}/{MM}/{DD}/{letter}{yyMMddHHmm}s.jpg`), so the page is read for it; Commonwealth copyright allows display for personal, non-commercial use and forbids re-transmission: opt-in, read on the user's machine only. **AMRDC (U. Wisconsin) NIWC AWS cameras** around McMurdo: `https://amrdc.ssec.wisc.edu/web_products/niwc/webcam/{C100,C106,C108}_latest.jpg` live (C103, C109, C150 stale since 2025–26); NSF-funded, acknowledgement asked; places from AMRDC's AWS list still to be read. Not usable: the Norwegian Polar Institute's Zeppelin camera (`data.npolar.no/_file/…/Latest/zeppCam2.jpg` answers its web app's HTML to non-browser requests), AWI Neumayer III and Summit Station (no current picture address found), Taiwan (Freeway Bureau `tisvcloud.freeway.gov.tw` resets connections from the US cloud and does not load from Germany either; THB's `cctvs.xml` is now empty; the national route is TDX `tdx.transportdata.tw/api/basic/v2/Road/Traffic/CCTV/{Freeway,Highway,City/{City}}`, an OAuth client-credentials key (free sign-up), but whether its picture hosts answer outside Taiwan cannot be checked without one), Malaysia LLM (`www.llm.gov.my/index.php/awam/get_data_ajax?highway={code}`, 30 highways, but each picture is a signed address that expires: not used), Istanbul İBB (no camera dataset on `data.ibb.gov.tr`; pictures only in its CepTrafik app), Ho Chi Minh City (no picture address found in its traffic portal), Western Australia (Main Roads' travel map shows cameras, but no open feed found; Tasmania's page answers 403), Colombia (Bogotá's and Medellín's systems publish enforcement-camera locations, not pictures) and the ski platforms (it-wms, Skiline, skiresort.info, snow-online: no public API; OnTheSnow already covered). Africa: nothing beyond SANRAL. Built the next morning (8 Dec): USAP (on), AMRDC C100, C106, C108 and Herbie Alley (on; places from AMRDC's 2023–24 station list), BAS's six stations with a day of their archive on the timeline and AAD's four stations (both off until turned on, for their personal-use terms).

**In GlobeCraft (7 Dec 2026):** Panomax, Foto-Webcam.eu (with partners), Digitraffic, DGT, NZTA, TfL, USGS AshCam (HVO included), GeoNet, USGS HIVIS rivers, Caltrans, VDOT, DelDOT, Maryland CHART, NYC DOT, Toronto, Calgary, DriveBC, Hong Kong TD, Singapore LTA, ARSO, MET Norway, Lithuania (opt-in), Open Data Hub (without Feratel), Roundshot (opt-in, crawled), AviationWX, Vegagerðin, Iowa DOT, Illinois DOT, Austin, Vancouver, NOAA NDBC BuoyCAM, JMA volcano cameras, NOAA GML; opt-in: CARS (Colorado, Minnesota, New York), Iteris (South Dakota, Montana, South Carolina), TxDOT, North Dakota, MoDOT, Seattle, Montenegro; with the user's key: Windy, WSDOT, OHGO, TripCheck, Live Traffic NSW, QLDTraffic, Korea ITS, Trafikverket, FAA WeatherCams, Statens vegvesen, the NPS, Ottawa and 22 IBI "511" sites. Archives and the timeline cover Panomax, Foto-Webcam.eu, Digitraffic, USGS rivers, Caltrans, Roundshot, AviationWX, JMA and BAS. Polar stations: USAP and AMRDC; BAS and AAD opt-in. Live video (HLS, H.264 in MPEG-TS or fragmented MP4) plays inside the app (OpenH264) for VDOT, Caltrans, DelDOT, Maryland, Korea, CARS, Iteris, Iowa and MoDOT; DelDOT, Maryland, Korea and MoDOT show a still taken from their stream.

## Every country: Europe A–L

Windy counts are live totals from the Windy Webcams API v3 (`countries={code}`, 4 Dec 2026). Panomax and Foto-Webcam.eu counts come from their public lists the same day. "Not verified" means no research round has checked the official feeds yet (round 3 covered part of Europe, North America, Japan, South Africa and Brazil); Windy remains the fallback.

| Country | Windy cams | Official / open feeds | 360° / panorama | Access / endpoint | Licence |
| --- | --- | --- | --- | --- | --- |
| Albania | 14 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=AL` | Windy terms |
| Andorra | 117 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=AD` | Windy terms |
| Austria | 3144 | **Round 5:** ASFINAG: 1,267 public webcams of 6,100+ cameras, but only through a registration and agreement whose partner terms forbid modification: contract only. Salzburg (app only) and Vorarlberg (HTML) closed. ASFINAG: 1,267 webcams **with viewing direction** (registration + partner terms); Tirol (Land): 190–250 road cams on HTML pages only, with a text view direction ("Blickrichtung Seefeld"), © Land Tirol, no open licence; other Länder not checked | Panomax 295; Foto-Webcam.eu 210 | `contentportal.asfinag.at` (register; DATA_ITEM "Webcam") | free linking, revocable; no import into OSM |
| Belarus | 2 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=BY` | Windy terms |
| Belgium | 99 | **Closed:** Flanders Verkeerscentrum (~1,850 cams, no dataset; HLS needs its own Referer); Wallonia, Brussels not found | Panomax 1 | — | no licence |
| Bosnia and Herzegovina | 103 | **Round 6:** BIHAMK 56–62 cams on an HTML page, no licence. No official open feed found in round 1; Windy only | — | Windy v3 `countries=BA` | Windy terms |
| Bulgaria | 102 | **Round 6:** closed (the Road Infrastructure Agency calls camera data an "official secret"). No official open feed found in round 1; Windy only | — | Windy v3 `countries=BG` | Windy terms |
| Croatia | 190 | HAK: HTML pages only (border crossings, ferries, Zagreb, A2, A7), no JSON or DATEX | — | `m.hak.hr/kamera.asp?g={group}&k={id}` | no terms found |
| Cyprus | 12 | **Round 6:** NAP traffic4cyprus DATEX II CCTV locations (CC BY 4.0); picture URLs unknown. No official open feed found in round 1; Windy only | — | Windy v3 `countries=CY` | Windy terms |
| Czechia | 1340 | **Closed:** ŘSD/NDIC registry lists DATEX II feeds under contract; no CCTV feed | Panomax 4; Foto-Webcam.eu 1 | — | contract |
| Denmark | 48 | **Closed:** Vejdirektoratet removed webcams from trafikinfo.dk (its FAQ: IT-security cost not worth it; public access ended 2024) | — | — | — |
| Estonia | 24 | City of Tallinn intersections; Transpordiamet/Tarktee road-weather cams; Tallinn intersections `ristmikud.tallinn.ee` | — | catalogue + frames (see God's Eye View pack) | public |
| Faroe Islands | 47 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=FO` | Windy terms |
| Finland | 1709 | Fintraffic Digitraffic weathercams: 808 stations / ~2,275 presets ✅ | Panomax 7 | `tie.digitraffic.fi/api/weathercam/v1/stations` (GeoJSON, keyless; send `Digitraffic-User`); frames `weathercam.digitraffic.fi/{presetId}.jpg`, 10 min | CC BY 4.0 |
| France | 2203 | No national feed. Lyon Criter 15 cams (open data); APRR/AREA 94, DIR Est 34, DIR Centre-Est 30, départemental Inforoute sites (Alpes-Maritimes 100, Alsace 70, Côte-d'Or 27, Moselle 27); ASFA, VINCI, Sanef block automated access | — | Lyon: data.gouv.fr "Caméras Web Criter" (GeoJSON/WFS); others only via map pages (APRR/DIR Centre-Est serve 25 s MP4 clips) | Lyon Licence Ouverte 2.0; DIR Centre-Est copyright (redistribution only on request) |
| Germany | 2810 | **Closed nationwide (round 4):** the federal transport ministry told the Länder in March 2022 to stop showing live images of main roads (Ukraine war); Verkehr.NRW FAQ: "bundesweit entschieden"; BayernInfo: "Dienst derzeit nicht verfügbar" (its "500+ webcams" page is stale). Autobahn GmbH API returns 0 webcams on all 105 roads for this reason. BW, Hessen, Niedersachsen, Sachsen, Thüringen, RLP not checked one by one: treat as closed | Panomax 129; Foto-Webcam.eu 135 | — | — |
| Gibraltar | 4 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=GI` | Windy terms |
| Greece | 508 | No official open feed found in round 1; Windy only | Panomax 1 | Windy v3 `countries=GR` | Windy terms |
| Guernsey | 5 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=GG` | Windy terms |
| Hungary | 746 | **Closed:** kamera.kozut.hu shut 14 Sept 2021; images now only a layer of the Útinform map (which also shows Slovenian and Austrian cams: take those from their NAPs) | — | — | "property of Magyar Közút" |
| Iceland | 426 | Vegagerðin road cams (hundreds); Icelandic Met Office (round 4): own cams Reykjavík only, plus an HTML table of others' cams; volcano cams are RÚV/MBL/Vísir YouTube streams (low value) | — | IRCA web services, JPEG | CC BY 4.0 |
| Ireland | 33 | **Closed (round 4):** TII has no camera dataset (`data.tii.ie` holds counters, WIM and tolls, CC BY 4.0); stills only on the TII Traffic website. Fingal: data.gov.ie "Traffic Cameras FCC" GeoJSON, locations only (CC BY 4.0). Dublin City cameras unavailable since 2017 | — | — | — |
| Isle of Man | 14 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=IM` | Windy terms |
| Italy | 3158 | **Round 5:** ANAS, Trentino, Valle d'Aosta, Lombardy: no open webcam list (viewers only). Open Data Hub: its licence covers records, not `Webcamurl`; Feratel pictures left out. **South Tyrol Open Data Hub ✅ (round 4, in the app):** `WebcamInfo` merges Feratel, IDM, LTS, DSS (Dolomiti Superski) and A22: 2,012 entries, 1,554 active, but 1,048 Feratel entries link a viewer page and 456 have no licence; **124 CC0 cameras with a direct HTTPS picture** (13 A22 motorway, ~110 ski areas; Panomax/Foto-Webcam duplicates left to those services); no bearing or FOV; INGV Etna/Stromboli volcano cams (visible + thermal, no JSON list); ANAS, Autostrade not found; **Autostrade per l'Italia: 979 cams ✅** (25 s MP4 clips overwritten in place, direction of travel) | Panomax 194; Foto-Webcam.eu 44 | `tourism.api.opendatahub.com/v1/WebcamInfo?active=true&fields=…` (keyless, 10 req/s anonymous); A22 pictures `www.autobrennero.it/WebCamImg/km{n}.jpg`; INGV camera page `ct.ingv.it/…/ubicazione-telecamere`; `viabilita.autostrade.it/json/webcams.json` (keyless) → `video.autostrade.it/dt4/{uuid}-{n}.mp4` | Open Data Hub CC0/CC-BY records (picture rights stay with each operator); © INGV-OE; Autostrade: no licence stated (public, unlicensed) |
| Jersey | 2 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=JE` | Windy terms |
| Kosovo | 28 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=XK` | Windy terms |
| Latvia | 42 | LVC: 7 traffic cams + road-weather station photos on an internal map (no stable contract); DATEX II station locations | — | `fits2-datex-lvc-prod.azurewebsites.net/rws/location/content.xml`; ArcGIS `gispub.lvceli.lv` | unverified; low value |
| Liechtenstein | 8 | No official open feed found in round 1; Windy only | Foto-Webcam.eu 1 | Windy v3 `countries=LI` | Windy terms |
| Lithuania | 20 | Via Lietuva / eismoinfo.lt: ~304 road cams ✅ (website backend; 403 with a foreign Referer, a desktop client sends none) | — | `eismoinfo.lt/eismoinfo-backend/camera-info-table` + `layer-static-features/VKR?lks=false` (WGS84) → `…/image-provider/camera/last?id={id}` | not covered by Via Lietuva's CC BY 4.0 open data; opt-in |
| Luxembourg | 44 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=LU` | Windy terms |
| Spain | 1478 | DGT national network (except Basque Country and Catalonia): **1,982 cams ✅**; Servei Català de Trànsit (+ Barcelona, Terrassa) | Panomax 1 | DATEX II v3.7 `nap.dgt.es/datex2/v3/dgt/DevicePublication/camaras_datex2_v37.xml` (keyless, 3.8 MB, lat/lon per camera); images `etraffic.dgt.es/camarasEtraffic/{id}.jpg` | DGT legal notice; Catalan open licence |
| Switzerland | 1484 | **Round 5:** MeteoSwiss ~35 weather cameras (opendata.swiss `wetterkameras`, CC BY locations; picture URLs unconfirmed); Ticino (restrictive legal notice), Valais, Bern, Uri, SLF: no open list. **Closed (federal):** opentransportdata.swiss has no webcam dataset (DATEX II traffic situations and counters only); Graubünden Tiefbauamt: road status only, no cams (round 4); other cantons not checked | Panomax 4; Foto-Webcam.eu 10; Roundshot: many (e.g. Zermatt group lists 18); global list private, see Roundshot below | — | FEDRO terms |
| United Kingdom | 1341 | TfL JamCams: 889 cams ✅ (JPEG + MP4). **Closed:** National Highways (no API; petition 657108 rejected 2024), Traffic Scotland (FTP to approved subscribers only), Traffic Wales (restricted DATEX II), TrafficWatchNI (no API, referer-locked) | Panomax 3 | `api.tfl.gov.uk/Place/Type/JamCam`; images `s3-eu-west-1.amazonaws.com/jamcams.tfl.gov.uk/{id}.jpg|.mp4` | TfL Open Data, attribution | TfL Open Data, attribution |

## Every country: Europe M–Z

| Country | Windy cams | Official / open feeds | 360° / panorama | Access / endpoint | Licence |
| --- | --- | --- | --- | --- | --- |
| Malta | 4 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=MT` | Windy terms |
| Moldova | 16 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=MD` | Windy terms |
| Monaco | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Montenegro | 11 | **Round 10 ✅ opt-in in the app:** Monteput's IPCamLive aliases `sozina`, `matesevo`, `smokovac` through the documented `snapshot.php?alias=` (shown for viewing; no reuse licence). **Round 6:** MUP border cams (HTML); Monteput uses IPCamLive aliases `matesevo`, `smokovac`. No official open feed found in round 1; Windy only | — | Windy v3 `countries=ME` | Windy terms |
| Netherlands | 135 | Rijkswaterstaat: only **26** public cams ✅ (player pages, no stills); NDW camera dataset gone (404) | — | `api.rwsverkeersinfo.nl/api/cameras` | not stated |
| North Macedonia | 18 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=MK` | Windy terms |
| Norway | 1539 | **Round 6 ✅ in the app:** MET Norway `obs-view.met.no/obswebcam/` (13 station cams incl. Bjørnøya, Hopen, Jan Mayen; "mot øst" view directions; `last/site1_webcam_{site}.jpg`). Statens vegvesen: images moved to `kamera.atlas.vegvesen.no/api/images/{id}`; DATEX II needs registration (no public HLS found). Statens vegvesen road cams, JPEG + **HLS** | Panomax 8 | DATEX II v3.1 `GetCCTVSiteTable` (free access order); images `kamera.atlas.vegvesen.no/api/images/{id}` ✅ (old `webkamera.atlas…/public/kamera` shut down) | NLOD 2.0 |
| Poland | 709 | **Closed:** GDDKiA camera layer only for logged-in authorised users; DATEX II needs written registration | — | — | restricted |
| Portugal | 181 | **Closed:** Infraestruturas de Portugal: web page only, no documented API, no licence | Panomax 1 | — | — |
| Romania | 130 | **Round 6:** no official list (CNAIR streams only via aggregators): not used. Webcam Romania (Giroc), JPEG + HLS | — | provider pages | provider terms; opt-in |
| Russia | 476 | No official open feed found in round 1; Windy only; Krasnoyarsk cam.krk.ru: 281 live HLS cams (list in the homepage) | — | Windy v3 `countries=RU`; — | Windy terms; CC BY-SA |
| San Marino | 20 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=SM` | Windy terms |
| Serbia | 50 | **Round 6:** closed (AMSS refuses embedding). No official open feed found in round 1; Windy only | — | Windy v3 `countries=RS` | Windy terms |
| Slovakia | 302 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=SK` | Windy terms |
| Slovenia | 722 | **Round 6 ✅ in the app:** ARSO `observationAms_si_latest.xml` (50 stations with cameras, 196 views, `view-direction` n…nw), newest picture `webcam/{ID}dir/siwc_{ID}{dir}.jpg` (640×480, 10 min), credit "Vir: ARSO". DARS motorways + DRSI state roads via promet.si / NAP | Panomax 1 | promet.si developer page: "Street cameras" as GeoRSS, GeoJSON, DATEX II; images `kamere.dars.si/kamere/{Region}/{Name}.jpg` | free; attribution to DARS / Ministry of Infrastructure |
| Sweden | 999 | Trafikverket: ~1,585 cams (traffic-flow + road-condition) | — | `POST api.trafikinfo.trafikverket.se/v2/data.json`, `objecttype="Camera"`; `PhotoUrl` (+`?type=fullsize`); free key | Trafikverket open data terms |
| Ukraine | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Vatican City | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |

## Every country: North America, Central America, Caribbean

| Country | Windy cams | Official / open feeds | 360° / panorama | Access / endpoint | Licence |
| --- | --- | --- | --- | --- | --- |
| Anguilla | 1 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=AI` | Windy terms |
| Antigua and Barbuda | 1 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=AG` | Windy terms |
| Bahamas | 4 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=BS` | Windy terms |
| Barbados | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Belize | 1 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=BZ` | Windy terms |
| Bermuda | 1 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=BM` | Windy terms |
| British Virgin Islands | 1 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=VG` | Windy terms |
| Canada | 3545 | **Rounds 8–10 ✅:** Vancouver (221 pages, OGL-Vancouver, in the app); Ottawa (403 city cameras; pictures with a certificate from the city, in the app with the user's certificate). **Round 6:** Toronto RESCU ✅ (336, ArcGIS `cot_geospatial2/MapServer/3`, OGL-Toronto), Calgary ✅ (221, Socrata `k7p9-kppz`, OGL-Calgary), DriveBC ✅ (1,045, DataBC `webcams.csv`, OGL-BC, `orientation`); Ontario 511, 511 Alberta, 511 Yukon, New Brunswick 511 and NL 511 now need a free key (`Invalid Key` without), in the app with the user's key. Ontario 511 (968 cams), Alberta 511 (~340), DriveBC, Calgary, Toronto, York Region, SK, MB, NB, NS, PEI, NL; NAV CANADA sites via FAA; **Québec 511 (MTMD): 683 cams ✅** (CC BY 4.0, daily); Edmonton 57 | Panomax 2 | IBI 511 `/List/GetData/Cameras` (keyless; `/api/v2/get/cameras` now says "Invalid Key"); Québec WFS `ws.mapserver.transports.gouv.qc.ca/swtq?service=wfs&version=2.0.0&request=getfeature&typename=ms:infos_cameras&srsname=EPSG:4326&outputformat=geojson` | OGL-Ontario / OGL-BC / municipal OGL; Québec CC BY 4.0 |
| Cayman Islands | 6 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=KY` | Windy terms |
| Costa Rica | 11 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=CR` | Windy terms |
| Cuba | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Dominica | 1 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=DM` | Windy terms |
| Dominican Republic | 2 | No official open feed found in round 1; Windy only | Panomax 1 | Windy v3 `countries=DO` | Windy terms |
| El Salvador | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Greenland | 5 | No official open feed found in round 1; Windy only | Foto-Webcam.eu 2 | Windy v3 `countries=GL` | Windy terms |
| Grenada | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Guatemala | 26 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=GT` | Windy terms |
| Haiti | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Honduras | 1 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=HN` | Windy terms |
| Jamaica | 1 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=JM` | Windy terms |
| Mexico | 47 | **Round 9:** CENAPRED Popocatépetl stills (Altzomoni, Tlamacas) unreachable from the cloud workspace; not built. No official open feed found in round 1; Windy only | — | Windy v3 `countries=MX` | Windy terms |
| Montserrat | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Nicaragua | 8 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=NI` | Windy terms |
| Panama | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Saint Kitts and Nevis | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Saint Lucia | 1 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=LC` | Windy terms |
| Saint Vincent and the Grenadines | 1 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=VC` | Windy terms |
| Trinidad and Tobago | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Turks and Caicos | 2 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=TC` | Windy terms |
| United States | 33281 | **Rounds 8–10 ✅ in the app:** Iowa DOT (1,248, CC BY 4.0, fMP4 HLS), Illinois DOT Gateway (3,815 rows, CC BY-SA 2.0), Austin (824, public domain), NOAA NDBC BuoyCAM (164 buoys), NOAA GML observatories; opt-in: North Dakota (190 sites), MoDOT (228 HLS), Seattle (395); with a key: DriveNC (IBI), the NPS. Closed: Kentucky (HTTP-only pictures), NMRoads (HTTP-only), WYDOT (moved, 404), Alabama ALGO (no public API). **Rounds 5–6:** Maryland CHART ✅ (`chart.maryland.gov/DataFeeds/GetCamerasJson`, 553 listed, 516 not failed, HLS `strmr{N}.sha.maryland.gov/rtplive/{id}/playlist.m3u8`, H.264 Baseline 704×480), NYC DOT ✅ (`webcams.nyctmc.org/api/cameras/`, 978, JPEG 352×240), HVO stills ✅ (`volcanoes.usgs.gov/observatories/hvo/cams/{CAM}/images/M.jpg`, 19 cams); with a free key: WSDOT Traveler API, OHGO, TripCheck, and IBI "511" sites (Georgia, Arizona, Nevada, Utah, Wisconsin, Idaho, Louisiana, Pennsylvania, Florida, Connecticut, New England, Alaska; all answer `Invalid Key` without one). 511NY and 511MN are not on the `/api/v2/get/cameras` route. Michigan RIDE: business login (closed); Mi Drive JSON is an unpublished site endpoint. Colorado COtrip: free key, schema not yet read. FAA WeatherCams: 2,848 cams with bearings, token by email. Caltrans (2,936 cams, ~1,900 HLS); IBI 511 platform states; **CARS 511x** keyless GeoJSON (New York 1,790 cams / 1,742 HLS, Minnesota, Colorado, Iowa 862); **VDOT 1,710 ✅** (live stream + direction field); **OHGO Ohio** (free key, 5 s stills); Maryland CHART (~550); 511SC (~800); PA, CT, MO, NE, KS, WI, MS, WV, NM; WSDOT; TxDOT; Austin; DelDOT 374 HLS ✅; King County; NYC DOT; Houston TranStar; USGS AshCam 467 ✅; FAA WeatherCams; NPS; AviationWX; **USGS NIMS river cams: 1,453 ✅** (public domain, newest-image time per cam); Oregon TripCheck (free key); Michigan Mi Drive (~810 stills); Illinois Travel Midwest (1,372); Arkansas (553); South Dakota (40); Massachusetts (306), Arizona (644); ALERTCalifornia wildfire PTZ cams; FL511 personal use only (ship off) | Panomax 2; Foto-Webcam.eu 1 | VDOT `511.vdot.virginia.gov/services/511/map/layers/map/cams`; OHGO `publicapi.ohgo.com/api/v1/cameras` (`Authorization: APIKEY …`); Caltrans `cwwp2.dot.ca.gov/data/d{N}/cctv/cctvStatusD{NN}.json`, HLS on `wzmedia.dot.ca.gov`; 511 `/List/GetData/Cameras`; DelDOT `tmc.deldot.gov/json/videocamera.json`; AshCam `volcview.wr.usgs.gov/ashcam-api/webcamApi/webcams`; FAA `/api/redistributable/sites` (token); NPS (key); NIMS `api.waterdata.usgs.gov/nims/v0/cameras?enabled=true` → `usgs-nims-images.s3.amazonaws.com/720/{camId}/…jpg`; TripCheck `api.odot.state.or.us/tripcheck/Cctv/Inventory` (header `Ocp-Apim-Subscription-Key`); Michigan `mdotjboss.state.mi.us/MiDrive/cameras` (⚠️ answers HTML to a plain request); Arkansas `layers.idrivearkansas.com/cameras.geojson`; ALERTCalifornia `cameras.alertcalifornia.org/public-camera-data/all_cameras-v3.json` | mostly public / US public domain; **FL511 personal use only, NYC DOT needs agreement, Houston TranStar no reuse** (ship off) |

## Every country: South America

| Country | Windy cams | Official / open feeds | 360° / panorama | Access / endpoint | Licence |
| --- | --- | --- | --- | --- | --- |
| Argentina | 80 | No official open feed; **closed (round 4):** Paso Cristo Redentor has status only, its tunnel CCTV is not public | — | Windy v3 `countries=AR` | Windy terms |
| Bolivia | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Brazil | 150 | São Paulo CET and Rio COR: no official open API (CET snapshots by ID `cameras.cetsp.com.br/Cams/{id}/1.jpg`; COR WebRTC) | Panomax 2 | — | unofficial; not for shipping |
| Chile | 109 | **Closed (round 4):** UOCT images go only to TV channels under an MTT–ANATEL agreement (374 cams; a course project counts 1,037 in Santiago); no public feed | — | Windy v3 `countries=CL` | Windy terms |
| Colombia | 23 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=CO` | Windy terms |
| Ecuador | 3 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=EC` | Windy terms |
| Falkland Islands | 1 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=FK` | Windy terms |
| Guyana | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Paraguay | 6 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=PY` | Windy terms |
| Peru | 1 | No official open feed found in round 1; Windy only | Foto-Webcam.eu 1 | Windy v3 `countries=PE` | Windy terms |
| Suriname | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Uruguay | 3 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=UY` | Windy terms |
| Venezuela | 5 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=VE` | Windy terms |

## Every country: Asia and Middle East

| Country | Windy cams | Official / open feeds | 360° / panorama | Access / endpoint | Licence |
| --- | --- | --- | --- | --- | --- |
| Afghanistan | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Armenia | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Azerbaijan | 7 | No official open feed found in round 1; Windy only | Panomax 5 | Windy v3 `countries=AZ` | Windy terms |
| Bahrain | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Bangladesh | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Brunei | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Cambodia | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| China | 190 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=CN` | Windy terms |
| East Timor | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Georgia | 15 | No official open feed found in round 1; Windy only | Panomax 1 | Windy v3 `countries=GE` | Windy terms |
| Hong Kong | — | **Round 6 ✅ in the app:** `static.data.gov.hk/td/traffic-snapshot-images/code/Traffic_Camera_Locations_En.xml` (1,013 `<image>` records: key, description, latitude, longitude, url), pictures `tdcctv.data.one.gov.hk/{key}.JPG` (320×240, every 2 min), no bearing. Transport Department snapshot cams (~100s) | — | DATA.GOV.HK traffic snapshot dataset, ~2 min | DATA.GOV.HK terms |
| India | 10 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=IN` | Windy terms |
| Indonesia | 668 | **Rounds 9–10:** BPJT toll-road CCTV (`bpjt.pu.go.id/cctv/`, HLS) and Bandung's ATCS unreachable from the cloud workspace (not verified, not built); MAGMA volcano CCTV (37 cameras, CC BY-NC-ND, robots.txt disallows): ask PVMBG. No official open feed found in round 1; Windy only | — | Windy v3 `countries=ID` | Windy terms |
| Iran | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Iraq | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Israel | 23 | No official open feed found in round 1; Windy only | Panomax 1 | Windy v3 `countries=IL` | Windy terms |
| Japan | 1475 | **Round 8 ✅ in the app:** JMA volcano cameras (95 at 49 volcanoes, `volcam.php`, a picture every 2 minutes and the last hour of them; JMA website terms). **Rounds 5–6:** river.go.jp withdrew some cameras' images on 30 Nov 2026; still no official machine-readable list (a third-party scraper CSV exists, discovery only). NEXCO not reached. MLIT 川の防災情報 (river.go.jp): **11,310 river cams**, 6,167 national (latest image, ~5–10 min); prefectural cams' image rights belong to each prefecture; some images suspended since 27 Nov 2026 (Saga, Kumamoto, Fukuoka, Yamagata, Iwate: PHP vulnerability fixes); no documented list API (round 4). Shizuoka open data: CSV of 154 river cams with lat/lon, but its URLs are viewer pages (`cam.shizuoka4.jp/cam.html?camtype=`), pictures built by the site's own script, last updated 2021: not an open picture feed. Mie office: HTML list. Gunma: YouTube. MLIT regional road cams: HTML only; NEXCO not checked; Weathernews public weather cams (2,913, GeoJSON coordinates on its map); prefectural river/dam cams: Hyogo 325, Osaka 127, Kyoto 58 road + 23 YouTube; Hanshin 13; NEXCO not checked | Panomax 5 | HTML per office (e.g. cbr.mlit.go.jp/mie/live/list_road.php); `weathernews.jp/onebox/livecam/zoom-map/`; `hyogo.kasenkanshi.info`; `osaka-kasen-portal.net` | unverified |
| Jordan | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Kazakhstan | 19 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=KZ` | Windy terms |
| Kuwait | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Kyrgyzstan | 51 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=KG` | Windy terms |
| Laos | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Lebanon | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Malaysia | 107 | **Round 11:** LLM's highway CCTV (`www.llm.gov.my/index.php/awam/get_data_ajax?highway=`) gives signed, expiring picture addresses and no places: not used. No official open feed found in round 1; Windy only | — | Windy v3 `countries=MY` | Windy terms |
| Maldives | 5 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=MV` | Windy terms |
| Mongolia | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Myanmar | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Nepal | 3 | No official open feed found in round 1; Windy only | Panomax 1 | Windy v3 `countries=NP` | Windy terms |
| North Korea | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Oman | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Pakistan | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Philippines | 10 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=PH` | Windy terms |
| Qatar | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Saudi Arabia | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Singapore | 1 | **Round 5:** only the Woodlands/Tuas checkpoints and Sentosa Gateway stay after 30 Jun 2026 (LTA notice); in the app via data.gov.sg (each picture's address asked for again). LTA traffic cameras: **only 8 cams published** on 4 Dec 2026 (Woodlands/Tuas checkpoint cams 2701–4799), both keyless and via DataMall; the ~90 expressway cams are currently missing | — | `api.data.gov.sg/v1/transport/traffic-images` (keyless); `datamall2.mytransport.sg/ltaodataservice/Traffic-Imagesv2` (header `AccountKey`): 1920×1080 JPEG on signed S3 links valid 900 s | Singapore Open Data Licence |
| South Korea | 162 | **Round 6:** `openapi.its.go.kr:9443/cctvInfo?apiKey=&type=ex|its&cctvType=4&getType=json` (HLS over HTTPS; no camera id; intermittent resets reported); in the app with the user's key, a still taken from the stream (schema and stream hosts not yet checked with a key). MOLIT ITS national CCTV (expressways `ex` + national roads `its`); Gyeonggi GITS | — | `openapi.its.go.kr:9443/cctvInfo?apiKey=…&type=ex|its&cctvType=1..5&minX&maxX&minY&maxY&getType=json` (free key); returns coords + `cctvurl` as HLS/MP4/JPEG | KOGL Type 1 (attribution) |
| Sri Lanka | 1 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=LK` | Windy terms |
| Syria | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Taiwan | 97 | **Round 11:** Freeway Bureau unreachable from the US cloud and from Germany; THB `cctvs.xml` empty; TDX (free OAuth key) is the route left, its picture hosts unverified outside Taiwan. Freeway Bureau CCTV (MJPEG, **`RoadDirection`**), Highway Bureau THB CCTV (snapshots + direction), MOTC CCTV2, TDX platform | — | Freeway `tisvcloud.freeway.gov.tw` static XML v2.0 (data.gov.tw #37665); THB `thbapp.thb.gov.tw/opendata/cctv/info/cctvs.xml`; streams e.g. `cctvs.freeway.gov.tw/live-view/mjpg/video.cgi?camera={n}` | government open data (free download) |
| Tajikistan | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Thailand | 129 | **Round 6:** iTIC/Longdo feed (`camera.longdo.com/feed/?command=json`, MJPEG, ~164 cams) has no licence and Longdo's terms reportedly restrict redisplay: not used. DOH `highwaytraffic.go.th`: session scraping, closed. No official open feed found in round 1; Windy only | — | Windy v3 `countries=TH` | Windy terms |
| Turkey | 65 | İzmir open data: traffic camera CSV with names and coordinates only, no images, last updated 2022 (round 4). **Closed:** İstanbul İBB UYM (~660 cams; no open dataset, the known proxy spoofs Referer/Origin) | Panomax 1 | Windy v3 `countries=TR`; İzmir `acikveri.bizizmir.com` (locations) | Windy terms; İzmir open data licence |
| United Arab Emirates | 0 | **Closed (round 4):** Dubai RTA has no public camera feed on Dubai Pulse; third-party "TrafficVision" claims are unverified | — | — | — |
| Uzbekistan | 2 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=UZ` | Windy terms |
| Vietnam | 708 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=VN` | Windy terms |
| Yemen | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |

## Every country: Africa

| Country | Windy cams | Official / open feeds | 360° / panorama | Access / endpoint | Licence |
| --- | --- | --- | --- | --- | --- |
| Algeria | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Angola | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Benin | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Botswana | 3 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=BW` | Windy terms |
| Burkina Faso | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Cameroon | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Cape Verde | 3 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=CV` | Windy terms |
| Central African Republic | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Chad | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Comoros | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Côte d'Ivoire | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| DR Congo | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Djibouti | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Egypt | 2 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=EG` | Windy terms |
| Equatorial Guinea | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Eritrea | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Ethiopia | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Gabon | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Ghana | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Guinea | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Kenya | 70 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=KE` | Windy terms |
| Lesotho | 2 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=LS` | Windy terms |
| Liberia | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Libya | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Madagascar | 2 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=MG` | Windy terms |
| Mali | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Mauritania | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Mauritius | 1 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=MU` | Windy terms |
| Morocco | 6 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=MA` | Windy terms |
| Mozambique | 5 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=MZ` | Windy terms |
| Namibia | 6 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=NA` | Windy terms |
| Niger | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Nigeria | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Rwanda | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Saint Helena | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Senegal | 1 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=SN` | Windy terms |
| Seychelles | 1 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=SC` | Windy terms |
| Sierra Leone | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Somalia | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| South Africa | 62 | **SANRAL i-TRAFFIC: ~1,238 cams** (Gauteng, Western Cape, KZN, Eastern Cape) with `DirectionOfTravel` | Panomax 1 | `www.i-traffic.co.za/api/getcameras?key={key}&format=json` (developer key; 10 calls/min) | developer terms |
| South Sudan | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Sudan | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Tanzania | 4 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=TZ` | Windy terms |
| The Gambia | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Togo | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Tunisia | 2 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=TN` | Windy terms |
| Uganda | 1 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=UG` | Windy terms |
| Zambia | 3 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=ZM` | Windy terms |
| Zimbabwe | 20 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=ZW` | Windy terms |

## Every country: Oceania, Antarctica, Atlantic islands

| Country | Windy cams | Official / open feeds | 360° / panorama | Access / endpoint | Licence |
| --- | --- | --- | --- | --- | --- |
| Antarctica | 16 | **Round 11 ✅ checked:** USAP 7 (McMurdo, South Pole, Palmer; US Government work), BAS Rothera, Halley VI, Signy (+ Bird Island, King Edward Point; half-hourly, archive; personal use only), AAD Casey, Davis, Mawson (+ Macquarie; page names the newest; personal use only), AMRDC NIWC AWS 3 live. AWI Neumayer: no picture address found | — | USAP `webcams.cfc?method=outputCurrentCamImage` → `videoclipsandmaps/SouthPoleWebcam/{file}`; BAS `files.bas.ac.uk/webcams/pub/{station}/latest/latest.jpg`; AAD station pages; AMRDC `web_products/niwc/webcam/{id}_latest.jpg` | USAP public domain; BAS and AAD personal, non-commercial use |
| Australia | 1754 | **Round 5:** NSW `api.transport.nsw.gov.au/v1/live/cameras` (header `Authorization: apikey`, CC BY) and QLDTraffic `v1/webcams` + `v1/floodcams` (`apikey` query; the shared public key answers 429) in the app with the user's key. SA: the "Live Traffic Cameras" record on data.sa.gov.au is NSW's; no SA feed. Live Traffic NSW (CC BY 4.0); QLDTraffic webcams + floodcams; VicRoads not checked; **Closed:** VicTraffic (Victoria does not publish its feed), Main Roads WA (no camera layer) | Panomax 9 | NSW Live Traffic Cameras API (key); QLD `api.qldtraffic.qld.gov.au/v1/webcams` and `/v1/floodcams` (key; 401 without) or the site's `webcameras.geojson` | CC BY 4.0 |
| Cook Islands | 4 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=CK` | Windy terms |
| Fiji | 1 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=FJ` | Windy terms |
| Marshall Islands | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Micronesia | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Nauru | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| New Zealand | 480 | NZTA Waka Kotahi: **313 cams ✅** with `direction`; GeoNet volcano cams: **12 views ✅ with `azimuth`**; MetService aerodrome cams | Panomax 1 | NZTA `trafficnz.info/service/traffic/rest/4/cameras/all` (Accept JSON, keyless) → `trafficnz.info/camera/{id}.jpg`; GeoNet `images.geonet.org.nz/volcano/cameras/all.json` → `…/latest/{id}.jpg` | NZTA licence unclear (CC BY vs CC BY-NC); GeoNet data free |
| Palau | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Papua New Guinea | 34 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=PG` | Windy terms |
| South Georgia | 1 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=GS` | Windy terms |
| Tonga | 0 | Nothing found: no Windy cams, no official feed located | — | — | — |
| Vanuatu | 3 | No official open feed found in round 1; Windy only | — | Windy v3 `countries=VU` | Windy terms |

## Windy baseline

Windy plays the role Mapterhorn plays for elevation: one global layer to fall back on wherever nothing better exists. Tested with a free key on 4 Dec 2026:

- **Total:** 70,507 webcams; 201 countries listed, 126 with at least one cam. US 33,281, CA 3,545, IT 3,158, AT 3,144, DE 2,810, FR 2,203, AU 1,754, FI 1,709, NO 1,539, CH 1,484.
- **Discovery:** `GET https://api.windy.com/webcams/api/v3/webcams` with header `x-windy-api-key`; filters `countries=`, `bbox=N,E,S,W`, `nearby=lat,lon,km`, `categories=`; `include=images,location,player,urls,categories` (parts are omitted unless listed). Lookups: `/countries`, `/categories`, `/continents`, `/regions`.
- **Limits (free key, confirmed):** `limit` max 50 (51 → HTTP 400); `offset` max 1000 ("Offset is over API tier limit 1000!"). A whole country cannot be paged past 1,050 cams, so split by `bbox` (quadtree) until each box has ≤1,050. No rate-limit headers were returned.
- **Fields:** `webcamId`, `title`, `status`, `viewCount`, `lastUpdatedOn`, `location` (lat, lon, city, region, country, continent), `categories`, `player` (`day|month|year|lifetime` timelapse embeds), `urls`. No heading or field of view.
- **Images:** the free tier returned plain, untokenised URLs: `https://imgproxy.windy.com/_/{size}/plain/current/{webcamId}/original.jpg?v=2`. `thumbnail` 200×112, `preview` 400×224 and **`full` 1280×960 all answered 200**; `large` and `daylight` 404. So the documented "token expires after 10 min" did not apply to these URLs. Windy's terms still say free images are size-limited, so treat `full` as unofficial and keep to `preview` unless you have Pro.
- **Archive (5 Dec 2026):** the free tier's API gives `icon`, `thumbnail` and `preview` (400 × 224) current and daylight pictures plus timelapse players (`webcams.windy.com/webcams/public/embed/player/{id}/{day|month|year|lifetime}`). The players load `full` past frames (`imgproxy.windy.com/_/full/plain/day/{id}/original/{unix}.jpg`), but the pricing page limits free image sizes and allows linking images or embedding the player; Professional (€9,990 a year) lifts the size limit and makes the player ad-free. GlobeCraft keeps `preview` and opens the players in the browser.
- **Terms:** credit "Webcams provided by windy.com" with a link; don't strip the ads the player shows; each user should bring their own key (ship GlobeCraft with a key field, not a baked-in key).

## Global and multi-country networks

### Panomax (Austria-based; 701 public cams)
- **Cam list:** `GET https://api.panomax.com/1.0/instances/lists` (no key, ~1.4 MB). 701 instances, all with `latitude`, `longitude`, `elevation`, `zeroDirection` (bearing of the image's left edge), `viewAngle` (399 are 360°, the rest 75–346°), `firstPano`, country/state/city and `recent_*` image URLs. Panomax's own counter (`/1.0/stats/global/public`) says 990 active, 873 public, 233M stored images.
- Per cam: `/1.0/cams/{camId}/images/day`, `/days?from=&to=&includeSizes=1`, `/peaks` (named peaks with bearing, distance and vertical position, for horizon calibration), `/videos/timelapse`, `/weather/data`. Per instance: `/1.0/instances/{instanceId}/config/{culture}`; regional lists `/1.0/instances/lists/{name}`.

### Roundshot (Seitz, Switzerland; "1,000+" cams)
- **Crawl (5 Dec 2026, in the app as an opt-in service):** each camera's `settings.json` has a `list` of its operator's other cameras and nearby ones (often on other subdomains), each with `position` (lat, lon, altitude, `angle`, `north`). From 75 seed cameras (a subdomain's root redirects to one of its cameras), following the lists reaches **1,081 cameras in 4 rounds (660 pages)**; the app's crawl found 1,062 in 76 s and keeps the result on disk for a week. `north` is where north lies in the panorama in degrees from the left edge (checked on Glacier Paradise: Matterhorn and the midday sun line up), so the view's middle looks `angle/2 − north`.
- A global list exists but is **not public** (round 4): the references page (`roundshot.com/en/livecam-references.html/102`, filters by region and generation, shows last-image time) fills itself in with JavaScript; `api.roundshot.com` is a login API for "authorized roundshot sharing partners" with an IP whitelist; `backend.roundshot.com` is the customer CMS. The "Roundshot Livecam Global" app (code "global") covers every camera; its list request has not been captured.
- **Terms:** Roundshot's livecam service conditions route image distribution to third parties through contracted sharing partners (RTS, MeteoSwiss, Windy, Skiinfo, Intermaps, MySwitzerland and others). Direct ingestion is a grey area without Seitz's permission (info@roundshot.com); Windy is the licensed route and is already in the app.
- Seed list (round 4, not tested one by one): `juratourisme.roundshot.com/{lesordons,porrentruy,saignelegier,st-ursanne,delemont,delemont-vieille-ville,golfclub-les-bois}`, `zuerichtourismus.roundshot.com/zuerichwest`, `valleedutrient.roundshot.com/telemarecottes`, `flumserberg.roundshot.com/prodkamm`, `lustdorf`, `glacier3000`, `albinen`, `laax`, `queenstown` (NZ), `aspen` (US) `.roundshot.com`, `mtbuller.roundshot.com/pendergast-hut` (AU); named but unresolved: Adelboden-Lenk, Leysin, Nendaz, Titlis, Andermatt, Anzère, Zermatt (Sunnegga, Riffelberg), Bern Airport, Säntis, Jungfraujoch, Villars, Alpe d'Huez.
- Per camera: `https://{customer}.roundshot.com/{camera}/settings.json` with `position` (lat, lon, altitude, `angle` = FOV, `north` = image offset of north) and a `list` of the operator's other cams with the same fields; `structure.json` with the last ~98 frames and tile templates.
- Discovery = crawl known operator subdomains and follow each `list`.

### Foto-Webcam.eu (Alps; 407 cams)
- `GET https://www.foto-webcam.eu/webcam/include/metadata.php`: 407 cams (370 online), each with lat/lon, elevation, `direction` (389 cams), `sector` (FOV), `focalLen`, `captureInterval` (600–3600 s) and `imgurl`.
- Current image `…/webcam/{name}/current/{400|720|816|1200|1920}.jpg`. Always link back to the cam page.

### Aviation, volcano and parks (US-led, partly global)
- **FAA WeatherCams:** `/api/redistributable/sites`, one 2.7 MB response with image URL and bearing per camera; Bearer token via 9-AJO-WCAM-ProgramOffice@faa.gov. 442 of 756 sites are third-party with attribution requirements.
- **USGS AshCam:** 459 webcams with `latitude/longitude`, `bearingDeg`, `newestImage`, `imageTimestamp`, `isNighttimeInd`; GeoJSON bbox query. 134 are FAA-hosted Alaska cams (`faaInd: Y`, deduplicate). Many HVO cams are published at 0,0.
- **HVO:** `/cams`, `/regionsAndCams`, `/webcam/{code}`, `/vnum/{vnum}`; no guarantee of continuing support. Round 4: legacy `hvo.wr.usgs.gov/cams/…` addresses now resolve to usgs.gov camera pages, each with a "Remote image Url" field (public domain), not yet read (usgs.gov blocks automated fetches); K2cam is now a PTZ camera on Uēkahuna bluff, so store no fixed bearing; V2cam also streams on YouTube.
- **NPS:** `GET /webcams` (`parkCode`, `stateCode`, `q`, `limit`, `start`). Some players restricted to nps.gov.
- Not verified: INGV Etna/Stromboli, Icelandic Met Office, JMA volcano cams, Explore.org, all-sky cameras, Antarctic stations.

### Other aggregators and portals
- **Others** (EarthCam, SkylineWebcams, Webcamtaxi, WorldCam, Opentopia, webcams.nl, Meteoblue, wetter.com, OnTheSnow, Snow-Forecast, Feratel, Bergfex): no public developer APIs found in round 1. Mostly HTML or iframe players wrapping YouTube or HLS behind referer checks. Many Alpine cams on these portals are Panomax or Roundshot images you can take from the source.
- **SkylineWebcams:** no API; the official embed (Share → Embed) is an image refreshed every 2 min. Terms forbid altering the player and reusing timelapses, so embed only.
- **IPCamLive (round 4):** no public directory (API v2 needs each owner's `apisecret`), but per alias: snapshot `ipcamlive.com/player/snapshot.php?alias={alias}` (refreshed every 2 min) and HLS via `getcamerastreamstate.php?alias=` → `{address}streams/{streamid}/stream.m3u8`; reportedly no token or Referer, CORS `*`. Usable only with a curated alias list; playing HLS directly skips its viewer accounting.
- **EarthCam (round 4):** no API; HLS only by scraping its pages; published stills not updated since Feb 2024. Do not ingest.
- **Explore.org (round 4):** YouTube embeds with page coordinates: embed-only. **Helios (helios.earth):** commercial camera API with JPEG and some HLS: optional paid layer. LiveCamsMap, webcamera24: aggregators, do not ingest.
- **CamStreamer public map:** live streams with coordinates (e.g. 48 in Sweden); terms not reviewed.
- **YouTube Live:** discover with Data API v3 `search.list` (`eventType=live`, `type=video`, multilingual "live cam" queries), then `videos.list?part=liveStreamingDetails,recordingDetails` for coordinates (rarely set). Play only through the embed player.

### Community and open datasets
- **OpenStreetMap:** `man_made=surveillance` + `surveillance:type=camera` + `contact:webcam=<url>` (`contact:webcam` is the de facto key). Query with Overpass; probe each page for an embeddable player, YouTube live, HLS or still.
- **Wikidata:** a "webcam page URL" property exists (cited on P1282); confirm the property ID before querying.
- **Reference projects:** bilawalsidhu/gods-eye-view, jaydenbarnescs-tech/open-webcam-atlas (OSM + 511 + foto-webcam.eu), jessekauppila/the-sunset-webcam-map (source-port abstraction with Windy, FAA, USGS adapters), World Monitor (Windy seeding), famboni/webcamwall (Windy + NZTA).

### Reference implementation: God's Eye View
From its [DATA_SOURCES.md](https://github.com/bilawalsidhu/gods-eye-view/blob/main/DATA_SOURCES.md) and PRs:

- Each region is a "source pack" in `server/providers/cctv/sources.js`. The server fetches a camera catalogue and normalises each camera to a pose (lat/lon, estimated heading) and a frame URL.
- Frames go through a proxy pinned to the official image host. A maintainer rejected a Trafikverket PR because the `PhotoUrl` was trusted verbatim as a server-side fetch target, and asked for host pinning, HTTPS and SSRF hardening.
- The Fintraffic pack is the model integration: one keyless GeoJSON request to `tie.digitraffic.fi/api/weathercam/v1/stations` (809 stations / 2,275 presets), a `Digitraffic-User` header and gzip, stills on weathercam.digitraffic.fi refreshed on each station's 600 s interval, dead stations and presets not in collection dropped, road-surface ("Tienpinta") presets given a steep short pose.

| GEV pack | Catalogue / media | Licence as recorded by GEV |
|---|---|---|
| City of Austin Open Data | catalogue + frames | City of Austin ToU |
| TxDOT ITS (its.txdot.gov) | catalogue + frames, Texas districts | public, courtesy credit |
| FL511 | catalogue + frames | personal use only; **off by default** |
| City of Tallinn, Transpordiamet/Tarktee | catalogue + frames, Estonia | public |
| Stadt Warendorf | single municipal webcam | public |
| Live Traffic NSW | catalogue + frames | CC BY 4.0 |
| Caltrans cwwp2 | catalogue + frames | public |
| DelDOT | `tmc.deldot.gov/json/videocamera.json` (cached 15 min) + **live HTTPS HLS** | public |
| TfL JamCams | catalogue + frames | TfL Open Data, attribution required |
| Ontario 511 | catalogue + frames | OGL-Ontario |
| Fintraffic Digitraffic | GeoJSON + stills | CC BY 4.0 |
| DriveBC | catalogue + frames | OGL-BC |
| Open Calgary, City of Toronto | catalogue + frames | OGL-Calgary / OGL-Toronto |
| Servei Català de Trànsit (+ Barcelona, Terrassa) | catalogue + frames | Catalan open licence |
| Vegagerðin (Iceland) | catalogue + frames | CC BY 4.0 |
| King County Road Services | ArcGIS layer | KCGIS terms |
| WSDOT | `data.wsdot.wa.gov` low-volume feed | WSDOT disclaimer |
| Hong Kong TD / DATA.GOV.HK | snapshot cameras | DATA.GOV.HK ToU |
| Webcam Romania (Giroc) | JPEG + HLS, opt-in | provider terms |
| Statens vegvesen | catalogue `ogckart-sn1.atlas.vegvesen.no`, frames `kamera.atlas.vegvesen.no`, HLS `kamera.vegvesen.no` | NLOD 2.0 |
| NYC DOT TMC (webcams.nyctmc.org) | catalogue + frames | data-sharing agreement; **off by default** |
| Houston TranStar | catalogue + frames | no reuse without TxDOT permission; **off by default** |
| Autostrada del Brennero A22 | catalogue via `tourism.api.opendatahub.com`, frames `autobrennero.it/WebCamImg/` | Open Data Hub record CC0 |
| NASA ISS YouTube embeds | `youtube-nocookie.com/embed/…` | YouTube ToS |

An open PR adds Sweden (Trafikverket). GEV uses no tourism, panorama or aggregator feeds, so GlobeCraft can match its coverage and go beyond it with Windy and the 360° networks.

## 360° panoramas: exact formats

**Panomax**
- Latest: `https://live-image.panomax.com/cams/{camId}/recent_{size}.jpg`, size `thumb|small|optimized|reduced|h572|default|hd|full` (Schneekopf: `full` 20195×2048, `hd` 10650×1080, `default` 7889×800).
- Archive: `https://panodata{storage}.panomax.com/cams/{camId}/{YYYY}/{MM}/{DD}/{HH-MM-SS}_{size}.jpg`; tiles `_{size}_{col}_{row}.jpg` (`hd` 4×1 tiles of 2662×1080, `full` 8×1 of 2524×2048). `_original` is not public. `storage` comes from `/images/day`.
- Frames every 5–10 min; archive back to the cam's `firstPano`.
- Geometry: cylindrical strip. Yaw at pixel x = `zeroDirection + x/width · viewAngle`.

**Roundshot**
- `structure.json` frame entry → `url_full` / `url_tile` (`…/{size}/%x%_%y%.jpg`, 1024 px tiles) for `full3` (20439×3700), `full2`, `full` (11313×2048), `half`, `quarter`, `oneeighth`, `thumbnail`, `centerprev`, `archiveprev`.
- Storage path `storage{N}.roundshot.com/{cameraKey}/{YYYY-MM-DD}/{HH-MM-SS}/{YYYY-MM-DD-HH-MM-SS}_{size}.jpg`; editing the date walks the archive.
- Geometry: cylindrical strip; north from `settings.json` `position.north`, FOV from `position.angle`.

**Foto-Webcam.eu**
- Wide-angle, not 360°. Current image sizes 400/720/816/1200/1920 px; archive `&res=hu|hd|lm|la|sm` (automated archive download needs a login).
- Pose from `direction` + `sector` in `metadata.php`.

**Not yet checked:** Feratel, it-wms, PanoCam, Webcam360, Livecam360, Livecamera360, Megapixel, Bergfex (round 2).

## Licensing

| Class | Sources | What it means for GlobeCraft |
| --- | --- | --- |
| Open (CC BY / OGL / NLOD / public domain) | Open Data Hub South Tyrol (CC0 records; pictures by each operator), Digitraffic (CC BY 4.0), Vegagerðin (CC BY 4.0), Live Traffic NSW (CC BY 4.0), Statens vegvesen (NLOD 2.0), Ontario/BC/Calgary/Toronto (OGL), USGS AshCam (US public domain), Singapore (SG Open Data Licence), A22 record (CC0) | Fetch, cache and show with attribution |
| Public, no explicit licence | Caltrans, DelDOT, TxDOT, WSDOT, Autobahn (now empty), Tallinn | Show live with credit; don't redistribute archives |
| API terms | Windy (attribution, own key, keep ads), TfL (attribution, app key advised), Trafikverket, FAA (token, third-party attribution), NPS, MetService, YouTube (embed only) | Follow each provider's terms; user-supplied keys |
| Proprietary but hotlinked | Panomax (© Panomax/customers), Roundshot (© Seitz/customers), Foto-Webcam.eu (link back required) | Live display with credit and link; no bulk archiving |
| Display/link only until clarified | NZTA (CC BY vs CC BY-NC conflict), SkylineWebcams (embed only), French DIR/APRR (copyright; redistribution on request) | Show the provider's own image or embed with a link; no caching |
| Restricted: ship **disabled** | FL511 (personal use only), Houston TranStar (no reuse without TxDOT permission), NYC DOT (signed data-sharing agreement) | Off by default; user opts in |
| Excluded | Insecam, Shodan-style and default-password camera directories | Never included |

## Endpoint health and corrections

Checked live from a browser on 4 Dec 2026.

| Endpoint | Status | Notes |
| --- | --- | --- |
| Windy v3 `/webcams` | ✅ 200 | 70,507 total; limit ≤50, offset ≤1000; images untokenised |
| Panomax `/1.0/instances/lists` | ✅ 200 | 701 cams with pose |
| Panomax `live-image…/recent_full.jpg` | ✅ | 20195×2048 |
| Roundshot `settings.json` / `structure.json` | ✅ | per camera; crawlable through each page's `list` (1,081 cams); `structure.json` names ~96 recent panoramas (quarter to full3, 20439 × 3700) on `storage{N}.roundshot.com` |
| VDOT / Caltrans HLS | ✅ | master → chunklist → MPEG-TS (H.264 Baseline 320×240 / Main 1280×720, 15 fps); decoded in the app with OpenH264 (5 Dec) |
| Foto-Webcam.eu `metadata.php` | ✅ | 407 cams |
| Digitraffic stations | ✅ | 808 stations, 180 ms |
| Caltrans D7 JSON | ✅ | 597 cams, 1.9 MB, 12 s |
| TfL JamCam | ✅ | 889 cams; **back online** (round 1 said it had been down since 2024) |
| DelDOT JSON + HLS | ✅ | 374 cams; HTTPS m3u8 answers |
| USGS AshCam | ✅ | 467 cams |
| Singapore data.gov.sg + LTA DataMall | ⚠️ | both return only 8 cams (checkpoints); DataMall images 1920×1080, signed links expire after 900 s |
| Autobahn GmbH webcams | ❌ | 0 cams on all 105 roads; drop |
| USGS HVO `/cams` | ❌ | empty array; use AshCam |
| DGT Spain DATEX II v3.7 | ✅ | 1,982 cameras with lat/lon and image URL (5 Dec) |
| NZTA REST v4 | ✅ | 313 cameras with direction |
| VDOT 511 GeoJSON | ✅ | 1,710 cameras; HTTPS stream, RTSP, image URL, direction |
| GeoNet volcano cams | ✅ | 12 views with azimuth |
| Rijkswaterstaat cameras | ✅ | only 26; player pages |
| Ontario 511 `/List/GetData/Cameras` | ✅ | 968 records (needs DataTables POST params to return rows) |
| Statens vegvesen `kamera.atlas.vegvesen.no/api/images/{id}` | ✅ | JPEG |
| QLDTraffic `/v1/webcams` | 🔑 | 401 without key |
| Taiwan Freeway `tisvcloud.freeway.gov.tw` | ⚠️ | no connection from the cloud workspace (may block non-TW traffic); test from the Mac |
| NDW `cameras.json` | ❌ | 404, dataset withdrawn |
| Ontario/Alberta `/api/v2/get/cameras` | ❌ | "Invalid Key" |
| Autostrade per l'Italia `webcams.json` | ✅ | 979 cams (5 Dec) |
| Québec MTMD WFS (GeoJSON) | ✅ | 683 cams |
| USGS NIMS `/cameras?enabled=true` | ✅ | 1,453 river cams |
| eismoinfo.lt `camera-info-table` | ✅ | answers without a Referer |
| Michigan Mi Drive `/MiDrive/cameras` | ⚠️ | HTML to a plain request; needs the site's AJAX headers |
| USGS HVO `…/hvo/cams/V1/images/M.jpg` | ❌ | 404: the third-party pattern from round 3 is wrong; HVO stills still need a working address |
| Maryland CHART `GetCamerasJson` + HLS | ✅ | 553 cams; Wowza master → chunklist → MPEG-TS, H.264 Baseline 704×480 (6 Dec) |
| NYC DOT `api/cameras/` + `/image` | ✅ | 978 cams (975 online), JPEG 352×240 from the cloud workspace (no geo-block seen) |
| Toronto ArcGIS layer 3 | ✅ | 336 cams; `IMAGEURL` 320×240 on `opendata.toronto.ca` |
| Calgary Socrata `k7p9-kppz` | ✅ | 221 rows; `trafficcam.calgary.ca/loc{N}.jpg` 840×630 |
| DriveBC CSV + `/api/webcams/` | ✅ | CSV 1,045 rows with `orientation`; site JSON 1,073 with a `replayTheDay` list (frame addresses unknown) |
| Hong Kong TD XML + JPEG | ✅ | 1,013 records; JPEG 320×240 |
| ARSO `observationAms_si_latest.xml` | ✅ | 50 stations, 196 views; untimestamped newest picture 640×480 (timestamped names in the XML answer 404) |
| MET Norway `obswebcam` | ✅ | 13 cams on an HTML page; 1280×960 |
| HVO `…/cams/{CAM}/images/M.jpg` | ✅ | 19 cams answer (V1–V3, K2, KW, B1, B2, S2, F1, KP, KO, MITD, MSP, KI, ML, MO, HM, PG, MU), up to 3840×2160 |
| IBI `/api/v2/get/cameras` | 🔑 | 17 hosts answer `Invalid Key` without one; pictures `{host}/map/Cctv/{id}` keyless |
| QLDTraffic shared public key | ❌ | 429, quota exceeded |
| Open Data Hub `v1/WebcamInfo` | ✅ | 2,012 entries (1,554 active); with `fields=` 0.8 MB instead of 13 MB; 10 req/s anonymous (5 Dec) |
| Open Data Hub picture hosts | ✅ | Feratel thumbnails, `www.autobrennero.it`, it-wms, vrealcam and the ski areas' sites answer without a Referer; two redirect (`gitschberg-jochtal.com` → `/fileadmin/…`, `jochgrimm.com` → `oclini.com`); `4k.realcam.it` timed out |
| Shizuoka river cams CSV | ⚠️ | 154 cams with lat/lon; links are viewer pages, not pictures |
| Autostrade `video.autostrade.it` clips | ❌ | 403 to the app; dropped |
| Québec MTMD pictures | ❌ | behind Cloudflare; dropped (no bypass) |

**Checked and closed (round 4):** Germany, all Länder (nationwide switch-off since 2022), Ireland TII (no camera dataset), Graubünden (no cams), İstanbul İBB (needs a spoofed Referer), İzmir (locations only), Dubai RTA (no public feed), Chile UOCT (TV channels only), Paso Cristo Redentor (no public cam), EarthCam (scrape-only), `api.roundshot.com` (login + IP whitelist), Shizuoka river cams (viewer pages only).

**Checked and closed (round 3):** Denmark Vejdirektoratet (webcams removed, 2024), Portugal IP (no API), Switzerland federal (no webcam dataset), VicTraffic and Main Roads WA (not published), Hungary (kamera.kozut.hu closed 2021), Croatia HAK (HTML only), Dublin City (unavailable since 2017), São Paulo CET and Rio COR (no official API), Argus and other RTSP aggregators (excluded: likely unsecured private cameras).

**Checked and closed (round 2):** National Highways (no image API; UK Parliament petition 657108 for one rejected 20 Feb 2024), Traffic Scotland (FTP to approved subscribers only), Traffic Wales (restricted DATEX II and image server), TrafficWatchNI (no API, referer-locked), Flanders (no camera dataset; Referer-protected HLS), Poland GDDKiA (login-only layer, written DATEX registration), Czech ŘSD/NDIC (DATEX under contract, no CCTV), Japan MLIT (HTML only), ASFA/VINCI/Sanef (keys bound to their own sites), Inforoute stills in Alpes-de-Haute-Provence, Doubs, Gard, Lozère, Jura (session-bound), DIR Massif Central (server down).

## Integration plan for GlobeCraft

**1. Registry schema:** providers (code adapters) plus normalised camera rows in SQLite or redb.

```rust
struct Provider { id: &'static str, licence: String, attribution: String,
                  enabled_by_default: bool, requires_key: bool,
                  user_agent_header: Option<(String,String)>, // e.g. Digitraffic-User
                  allowed_media_hosts: Vec<String>,           // SSRF / host pinning
                  catalogue_ttl: Duration, min_frame_interval: Duration }

struct Camera { provider: String, external_id: String, name: String,
                lat: f64, lon: f64, elevation_m: Option<f32>,
                heading_deg: Option<f32>, hfov_deg: Option<f32>, vfov_deg: Option<f32>,
                pose_confidence: PoseConf,      // Published | Derived | Guessed
                kind: CamKind,                  // Traffic | Weather | Tourism | Volcano | Aviation | Nature | Port
                media: Vec<MediaRef>,           // ordered by preference
                thumb_url: Option<String>, page_url: Option<String>,
                last_seen: DateTime<Utc>, status: Status }

enum MediaRef { Jpeg{url_template:String, refresh:Duration},
                JpegTokenised{refetch_via:ApiCall, ttl:Duration},   // Windy
                Hls{url:String}, Mp4Clip{url:String}, Mjpeg{url:String},
                YouTube{video_id:String},
                Panorama{kind:PanoKind, url_template:String, hfov:f32, vfov:f32,
                         pitch_offset:f32, yaw_north_offset:f32, tiles:Option<TileSpec>} }
```

Key cameras by `(provider, external_id)`; store IDs as strings.

**2. Polling and caching**
- Catalogues on a slow cycle: Digitraffic and USGS hourly; Caltrans daily or on ETag change.
- Frames lazily, only for cameras in view above a zoom threshold, at each source's cadence (Digitraffic 600 s, Singapore ≥60 s, Caltrans per camera, Panomax/Roundshot ~10 min).
- `reqwest` with gzip, `If-None-Match`/`If-Modified-Since`, descriptive User-Agent; per-host token bucket (`governor`), global concurrency cap, exponential backoff on 429/5xx.
- Disk cache keyed by URL hash plus upstream timestamp; show last good image with an age badge on failure.
- Windy: persist `webcamId` and location; build image URLs from the `imgproxy` pattern (untokenised on the free tier as of 4 Dec 2026) but re-query metadata if Windy reintroduces tokens.
- Panomax/Roundshot: `recent_reduced`/`default` for billboards; `recent_full` or tiles only when the panorama is opened.

**3. Decoding**
- Snapshots: `image`, or `zune-jpeg`/`turbojpeg`; decode off the render thread (`spawn_blocking`), downscale into a texture atlas, upload with `wgpu`.
- HLS (DelDOT, Statens vegvesen, Webcam Romania): `m3u8-rs` plus `ffmpeg-next` or `gstreamer-rs`. Decode only the focused camera.
- MP4 clips (TfL): same decoder, looped. MJPEG: multipart parser over a `reqwest` byte stream. RTSP: `retina` if a legitimate source appears.
- YouTube: no raw HLS; open the embed in the system browser or a webview (`wry`).

**4. 360° on the globe**
- Globe view: billboard or oriented fan at lat/lon/elevation, rotated by `heading_deg`, sized by `hfov`, coloured by `pose_confidence`.
- Immersive view: place the virtual camera at the webcam. Map Panomax/Roundshot strips onto a cylinder band (yaw = u·360° + north offset; pitch from `vfov`/`pitch_offset`) and fill the rest of the sphere with GlobeCraft terrain/sky. True equirectangular sources go on an inverted sphere. Tiled sources (`_hd_{col}_{row}`) get a quadtree with `recent_reduced` as base.
- North alignment: store a per-camera `yaw_north_offset`, calibrated once by aligning a visible peak with the DEM-rendered horizon.
- Time-lapse: Roundshot dated paths, Caltrans' 8 reference frames, Digitraffic 24 h history and Foto-Webcam archives can drive a time scrubber.

**5. Safety and compliance defaults**
- Pin media hosts per provider (SSRF).
- Ship FL511, Houston TranStar and NYC DOT disabled.
- Always-visible per-provider attribution panel.
- Exclude Insecam-, Shodan-style and default-password camera directories completely.

### Recommended order

1. **Keyless core:** Digitraffic, Caltrans, TfL, DelDOT (HLS), USGS AshCam, Foto-Webcam.eu (`metadata.php`), Panomax (`/1.0/instances/lists`, 701 cams with pose).
2. **Global breadth:** Windy v3 with a user-supplied key, viewport bbox queries (split boxes to stay under offset 1000), cache metadata ~10 min.
3. **360°:** cylinder-band renderer for Panomax (pose from `zeroDirection`/`viewAngle`, horizon check via `/peaks`) and Roundshot (crawl customer `settings.json` lists).
4. **Round-2 adapters:** DGT Spain DATEX II (one DATEX parser also serves Slovenia and Norway), NZTA REST, VDOT and the CARS 511x GeoJSON states (one loader, many states), Taiwan Freeway/THB XML, GeoNet, then key-based Korea ITS, OHGO, QLDTraffic.
5. **More feeds:** Trafikverket (key), Statens vegvesen (HLS), DriveBC/Ontario/NSW/HK, NPS (key), FAA (request the token early).
6. **Later:** OSM `contact:webcam` harvest with link probing; curated YouTube Live.

## Open questions

- [ ] Round 8 research (not reached in rounds 5–7): Africa, Latin America and the Caribbean, Southeast/South Asia, China, NEXCO and JMA, Oceania beyond Tasmania, the remaining US states and cities, Canadian cities other than Montréal, met services, ski vendors, polar and coastal cams, volcano observatories beyond USGS, IPCamLive aliases, Wikidata/OSM counts.
- [x] Round 7 (6 Dec 2026). Earlier list, for the record: Africa, Latin America and the Caribbean, Vietnam, Malaysia, Indonesia, the Philippines, South Asia, China/Macau, Japan NEXCO, Tasmania/NT/ACT, the remaining US states (Illinois, Minnesota, Texas, New Jersey, Massachusetts, Iowa…) and Canadian provinces (Maritimes, Saskatchewan, Manitoba, Montréal, Edmonton, Ottawa), national met services, ski vendors, polar and coastal cams, INGV, PHIVOLCS, MAGMA, IPCamLive aliases, Wikidata P4238 counts; COtrip and FAA schemas; 511NY's own API.
- [x] Rounds 5–6 research (6 Dec 2026). Earlier list, for the record: Italy (ANAS, Trentino, Valle d'Aosta, Lombardy), Swiss cantons (Valais, Ticino, Bern, Uri), MeteoSwiss/SLF, Austrian Länder other than Tirol, the Balkans, Southeast and South Asia, Africa, Mexico, Colombia, Brazil and the Caribbean, Australian states (SA, Tasmania, NT, ACT), met services (DWD, GeoSphere, SMHI, DMI, KNMI, JMA, BoM), ski vendors (Feratel, Bergfex, it-wms, PanoCam), polar and coastal cams (BAS, AAD, CoastSnap, Channel Coastal Observatory), NEXCO, Oregon TripCheck, Michigan, Illinois, North Carolina.
- [ ] Register (all free): Oregon TripCheck, SANRAL i-TRAFFIC, ASFINAG content portal, Statens vegvesen DATEX node, Korea ITS key, OHGO key, QLDTraffic key, Trafikverket, NSW, NPS.
- [ ] FAA WeatherCams: email 9-AJO-WCAM-ProgramOffice@faa.gov for a token (takes time).
- [ ] Roundshot: crawled directly as an opt-in service (the user's decision, 5 Dec 2026); asking Seitz (info@roundshot.com) for sharing-partner access would settle the terms question.
- [ ] Japan MLIT river cams: find a stable list endpoint for the 6,167 national cameras; skip prefectural ones (rights) and expect outages.
- [ ] IPCamLive: collect aliases that owners publish (snapshot every 2 min at most).
- [x] USGS HVO: the `M.jpg` stills answer; AshCam's HVO entries (at 0, 0) are shown at Kīlauea's and Mauna Loa's summits without a heading.
- [x] Open Data Hub: its licence does not reach `Webcamurl`; Feratel pictures are left out (licensed by Feratel only).
- [ ] Taiwan Freeway XML: test from the Mac (the cloud workspace can't connect).
- [x] Singapore: the expressway cams were withdrawn for good on 30 Jun 2026 (LTA notice); the 8 left are in the app.
- [ ] Windy: confirm whether `full` 1280×960 images are allowed on the free tier before using them.
- [x] In-app video: VDOT and Caltrans HLS play in the app (OpenH264, 5 Dec 2026). Next: DelDOT and Statens vegvesen streams (adapters not built yet), TfL MP4 clips (need an MP4 demuxer).
- [ ] Aggregators as source maps only (never runtime): open-webcam-atlas (110,309 cams, 39 sources), Live-Environment-Streams v4.0.0 (6,903 licence-reviewed streams, CC BY 4.0), livetrafficcam.com.
- [ ] Wikidata: property is **P4238** ("webcam page URL"); count items with P625 coordinates via SPARQL.
- [x] Round 4: Germany Länder, Tirol, Graubünden, TII, Iceland Met Office, Turkey, Gulf, Chile, Argentina, Japan rivers, IPCamLive/EarthCam/Explore.org/Helios, Roundshot list and terms.
- [x] Keyless adapters: DGT, NZTA, VDOT, GeoNet, USGS NIMS, Caltrans, Open Data Hub; opt-in eismoinfo.lt. Autostrade and Québec dropped (403, Cloudflare).
- [x] CI: `scripts/probe_webcam_sources.py` checks 46 keyless endpoints weekly (round 4 added Open Data Hub and an A22 picture; round 6 the new keyless lists, an HVO still and a 511 picture) (`.github/workflows/webcam-sources.yml`); Windy too when the `WINDY_API_KEY` secret is set.

## Sources

- Round 7: [CARS 511x (via gods-eye-view #700)](https://github.com/bilawalsidhu/gods-eye-view/pull/700), [AviationWX API](https://api.aviationwx.org/), [Vegagerðin ArcGIS layer](https://vegasja.vegagerdin.is/arcgis/rest/services/data/info/MapServer/1), [Trafikverket camera integration docs](https://www.home-assistant.io/integrations/trafikverket_camera/), [Saskatchewan Highway Hotline API](https://hotline.gov.sk.ca/developers/doc), [Manitoba 511 cameras endpoint](https://www.manitoba511.ca/help/endpoint/cameras), [Montréal cameras dataset](https://www.donneesquebec.ca/recherche/fr/dataset/vmtl-cameras-observation-routiere), [Houston TranStar FAQ](https://www.houstontranstar.org/faq/webfaq.aspx), [Taiwan freeway CCTV](https://data.gov.tw/dataset/37665)
- Rounds 5–6: [Maryland CHART data feeds](https://chart.maryland.gov/), [MD iMAP traffic cameras](https://geodata.md.gov/imap/rest/services/Transportation/MD_TrafficCameras/FeatureServer), [Toronto ArcGIS layer](https://gis.toronto.ca/arcgis/rest/services/cot_geospatial2/MapServer/3), [Calgary traffic cameras](https://data.calgary.ca/Transportation-Transit/Traffic-Camera-Locations/k7p9-kppz), [DriveBC HighwayCams](https://catalogue.data.gov.bc.ca/dataset/6b39a910-6c77-476f-ac96-7b4f18849b1c), [Hong Kong traffic snapshots](https://data.gov.hk/en-data/dataset/hk-td-tis_2-traffic-snapshot-images), [ARSO XML service](https://meteo.arso.gov.si/uploads/meteo/help/sl/xml_service.html), [ARSO copyright](https://meteo.arso.gov.si/uploads/meteo/help/sl/copyright.html), [IBI cameras endpoint (AZ511)](https://www.az511.gov/help/endpoint/cameras), [Ontario 511 API](https://511on.ca/developers/doc), [WSDOT Traveler API](https://wsdot.wa.gov/traffic/api/), [OHGO API](https://publicapi.ohgo.com/), [TripCheck API](https://tripcheck.com/Pages/API), [QLDTraffic API spec](https://qldtraffic.qld.gov.au/media/moreDevelopers-and-Data/qldtraffic-website-api-specification-v1-10.pdf), [NSW live traffic cameras](https://opendata.transport.nsw.gov.au/dataset/live-traffic-cameras), [Korea ITS open data](https://www.its.go.kr/opendata/opendataList?service=cctv), [Windy Webcams API terms](https://account.windy.com/agreements/windy-api-webcams-terms-of-use), [Windy pricing](https://api.windy.com/webcams/pricing), [Open Data Hub licensing](https://docs.opendatahub.com/licensing/), [ASFINAG traffic data](http://services.asfinag.at/web/trafficdata), [opendata.swiss wetterkameras](https://opendata.swiss/en/dataset/wetterkameras), [FAA Weather Cameras](https://www.faa.gov/about/office_org/headquarters_offices/ato/service_units/systemops/fs/alaskan/weather_cams), [USGS Kīlauea summit webcams](https://www.usgs.gov/volcanoes/kilauea/summit-webcams)
- Round 4: [Open Data Hub WebcamInfo](https://databrowser.opendatahub.com/dataset-overview/d1d090f8-365e-4f4f-a4b9-053b3d5c7b31), [Content API reference](https://docs.opendatahub.com/use-data/content-api/reference/), [Verkehr.NRW FAQ](https://www.verkehr.nrw/faq), [BayernInfo](https://www.bayerninfo.de/en/), [Tirol webcams](https://www.tirol.gv.at/verkehr/strassenbau-und-strassenerhaltung/webcams/), [TII data](https://data.tii.ie/index.html), [Icelandic Met Office cams](https://en.vedur.is/weather/observations/webcams/other/), [İzmir cameras](https://acikveri.bizizmir.com/tr/dataset/trafik-kameralari/resource/b91cb15d-05c6-45b7-8a75-48e030aad368), [river.go.jp](https://www.river.go.jp/portal/), [Shizuoka river cams](https://opendata.pref.shizuoka.jp/dataset/fuji-156.html), [MLIT Mie rivers](https://www.cbr.mlit.go.jp/mie/live/list_river.php), [ANATEL–UOCT agreement](https://anatel.cl/convenio-subsecretaria-de-transportes-anatel-canales-de-tv-informacion-de-camaras-uoct-disponibles-a-lo-largo-del-pais/), [IPCamLive FAQ](https://www.ipcamlive.com/faqs), [IPCamLive API v2](https://www.ipcamlive.com/resources/api/IPCamLiveAPIv2.pdf), [EarthCam Streamlink plugin](https://github.com/streamlink/streamlink/blob/master/src/streamlink/plugins/earthcam.py), [Helios cameras API](https://helios.earth/developers/api/cameras/), [USGS K2cam](https://usgs.gov/volcanoes/kilauea/k2cam-halemaumau-overlook-vent-hvo-observation-tower), [Roundshot references](https://www.roundshot.com/en/livecam-references.html/102), [Roundshot API privacy](https://www.roundshot.com/en/cookies-privacy-policies/privacy-policies-api.html/125), [Roundshot service conditions](https://www.roundshot.com/public/upload/assets/2713/Livecam-service-conditions.pdf?fp=4)
- Round 3: [Autostrade webcams (MAGDA)](https://github.com/smartm0use/MAGDA), [autobahn-api](https://github.com/bundesAPI/autobahn-api), [Vejdirektoratet FAQ](https://www.vejdirektoratet.dk/faq-svar/hvorfor-kan-jeg-ikke-laengere-se-webkameraer-paa-trafikinfodk), [Québec cameras (Données Québec)](https://www.donneesquebec.ca/recherche/dataset/camera-de-circulation/resource/f55d2a41-4ce1-4ca8-a55c-01c153e2f6c0), [TripCheck API](https://tripcheck.com/Pages/API), [Mi Drive](https://mdotjboss.state.mi.us/MiDrive/cameras), [USGS HIVIS](https://apps.usgs.gov/hivis/), [NIMS API docs](https://api.waterdata.usgs.gov/docs/nims/), [NOAA GML Mauna Loa cam](https://gml.noaa.gov/obop/mlo/livecam/livecam.html), [Global Meteor Network status](https://globalmeteornetwork.org/status/help2.html), [open-webcam-atlas](https://github.com/jaydenbarnescs-tech/open-webcam-atlas), [Live-Environment-Streams v4.0.0](https://github.com/william-ricchiuti/Live-Environment-Streams/releases/tag/v4.0.0), [LVC open data](https://data.lvceli.lv/opendata/TrafficSafety/), [HAK cameras](https://m.hak.hr/kamera.asp?g=2&k=196), [Magyar Közút notice (Slovenian cams)](https://internet.kozut.hu/2022/11/04/mar-a-szloven-forgalomfigyelo-kamerak-kepei-is-elerhetok-az-utinform-weboldalan/), [dublin-cameras](https://github.com/gabrielcnb/dublin-cameras), [opentransportdata.swiss](https://opentransportdata.swiss/en/cookbook/road-traffic-cookbook/rt-road-traffic-counters/), [Main Roads WA open data](https://portal-mainroads.opendata.arcgis.com/), [riocameras](https://github.com/rbravo/riocameras), [OSIRIS PR 503](https://github.com/simplifaisoul/osiris/pull/503), [SANRAL cams (liveroads)](https://liveroads.co.za/cameras)
- Round 2: [Taiwan Freeway Bureau](https://tisvcloud.freeway.gov.tw/), [data.gov.tw 37665](https://data.gov.tw/dataset/37665), [THB CCTV XML](https://thbapp.thb.gov.tw/opendata/cctv/info/cctvs.xml), [Korea ITS open data](https://www.its.go.kr/opendata/opendataList?service=cctv), [data.go.kr 15040466](https://www.data.go.kr/data/15040466/openapi.do), [Gyeonggi GITS](https://openapigits.gg.go.kr/api/jsp/manual_getCctvKtictInfo.jsp?m1=2&m2=7), [DGT NAP cameras](https://nap.dgt.es/en/dataset/camaras-dgt-datex2-v3-7), [promet.si developers](https://www.promet.si/portal/en/etd.aspx), [NAP Slovenia](https://www.nap.si/sl/dataset_list), [Lyon Criter](https://www.data.gouv.fr/datasets/cameras-web-criter-de-la-metropole-de-lyon), [DIR Centre-Est webcams](https://www.webcams-dir.centre-est.developpement-durable.gouv.fr/), [Vegvesen webkamera API](https://dataut.vegvesen.no/en/dataservice/webkamera-statuser-api), [Traffic Wales developers](https://traffic.wales/developers), [UK petition 657108](https://petition.parliament.uk/archived/petitions/657108), [OpenHighways](https://github.com/JamesDillonDev/openhighways), [Verkeerscentrum data](https://www.verkeerscentrum.be/data), [ŘSD registry](https://registr.dopravniinfo.cz/en/providers/cz-ndic/), [TII data](https://data.tii.ie/index.html), [OHGO docs](https://publicapi.ohgo.com/docs/v1/cameras), [Maryland CHART feeds](https://chart.maryland.gov/DataFeeds/GetDataFeeds), [QLD traffic GeoJSON API](https://www.data.qld.gov.au/dataset/131940-traffic-and-travel-information-geojson-api), [NZTA open data](https://opendata-nzta.opendata.arcgis.com/maps/ff0c25d3abcc49668703f0e8c2cfdf83/about), [GeoNet cameras](https://www.geonet.org.nz/data/types/camera), [GeoNet API](https://api.geonet.org.nz/), [INGV Etna cameras](https://www.ct.ingv.it/index.php/monitoraggio-e-sorveglianza/segnali-in-tempo-reale/video-sorveglianza-vulcanica-etna/ubicazione-telecamere), [Wikidata P4238](https://www.wikidata.org/wiki/Property:P4238), [SkylineWebcams terms](https://www.skylinewebcams.com/terms-of-use.html), [MLIT Mie cameras](https://www.cbr.mlit.go.jp/mie/live/list_road.php), OSIRIS PRs ([473](https://github.com/simplifaisoul/osiris/pull/473), [489](https://github.com/simplifaisoul/osiris/pull/489), [503](https://github.com/simplifaisoul/osiris/pull/503), [504](https://github.com/simplifaisoul/osiris/pull/504); unofficial leads)
- God's Eye View: [repo](https://github.com/bilawalsidhu/gods-eye-view), [DATA_SOURCES.md](https://github.com/bilawalsidhu/gods-eye-view/blob/main/DATA_SOURCES.md), [PR 646](https://github.com/bilawalsidhu/gods-eye-view/pull/646), [PR 415](https://github.com/bilawalsidhu/gods-eye-view/pull/415); forks [IdoCohen560](https://github.com/IdoCohen560/gods-eye-worldview), [free edition](https://github.com/electronictechshow-netizen/gods-eye-view-free), [Tuxprogrammer](https://github.com/Tuxprogrammer/gods-eye-view), [noaRoblesLevy](https://github.com/noaRoblesLevy/GodsEye); [rawtip overview](https://rawtip.com/gods-eye-view-open-source-osint-globe/)
- Windy: [docs](https://api.windy.com/webcams/docs), [pricing](https://api.windy.com/webcams/pricing), [v2→v3 transfer](https://api4.windy.com/webcams/version-transfer), [community thread](https://community.windy.com/topic/46420/webcams-api-v3-in-a-free-open-source-home-assistant-integration-is-this-use-ok), [apis.io plans](https://apis.io/plans/windy/windy-plans-pricing/), [World Monitor webcam layer](https://www.worldmonitor.app/docs/webcam-layer), [windy-api notes](https://github.com/NegativeBounce/api-library/blob/main/apis/marine-weather/windy-api.md)
- Caltrans: [CCTV docs](https://cwwp2.dot.ca.gov/documentation/cctv/cctv.htm), [field description](https://cwwp2.dot.ca.gov/documentation/cctv/cctv-field-description.htm), [JSON example](https://cwwp2.dot.ca.gov/documentation/cctv/cctv-json-layout-example.htm), [FeatureServer](https://caltrans-gis.dot.ca.gov/arcgis/rest/services/CHhighway/CCTV/FeatureServer/0), [open data](https://gisdata-caltrans.opendata.arcgis.com/datasets/450df5bed93c4558a7264b7ef64187e6_0)
- Digitraffic: [EN](https://github.com/tmfg/digitraffic/blob/master/pages/tieliikenne-en.md), [FI](https://github.com/tmfg/digitraffic/blob/master/pages/tieliikenne.md)
- Trafikverket: [Trafiklab](https://www.trafiklab.se/api/other-apis/trafikverket/), [oppna_kameror](https://github.com/vsundin/oppna_kameror), [Go client](https://pkg.go.dev/code.dny.dev/trafikinfo/trv/camera/v1), [HA thread](https://community.home-assistant.io/t/trafikverket-cameras-multiple-cameras-on-same-place/646213)
- Autobahn: [bundesAPI](https://github.com/bundesAPI/autobahn-api), [OpenAPI](https://autobahn.api.bund.dev/openapi.yaml), [freepublicapis](https://www.freepublicapis.com/autobahn-api-de)
- TfL: [modified dates](https://techforum.tfl.gov.uk/t/unexplained-modified-dates-on-the-jamcams/424), [road image](https://techforum.tfl.gov.uk/t/how-to-get-road-image-through-jamcam/3084), [empty list](https://techforum.tfl.gov.uk/t/unable-to-get-list-of-jamcam/3622)
- Asia-Pacific: [data.gov.sg](https://data.gov.sg/datasets?topics=transport&resultId=d_6cdb6b405b25aaaacbaf7689bcc6fae0), [LTA DataMall guide](https://datamall.lta.gov.sg/content/dam/datamall/datasets/LTA_DataMall_API_User_Guide.pdf), [NSW cameras](https://data.nsw.gov.au/data/dataset/2-live-traffic-cameras/resource/a4346b73-21be-4df7-990e-55022ae5d71e), [MetService webcam API](https://anypoint.mulesoft.com/exchange/portals/metservice/a5d2add2-fb59-4b2a-a1e4-0b25ffbe51db/webcam-observations-api/)
- Science/nature: [USGS AshCam API](https://volcview.wr.usgs.gov/ashcam-api/webcamApi/), [HVO API](https://volcanoes.usgs.gov/vsc/api/hvoWebcamsApi), [NPS connector](https://learn.microsoft.com/en-us/connectors/nationalparkserviceip/), [gsoc-monitor PR](https://github.com/alecbibat/gsoc-monitor/pull/43)
- OSM/Wikidata: [Key:contact:webcam](https://wiki.openstreetmap.org/wiki/Key:contact:webcam), [tagging list](https://www.mail-archive.com/tagging@openstreetmap.org/msg54983.html), [community thread](https://community.openstreetmap.org/t/live-webcam-camera-en-streams/74364), [P1282](https://www.wikidata.org/wiki/Property:P1282)
- Reference projects: [open-webcam-atlas](https://github.com/jaydenbarnescs-tech/open-webcam-atlas), sunset-webcam-map [PR 215](https://github.com/jessekauppila/the-sunset-webcam-map/pull/215), [#303](https://github.com/jessekauppila/the-sunset-webcam-map/issues/303), [#204](https://github.com/jessekauppila/the-sunset-webcam-map/issues/204)
- Panomax: [panomax.com](https://www.panomax.com/en), [Anonymoushacker0815/ski](https://github.com/Anonymoushacker0815/ski), [accessify](https://www.accessify.com/p/livigno.panomax.com), [donauregion](https://donauregion.at/oesterreich-webcam/detail/430035580/ottensheim-am-duernberg-webcam.html), [bevigil](https://bevigil.com/report/com.therssche.panomax), [minify](https://minify.mobi/results/panomax.at), [Steam workshop](https://steamcommunity.com/sharedfiles/filedetails?id=874702229&searchtext=)
- Roundshot: [privacy](https://www.roundshot.com/en/cookies-privacy-policies.html/26), [CMS tutorial PDF](https://www.roundshot.com/public/upload/assets/2768/Roundshot_Livecam_CMS_Tutorial_January_2026.pdf?fp=3), [wallpaper script](https://github.com/boustifaille/wallpaper-marecottes-webcam), [skipass forum](https://www.skipass.com/forums/enmontagne/meteo/sujet-129850-1900.html), [leaderkompass](https://leaderkompass.com/uetliberg.ch), [device.report](https://device.report/manual/17171155), [manuals.plus](https://manuals.plus/roundshot/v5-roundshot-vr-drive-and-some-manual), [app](https://play.google.com/store/apps/details?id=com.pgs.roundshot.global&hl=en)
- Foto-Webcam.eu: [furkajoch](https://www.foto-webcam.eu/webcam/furkajoch/), [autodownload](https://www.foto-webcam.eu/webcam/doku/autodownload.php), [infos](https://www.foto-webcam.eu/webcam/infos/), [skill notes](https://skills.lc/meghal86/stacksignal/meghal86-stacksignal-agents-skills-foto-webcam-skill-md)
- Rendering: [Photo Sphere Viewer config](https://photo-sphere-viewer.js.org/guide/config.html)
- Verified hands-on (4 Dec 2026): [Panomax instance list](https://api.panomax.com/1.0/instances/lists), [Panomax stats](https://api.panomax.com/1.0/stats/global/public), [Roundshot Zermatt settings.json](https://zermatt.roundshot.com/glacierparadise/settings.json), [Foto-Webcam.eu metadata](https://www.foto-webcam.eu/webcam/include/metadata.php), [Digitraffic stations](https://tie.digitraffic.fi/api/weathercam/v1/stations), [TfL JamCam](https://api.tfl.gov.uk/Place/Type/JamCam), [DelDOT cameras](https://tmc.deldot.gov/json/videocamera.json), [USGS AshCam](https://volcview.wr.usgs.gov/ashcam-api/webcamApi/webcams), [data.gov.sg traffic images](https://api.data.gov.sg/v1/transport/traffic-images), [Autobahn API](https://verkehr.autobahn.de/o/autobahn/)

"Nothing found" means two research rounds and the hands-on checks found no Windy cams and no official feed; round 2 may still find some. Counts are point-in-time (4 Dec 2026).
