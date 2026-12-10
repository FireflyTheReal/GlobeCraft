"""Check that the elevation, 3D and bathymetry endpoints in the source catalogue answer.

Standard library only. Each probe asks for a small part of the resource (a capabilities
document, a TileJSON, a tile, or the first bytes of a COG by HTTP range) and checks the
answer's status and a marker in its first bytes. Prints one PROBE line per source and
exits non-zero when any source fails. Run from a GitHub runner: development containers
cannot reach most of these hosts.
"""
import sys
import time
import urllib.error
import urllib.request

USER_AGENT = "GlobeCraft-source-probe/1 (+https://github.com/FireflyTheReal/GlobeCraft)"
TIMEOUT_S = 45

# (name, url, marker expected in the first bytes, or None for any 2xx answer)
# Names in KNOWN_DOWN are reported but do not fail the run; a recovery is reported too.
KNOWN_DOWN = {
    "BSH bathymetry WCS",  # "Service Raster is disabled" since at least 4 Dec 2026; WMS and ZIP work
}

PROBES = [
    ("Mapterhorn TileJSON", "https://tiles.mapterhorn.com/tilejson.json", b"terrarium"),
    ("PDOK AHN WCS", "https://service.pdok.nl/rws/ahn/wcs/v1_0?service=WCS&request=GetCapabilities&version=1.0.0", b"WCS_Capabilities"),
    ("CUZK DMR5G ImageServer", "https://ags.cuzk.gov.cz/arcgis2/rest/services/dmr5g/ImageServer?f=json", b"extent"),
    ("GUGiK ShadedRelief WMTS", "https://mapy.geoportal.gov.pl/wss/service/PZGIK/NMT/GRID1/WMTS/ShadedRelief?SERVICE=WMTS&REQUEST=GetCapabilities", b"Capabilities"),
    ("IGN wms-r", "https://data.geopf.fr/wms-r?SERVICE=WMS&REQUEST=GetCapabilities&VERSION=1.3.0", b"WMS_Capabilities"),
    ("IGN LiDAR HD VPC index", "https://data.geopf.fr/chunk/telechargement/download/lidarhd_fxx_ept/vpc/index.vpc", b"FeatureCollection"),
    ("swisstopo terrain", "https://3d.geo.admin.ch/ch.swisstopo.terrain.3d/v1/layer.json", b"quantized-mesh"),
    ("basemap.de 3D buildings", "https://sgx.geodatenzentrum.de/gdz_basemapde_3d_gebaeude/lod2_4326_null.json", b"root"),
    ("basemap.de terrain RGB", "https://sgx.geodatenzentrum.de/gdz_basemapde_3d_gelaende/dgm5_3857_rgb.json", b"tiles"),
    ("3D BAG LoD2.2", "https://data.3dbag.nl/v20250903/cesium3dtiles/lod22/tileset.json", b"asset"),
    ("Kadaster 3D Basisvoorziening", "https://api.pdok.nl/kadaster/3d-basisvoorziening/ogc/v1/collections?f=json", b"links"),
    ("Wales DTM COG", "https://dmwproductionblob.blob.core.windows.net/cogs/lidar/wales_dtm_32bit_cog.tif", b"II"),
    ("Luxembourg MNS 2024 COG", "https://download.data.public.lu/resources/bd-l-lidar2024-releve-3d-du-territoire-luxembourgeois/20241223-093912/MNS_Lidar2024.tif", b"I"),
    ("BEV Austria DTM COG", "https://data.bev.gv.at/download/ALS/DTM/20230915/ALS_DTM_CRS3035RES50000mN2650000E4700000.tif", b"I"),
    ("Madeira 2 m DTM zip", "https://irig-storage.madeira.gov.pt/irig-catalogo/MDT_2m.zip", b"PK"),
    ("Madeira 10 m WCS", "https://geoservices.madeira.gov.pt/geoserver/EL_modelodigitalterreno_madeira10m/wcs?service=WCS&request=GetCapabilities", b"Capabilities"),
    ("Flanders DSM WCS", "https://geo.api.vlaanderen.be/el-dsm/wcs?service=WCS&request=GetCapabilities", b"Capabilities"),
    ("Norway DOM WCS", "https://wcs.geonorge.no/skwms1/wcs.hoyde-dom_somlos?service=WCS&request=GetCapabilities", b"Capabilities"),
    ("Estonia DTM WCS", "https://teenus.maaamet.ee/ows/wcs-dtm?service=WCS&request=GetCapabilities", b"Capabilities"),
    ("Lantmateriet DTM STAC", "https://api.lantmateriet.se/stac-hojd/v1/collections/dtm-cog", b"dtm-cog"),
    ("South Tyrol WCS", "https://geoservices9.civis.bz.it/geoserver/ows?service=WCS&request=GetCapabilities&version=2.0.1", b"Capabilities"),
    ("Emilia-Romagna WCS", "https://servizigis.regione.emilia-romagna.it/wcs/dtmrer2023_24?service=WCS&request=GetCapabilities", b"Capabilities"),
    ("MASE LiDAR Toscana WMS", "http://wms.pcn.minambiente.it/ogc?map=/ms_ogc/WMS_v1.3/servizi-LiDAR/LIDAR_TOSCANA.map&service=wms&request=getCapabilities&version=1.3.0", b"EL.LIDAR"),
    ("Basque WCS", "https://www.geo.euskadi.eus/geoeuskadi/services/U11/WCS_KARTOGRAFIA/MapServer/WCSServer?SERVICE=WCS&REQUEST=GetCapabilities", b"Capabilities"),
    ("ICGC quantized-mesh", "https://geoserveis.icgc.cat/servei/catalunya/icgc5m/terrenys/layer.json", b"quantized-mesh"),
    ("Rijkswaterstaat bathymetry WCS", "https://geo.rijkswaterstaat.nl/services/ogc/gdr/bodemhoogte_20mtr/ows?service=WCS&request=getcapabilities&version=2.0.1", b"Capabilities"),
    ("BSH bathymetry WMS", "https://gdi.bsh.de/mapservice_gs/ELC_INSPIRE/wms?SERVICE=WMS&REQUEST=GetCapabilities&VERSION=1.3.0", b"WMS_Capabilities"),
    ("BSH bathymetry WCS", "https://www.geoseaportal.de/geoserver/ELC_INSPIRE/ows?SERVICE=WCS&REQUEST=GetCapabilities&VERSION=2.0.1", b"Capabilities"),
    ("EMODnet WMTS", "https://tiles.emodnet-bathymetry.eu/wmts/1.0.0/WMTSCapabilities.xml", b"Capabilities"),
    ("Open Waters Seascape", "https://tiles.openwaters.io/seascape/raster.json", b"terrarium"),
    ("LINZ nz-elevation STAC", "https://nz-elevation.s3-ap-southeast-2.amazonaws.com/catalog.json", b"nz-elevation"),
    ("NRCan HRDEM STAC", "https://datacube.services.geo.ca/stac/api/collections/hrdem-mosaic-1m", b"hrdem-mosaic-1m"),
    ("PGC ArcticDEM STAC", "https://stac.pgc.umn.edu/api/v1/collections/arcticdem-mosaics-v4.1-2m", b"arcticdem"),
    ("NOAA coastal DEM STAC", "https://noaa-nos-coastal-lidar-pds.s3.amazonaws.com/dem/stac/catalog.json", None),
    ("Queensland QldDem ImageServer", "https://spatial-img.information.qld.gov.au/arcgis/rest/services/Elevation/QldDem/ImageServer?f=json", b"currentVersion"),
    ("Rio LiDAR 2019 MapServer", "https://pgeo3.rio.rj.gov.br/arcgis/rest/services/Cartografia/Modelo_Digital_de_Terreno__Lidar_2019__escala_1_10_000_/MapServer?f=json", b"currentVersion"),
    ("PLATEAU catalogue", "https://api.plateauview.mlit.go.jp/datacatalog/plateau-datasets", b"datasets"),
    ("GSI dem_png tile", "https://cyberjapandata.gsi.go.jp/xyz/dem_png/5/28/12.png", b"\x89PNG"),
    # The regional terrain models GlobeCraft streams (tiles/sources.json): one zoom-14 tile each.
    ("AHN GetCoverage tile", "https://service.pdok.nl/rws/ahn/wcs/v1_0?SERVICE=WCS&VERSION=1.0.0&REQUEST=GetCoverage&COVERAGE=dtm_05m&CRS=EPSG:3857&RESPONSE_CRS=EPSG:3857&BBOX=543008.649,6865879.629,545454.634,6868325.614&WIDTH=512&HEIGHT=512&FORMAT=GEOTIFF", b"II*"),
    ("GUGiK NMT GetCoverage tile", "https://mapy.geoportal.gov.pl/wss/service/PZGIK/NMT/GRID1/WCS/DigitalTerrainModelFormatTIFF?SERVICE=WCS&VERSION=2.0.1&REQUEST=GetCoverage&SUBSETTINGCRS=http://www.opengis.net/def/crs/EPSG/0/3857&OUTPUTCRS=http://www.opengis.net/def/crs/EPSG/0/3857&COVERAGEID=DTM_PL-KRON86-NH_TIFF&SUBSET=x(2218508.309,2220954.294)&SUBSET=y(6454954.165,6457400.150)&SCALESIZE=x(512),y(512)&FORMAT=image/tiff", b"II*"),
    ("CUZK DMR5G exportImage tile", "https://ags.cuzk.gov.cz/arcgis2/rest/services/dmr5g/ImageServer/exportImage?bbox=1604566.098,6459846.134,1607012.083,6462292.119&bboxSR=3857&imageSR=3857&size=512,512&format=tiff&pixelType=F32&f=image", b"II*"),
    ("South Tyrol GetCoverage tile", "https://geoservices9.civis.bz.it/geoserver/ows?SERVICE=WCS&VERSION=2.0.1&REQUEST=GetCoverage&SUBSETTINGCRS=http://www.opengis.net/def/crs/EPSG/0/3857&OUTPUTCRS=http://www.opengis.net/def/crs/EPSG/0/3857&COVERAGEID=p_bz-Elevation__DigitalElevationModel-0.5m&SUBSET=X(1262128.211,1264574.196)&SUBSET=Y(5860579.833,5863025.818)&SCALESIZE=i(512),j(512)&FORMAT=image/tiff", b"MM\x00*"),  # big-endian TIFF
    ("Emilia-Romagna exportImage tile", "https://servizigis.regione.emilia-romagna.it/arcgis/rest/services/public/DtmRER2023_24/ImageServer/exportImage?bbox=1222992.453,5518141.946,1225438.437,5520587.931&bboxSR=3857&imageSR=3857&size=512,512&format=tiff&pixelType=F32&f=image", b"II*"),
    ("Queensland QldDem exportImage tile", "https://spatial-img.information.qld.gov.au/arcgis/rest/services/Elevation/QldDem/ImageServer/exportImage?bbox=17033838.879,-3184672.346,17036284.864,-3182226.362&bboxSR=3857&imageSR=3857&size=512,512&format=tiff&pixelType=F32&f=image", b"II*"),
    ("USGS 3DEP exportImage tile", "https://elevation.nationalmap.gov/arcgis/rest/services/3DEPElevation/ImageServer/exportImage?bbox=-13308603.869,4542193.969,-13306157.884,4544639.954&bboxSR=3857&imageSR=3857&size=512,512&format=tiff&pixelType=F32&f=image", b"II*"),
    ("IGN RGE ALTI GetMap tile", "https://data.geopf.fr/wms-r?SERVICE=WMS&VERSION=1.3.0&REQUEST=GetMap&LAYERS=ELEVATION.ELEVATIONGRIDCOVERAGE.HIGHRES&STYLES=&CRS=EPSG:3857&BBOX=763147.290,5752956.497,765593.275,5755402.482&WIDTH=512&HEIGHT=512&FORMAT=image/geotiff", b"II*"),
    ("PGC ArcticDEM exportImage tile", "https://di-pgc.img.arcgis.com/arcgis/rest/services/arcticdem_latest/ImageServer/exportImage?bbox=1741541.252,14485122.608,1743987.237,14487568.593&bboxSR=3857&imageSR=3857&size=512,512&format=tiff&pixelType=F32&f=image", b"II*"),
    ("PGC REMA exportImage tile", "https://di-pgc.img.arcgis.com/arcgis/rest/services/rema_latest/ImageServer/exportImage?bbox=18552795.505,-14289443.816,18555241.490,-14286997.831&bboxSR=3857&imageSR=3857&size=512,512&format=tiff&pixelType=F32&f=image", b"II*"),
    ("PGC EGM2008 geoid exportImage", "https://di-pgc.img.arcgis.com/arcgis/rest/services/egm08/ImageServer/exportImage?bbox=1741541.252,14485122.608,1743987.237,14487568.593&bboxSR=3857&imageSR=3857&size=16,16&format=tiff&pixelType=F32&f=image", b"II*"),
    ("INEGI CEM tile", "https://gaia.inegi.org.mx/geoserver/gwc/service/wmts/rest/cem_dinamico:terranium/default/EPSG:3857/EPSG:3857:5/14/7?format=image/png", b"\x89PNG"),
]


def probe(url, marker):
    request = urllib.request.Request(url, headers={"User-Agent": USER_AGENT, "Range": "bytes=0-65535"})
    started = time.monotonic()
    try:
        with urllib.request.urlopen(request, timeout=TIMEOUT_S) as response:
            head = response.read(65536)
            status = response.status
    except urllib.error.HTTPError as error:
        return False, f"HTTP {error.code}", time.monotonic() - started
    except Exception as error:  # network errors, timeouts, TLS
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
    for name, url, marker in PROBES:
        ok, detail, elapsed = probe(url, marker)
        answered += ok
        if name in KNOWN_DOWN:
            state = "BACK" if ok else "DOWN"
        else:
            state = "ok  " if ok else "FAIL"
            failures += not ok
        print(f"PROBE {state} {elapsed:5.1f}s  {name}: {detail}")
    print(f"{answered}/{len(PROBES)} sources answered, {failures} unexpected failures")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
