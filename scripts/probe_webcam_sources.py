"""Check that the live-webcam endpoints in docs/research/WEBCAM_SOURCES.md answer.

Standard library only. Each probe asks for the first 64 KiB of a camera list or one
current image and checks the status and a marker in those bytes (gzip answers are
decompressed first). Prints one PROBE line per source and exits non-zero when a source
outside KNOWN_DOWN fails. Windy is probed only when WINDY_API_KEY is set.
"""
import os
import sys
import time
import urllib.error
import urllib.request
import zlib

USER_AGENT = "GlobeCraft-source-probe/1 (+https://github.com/FireflyTheReal/GlobeCraft)"
TIMEOUT_S = 45
HEAD_BYTES = 65536
GZIP_MAGIC = b"\x1f\x8b"
JPEG_MAGIC = b"\xff\xd8"
GZIP_WINDOW_BITS = 16 + zlib.MAX_WBITS

# Names in KNOWN_DOWN are reported but do not fail the run; a recovery is reported too.
KNOWN_DOWN = {
    "Autobahn GmbH webcams A1",  # every road returns {"webcam":[]} since at least 4 Dec 2026
    "USGS HVO webcams",  # /cams returns [] since at least 4 Dec 2026; AshCam covers the volcanoes
}

# (name, url, marker expected in the first bytes or None for any 2xx answer, extra headers)
PROBES = [
    ("Panomax instance list", "https://api.panomax.com/1.0/instances/lists", b'"instances"', {}),
    ("Panomax stats", "https://api.panomax.com/1.0/stats/global/public", b"activePublic", {}),
    ("Panomax live image", "https://live-image.panomax.com/cams/927/recent_thumb.jpg", JPEG_MAGIC, {}),
    ("Roundshot settings.json", "https://zermatt.roundshot.com/glacierparadise/settings.json", b'"position"', {}),
    ("Roundshot structure.json", "https://zermatt.roundshot.com/glacierparadise/structure.json", b'"images"', {}),
    ("Foto-Webcam.eu metadata", "https://www.foto-webcam.eu/webcam/include/metadata.php", b'"cams"', {}),
    ("Digitraffic weathercam stations", "https://tie.digitraffic.fi/api/weathercam/v1/stations", b"FeatureCollection", {"Digitraffic-User": "GlobeCraft-source-probe"}),
    ("Statens vegvesen image", "https://kamera.atlas.vegvesen.no/api/images/3000004_1", JPEG_MAGIC, {}),
    ("TfL JamCams", "https://api.tfl.gov.uk/Place/Type/JamCam", b"JamCams_", {}),
    ("DGT Spain DATEX II cameras", "https://nap.dgt.es/datex2/v3/dgt/DevicePublication/camaras_datex2_v37.xml", b"DevicePublication", {}),
    ("Rijkswaterstaat cameras", "https://api.rwsverkeersinfo.nl/api/cameras", b"latitude", {}),
    ("Autobahn GmbH webcams A1", "https://verkehr.autobahn.de/o/autobahn/A1/services/webcam", b'"identifier"', {}),
    ("Caltrans D7 CCTV", "https://cwwp2.dot.ca.gov/data/d7/cctv/cctvStatusD07.json", b"imageData", {}),
    ("DelDOT cameras", "https://tmc.deldot.gov/json/videocamera.json", b"videoCameras", {}),
    ("VDOT 511 cameras", "https://511.vdot.virginia.gov/services/511/map/layers/map/cams", b"features", {}),
    ("Ontario 511 cameras", "https://511on.ca/List/GetData/Cameras", b"recordsTotal", {}),
    ("USGS AshCam", "https://volcview.wr.usgs.gov/ashcam-api/webcamApi/webcams", b"bearingDeg", {}),
    ("USGS HVO webcams", "https://volcanoes.usgs.gov/vsc/api/hvoWebcamsApi/cams", b"{", {}),
    ("Singapore traffic images", "https://api.data.gov.sg/v1/transport/traffic-images", b"cameras", {}),
    ("NZTA cameras", "https://trafficnz.info/service/traffic/rest/4/cameras/all", b"camera", {"Accept": "application/json"}),
    ("Autostrade per l'Italia webcams", "https://viabilita.autostrade.it/json/webcams.json", b'"webcams"', {}),
    ("Quebec MTMD cameras WFS", "https://ws.mapserver.transports.gouv.qc.ca/swtq?service=wfs&version=2.0.0&request=getfeature&typename=ms:infos_cameras&srsname=EPSG:4326&outputformat=geojson", b"FeatureCollection", {}),
    ("USGS NIMS river cameras", "https://api.waterdata.usgs.gov/nims/v0/cameras?enabled=true", b"camId", {}),
    ("eismoinfo.lt cameras", "https://eismoinfo.lt/eismoinfo-backend/camera-info-table", b"roadName", {}),
    ("GeoNet volcano cameras", "https://images.geonet.org.nz/volcano/cameras/all.json", b"azimuth", {}),
    ("DelDOT camera list", "https://tmc.deldot.gov/json/videocamera.json", b"videoCameras", {}),
    ("Maryland CHART camera list", "https://chart.maryland.gov/DataFeeds/GetCamerasJson", b"cctvIp", {}),
    ("NYC DOT camera list", "https://webcams.nyctmc.org/api/cameras/", b"imageUrl", {}),
    ("Toronto RESCU cameras", "https://gis.toronto.ca/arcgis/rest/services/cot_geospatial2/MapServer/3/query?where=1%3D1&outFields=REC_ID,IMAGEURL&f=geojson&resultRecordCount=1", b"IMAGEURL", {}),
    ("Calgary traffic cameras", "https://data.calgary.ca/resource/k7p9-kppz.json?$limit=1", b"camera_url", {}),
    ("DriveBC webcams CSV", "https://catalogue.data.gov.bc.ca/dataset/6b39a910-6c77-476f-ac96-7b4f18849b1c/resource/a9d52d85-8402-4ce7-b2ac-a2779837c48a/download/webcams.csv", b"orientation", {}),
    ("Hong Kong TD camera list", "https://static.data.gov.hk/td/traffic-snapshot-images/code/Traffic_Camera_Locations_En.xml", b"<image-list>", {}),
    ("Singapore traffic images", "https://api.data.gov.sg/v1/transport/traffic-images", b"camera_id", {}),
    ("ARSO stations with cameras", "https://meteo.arso.gov.si/uploads/probase/www/observ/surface/text/sl/observationAms_si_latest.xml", b"view-direction", {}),
    ("MET Norway camera page", "https://obs-view.met.no/obswebcam/", b"Site:webcam_", {}),
    ("USGS HVO K2cam still", "https://volcanoes.usgs.gov/observatories/hvo/cams/K2cam/images/M.jpg", JPEG_MAGIC, {}),
    ("Ontario 511 camera picture", "https://511on.ca/map/Cctv/815", JPEG_MAGIC, {}),
    ("AviationWX bulk", "https://api.aviationwx.org/v1/weathercam/bulk", b"approximate_heading", {}),
    ("Vegagerdin camera layer", "https://gagnaveita.vegagerdin.is/geoserver/gis/ows?service=WFS&version=1.0.0&request=GetFeature&typeName=gis:vefmyndavel_2024_1&outputFormat=application/json&srsName=EPSG:4326&maxFeatures=1", b"SLOD", {}),
    ("CARS 511x Colorado", "https://api-511x-co.carsprogram.org/cameras/map-features", b"videoPreviewUrl", {}),
    ("CARS 511x Minnesota", "https://api-511x-mn.carsprogram.org/cameras/map-features", b"views", {}),
    ("CARS 511x New York", "https://api-511x-nysdot.carsprogram.org/cameras/map-features", b"views", {}),
    ("Iteris South Dakota", "https://sd.cdn.iteris-atis.com/geojson/icons/metadata/icons.cameras.geojson", b"latest.jpg", {}),
    ("Iteris South Carolina", "https://sc.cdn.iteris-atis.com/geojson/icons/metadata/icons.cameras.geojson", b"https_url", {}),
    ("TxDOT Austin district", "https://its.txdot.gov/its/DistrictIts/GetCctvStatusListByDistrict?districtCode=AUS", b"roadwayCctvStatuses", {}),
    ("Open Data Hub WebcamInfo", "https://tourism.api.opendatahub.com/v1/WebcamInfo?pagesize=1&active=true", b"TotalResults", {}),
    ("A22 Brenner motorway image", "https://www.autobrennero.it/WebCamImg/km68.jpg", JPEG_MAGIC, {}),
    ("Iowa DOT cameras", "https://services.arcgis.com/8lRhdTsQyJpO52F1/arcgis/rest/services/Traffic_Cameras_View/FeatureServer/0/query?where=1%3D1&outFields=COMMON_ID&resultRecordCount=1&f=geojson", b"FeatureCollection", {}),
    ("Illinois DOT cameras", "https://services2.arcgis.com/aIrBD8yn1TDTEXoz/arcgis/rest/services/TrafficCamerasTM_Public/FeatureServer/0/query?where=1%3D1&outFields=SnapShot&resultRecordCount=1&returnGeometry=false&f=json", b"SnapShot", {}),
    ("North Dakota DOT cameras", "https://travelfiles.dot.nd.gov/geojson_nc/cameras.json", b"FullPath", {}),
    ("MoDOT streaming cameras", "https://traveler.modot.org/timconfig/feed/desktop/StreamingCams2.json", b"playlist.m3u8", {}),
    ("Austin traffic cameras", "https://data.austintexas.gov/resource/b4k4-adkb.json?$limit=1", b"screenshot_address", {}),
    ("Seattle traveler cameras", "https://web.seattle.gov/Travelers/api/Map/Data?zoomId=13&type=2", b"ImageUrl", {}),
    ("Vancouver web cam links", "https://opendata.vancouver.ca/api/explore/v2.1/catalog/datasets/web-cam-url-links/records?limit=1", b"trafficcams", {}),
    ("Ottawa camera list", "https://traffic.ottawa.ca/map/service/camera", b"camera_number", {}),
    ("NDBC BuoyCAM KML", "https://www.ndbc.noaa.gov/kml/buoycams_as_kml.php", b"Placemark", {}),
    ("JMA volcano camera index", "https://www.data.jma.go.jp/vois/data/obs/volcam/volcam.php", b"VC=", {}),
    ("NOAA GML Mauna Loa camera", "https://gml.noaa.gov/webdata/mlo/webcam/northcam.jpg", JPEG_MAGIC, {}),
    ("IPCamLive Montenegro snapshot", "https://ipcamlive.com/player/snapshot.php?alias=matesevo", JPEG_MAGIC, {}),
    ("Kentucky GoKY cameras", "https://services2.arcgis.com/CcI36Pduqd0OR4W9/ArcGIS/rest/services/trafficCamerasCur_Prd/FeatureServer/0/query?where=1%3D1&outFields=snapshot&returnGeometry=false&resultRecordCount=5&f=json", b"trimarc", {}),
    ("NMRoads camera list", "https://servicev5.nmroads.com/RealMapWAR/GetCameraInfo", b"cameraInfo", {}),
    ("NMRoads camera picture", "https://servicev5.nmroads.com/RealMapWAR/GetCameraImage?cameraName=US550%40I-25", JPEG_MAGIC, {}),
    ("USAP South Pole camera answer", "https://www.usap.gov/components/webcams.cfc?method=outputCurrentCamImage&cameraLocation=South%20Pole&camera=aro", b".jpg", {}),
    ("BAS Rothera picture", "https://files.bas.ac.uk/webcams/pub/rothera/latest/latest.jpg", JPEG_MAGIC, {}),
    ("AAD Casey page", "https://www.antarctica.gov.au/antarctic-operations/webcams/casey/", b"images.antarctica.gov.au/webcams/casey/", {}),
    ("AMRDC Cape Royds picture", "https://amrdc.ssec.wisc.edu/web_products/niwc/webcam/C106_latest.jpg", JPEG_MAGIC, {}),
]

WINDY_KEY = os.environ.get("WINDY_API_KEY", "").strip()
if WINDY_KEY:
    PROBES.append(
        ("Windy webcams v3", "https://api.windy.com/webcams/api/v3/webcams?limit=1", b"webcamId", {"x-windy-api-key": WINDY_KEY})
    )


def read_head(response):
    raw = response.read(HEAD_BYTES)
    if raw.startswith(GZIP_MAGIC):
        return zlib.decompressobj(GZIP_WINDOW_BITS).decompress(raw)[:HEAD_BYTES]
    return raw


def probe(url, marker, headers):
    request = urllib.request.Request(
        url,
        headers={
            "User-Agent": USER_AGENT,
            "Range": f"bytes=0-{HEAD_BYTES - 1}",
            "Accept-Encoding": "gzip",
            **headers,
        },
    )
    started = time.monotonic()
    try:
        with urllib.request.urlopen(request, timeout=TIMEOUT_S) as response:
            head = read_head(response)
            status = response.status
    except urllib.error.HTTPError as error:
        return False, f"HTTP {error.code}", time.monotonic() - started
    except Exception as error:  # network errors, timeouts, TLS, broken gzip
        return False, type(error).__name__ + ": " + str(error)[:120], time.monotonic() - started
    elapsed = time.monotonic() - started
    if not 200 <= status < 300:
        return False, f"HTTP {status}", elapsed
    if marker is not None and marker not in head:
        return False, f"HTTP {status}, marker {marker[:20]!r} missing", elapsed
    return True, f"HTTP {status}", elapsed


def main():
    failures = 0
    answered = 0
    for name, url, marker, headers in PROBES:
        ok, detail, elapsed = probe(url, marker, headers)
        answered += ok
        if name in KNOWN_DOWN:
            state = "BACK" if ok else "DOWN"
        else:
            state = "ok  " if ok else "FAIL"
            failures += not ok
        print(f"PROBE {state} {elapsed:5.1f}s  {name}: {detail}")
    if not WINDY_KEY:
        print("PROBE skip         Windy webcams v3: WINDY_API_KEY not set")
    print(f"{answered}/{len(PROBES)} sources answered, {failures} unexpected failures")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
