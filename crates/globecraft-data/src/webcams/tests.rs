//! Each service's list, trimmed from answers recorded on 5 Dec 2026.
use super::decode::list;
use super::*;

/// 5 Dec 2026, 12:00 UTC.
const NOW: f64 = 1_796_472_000.0;

fn one(source: WebcamSource, json: &str) -> Vec<Webcam> {
    list(source, json.as_bytes(), NOW).unwrap()
}

#[test]
fn panomax_cameras_take_their_view_and_a_live_picture() {
    let cameras = one(
        WebcamSource::Panomax,
        r#"{"name":"panomax_web","instances":[
            {"id":1285,"name":"Schneekopf","publicUrl":"https://schneekopf.panomax.com",
             "cam":{"id":927,"latitude":50.66629,"longitude":10.763617,"zeroDirection":43,
                    "viewAngle":360,"elevation":1005}},
            {"id":7,"name":"Großglockner - KFJ-Höhe","publicUrl":"https://grossglockner.panomax.com",
             "cam":{"id":7,"latitude":47.075826,"longitude":12.750602,"zeroDirection":-148.5,
                    "viewAngle":235}},
            {"id":9,"name":"Nowhere","cam":{"id":9,"latitude":0,"longitude":0,"viewAngle":360}}
        ]}"#,
    );
    assert_eq!(cameras.len(), 2);
    let schneekopf = &cameras[0];
    assert_eq!(&*schneekopf.id, "927");
    assert_eq!((schneekopf.lat, schneekopf.lon), (50.66629, 10.763617));
    assert!(schneekopf.panorama() && schneekopf.wide());
    assert_eq!(
        &*schneekopf.views[0],
        "https://live-image.panomax.com/cams/927/recent_default.jpg"
    );
    assert_eq!(
        schneekopf.page.as_deref(),
        Some("https://schneekopf.panomax.com")
    );
    // A negative bearing is turned into 0 to 360; 235° is wide but not whole.
    assert_eq!(cameras[1].heading_deg, Some(211.5));
    assert!(!cameras[1].panorama() && cameras[1].wide());
}

#[test]
fn foto_webcam_keeps_cameras_that_show_and_their_direction() {
    let cameras = one(
        WebcamSource::FotoWebcam,
        r#"{"cams":[
            {"id":"bardolino","name":"Bardolino","title":"Color Hotel - Bardolino",
             "offline":false,"hidden":false,"link":"https://www.foto-webcam.eu/webcam/bardolino/",
             "latitude":45.542968,"longitude":10.725714,"direction":210,"sector":34},
            {"id":"gstadt","title":"terra-hd.com: Gstadt - Chiemsee","partner":true,
             "imgurl":"https://terra-hd.com/chiemsee/img/current/400.jpg",
             "link":"https://terra-hd.com/chiemsee/","latitude":47.88326,"longitude":12.4172},
            {"id":"elsewhere","title":"Not a partner site","partner":true,
             "imgurl":"https://example.com/cam/400.jpg","latitude":47,"longitude":11},
            {"id":"gone","title":"Gone","offline":true,"latitude":47,"longitude":11},
            {"id":"../etc","title":"Bad","latitude":47,"longitude":11}
        ]}"#,
    );
    assert_eq!(
        cameras.len(),
        2,
        "a partner off the known sites is left out"
    );
    // A partner's picture comes from its own site.
    assert_eq!(
        &*cameras[1].views[0],
        "https://terra-hd.com/chiemsee/img/current/1200.jpg"
    );
    assert_eq!(&*cameras[0].name, "Color Hotel - Bardolino");
    assert_eq!(cameras[0].heading_deg, Some(210.0));
    assert_eq!(cameras[0].fov_deg, Some(34.0));
    assert_eq!(
        &*cameras[0].views[0],
        "https://www.foto-webcam.eu/webcam/bardolino/current/1200.jpg"
    );
}

#[test]
fn a_digitraffic_station_has_one_view_per_preset_in_collection() {
    let cameras = one(
        WebcamSource::Digitraffic,
        r#"{"type":"FeatureCollection","features":[{"type":"Feature","id":"C01503",
            "geometry":{"type":"Point","coordinates":[23.99616,60.05374,0.0]},
            "properties":{"id":"C01503","name":"kt51_Inkoo","collectionStatus":"GATHERING",
              "presets":[{"id":"C0150301","inCollection":true},{"id":"C0150302","inCollection":false},
                         {"id":"C0150309","inCollection":true}]}}]}"#,
    );
    assert_eq!(cameras.len(), 1);
    assert_eq!((cameras[0].lat, cameras[0].lon), (60.05374, 23.99616));
    let views: Vec<&str> = cameras[0].views.iter().map(|view| &**view).collect();
    assert_eq!(
        views,
        [
            "https://weathercam.digitraffic.fi/C0150301.jpg",
            "https://weathercam.digitraffic.fi/C0150309.jpg"
        ]
    );
}

#[test]
fn dgt_devices_come_from_datex_ii() {
    let xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<d2:payload xmlns:ns2="http://levelC/schema/3/faultAndStatus" xmlns:loc="http://levelC/schema/3/locationReferencing" xmlns:fse="http://levelC/schema/3/faultAndStatusSpanishExtension" xmlns:d2="http://levelC/schema/3/d2Payload">
    <ns2:device id="176130" version="2">
        <ns2:typeOfDevice>camera</ns2:typeOfDevice>
        <ns2:pointLocation>
            <loc:supplementaryPositionalDescription><loc:roadInformation>
                <loc:roadDestination>BURGOS</loc:roadDestination>
                <loc:roadName>A-62</loc:roadName>
            </loc:roadInformation></loc:supplementaryPositionalDescription>
            <loc:pointCoordinates>
                <loc:latitude>42.2624</loc:latitude>
                <loc:longitude>-3.9403</loc:longitude>
            </loc:pointCoordinates>
        </ns2:pointLocation>
        <fse:deviceUrl>https://etraffic.dgt.es/camarasEtraffic/176130.jpg</fse:deviceUrl>
    </ns2:device>
    <ns2:device id="1" version="1">
        <loc:latitude>40</loc:latitude><loc:longitude>-3</loc:longitude>
        <fse:deviceUrl>https://example.com/elsewhere.jpg</fse:deviceUrl>
    </ns2:device>
</d2:payload>"#;
    let cameras = one(WebcamSource::Dgt, xml);
    assert_eq!(cameras.len(), 1, "a picture off DGT's host is left out");
    assert_eq!(&*cameras[0].id, "176130");
    assert_eq!(&*cameras[0].name, "A-62 → BURGOS");
    assert_eq!((cameras[0].lat, cameras[0].lon), (42.2624, -3.9403));
}

#[test]
fn nzta_and_tfl_turn_compass_words_into_bearings() {
    let nzta = one(
        WebcamSource::Nzta,
        r#"{"response":{"camera":[
            {"description":"South along Hinds Highway from Lagmhor Rd","direction":"Southbound",
             "id":714,"imageUrl":"/camera/714.jpg","latitude":-43.919632,"longitude":171.721055,
             "name":"SH1 Tinwald ","offline":false},
            {"id":715,"imageUrl":"https://elsewhere.example/x.jpg","latitude":-43,"longitude":171},
            {"id":716,"imageUrl":"/camera/716.jpg","latitude":-43,"longitude":171,"offline":true}
        ]}}"#,
    );
    assert_eq!(nzta.len(), 1);
    assert_eq!(
        &*nzta[0].name,
        "SH1 Tinwald: South along Hinds Highway from Lagmhor Rd"
    );
    assert_eq!(nzta[0].heading_deg, Some(180.0));
    assert_eq!(
        &*nzta[0].views[0],
        "https://www.trafficnz.info/camera/714.jpg"
    );
    let tfl = one(
        WebcamSource::Tfl,
        r#"[{"id":"JamCams_00002.00865","commonName":"Romford Rd / Tennyson Rd","lat":51.5418,"lon":0.0059,
             "additionalProperties":[{"key":"available","value":"true"},
               {"key":"imageUrl","value":"https://s3-eu-west-1.amazonaws.com/jamcams.tfl.gov.uk/00002.00865.jpg"},
               {"key":"view","value":"West"}]},
            {"id":"JamCams_1","commonName":"Off","lat":51.5,"lon":0.0,
             "additionalProperties":[{"key":"available","value":"false"},
               {"key":"imageUrl","value":"https://s3-eu-west-1.amazonaws.com/jamcams.tfl.gov.uk/1.jpg"}]}]"#,
    );
    assert_eq!(tfl.len(), 1);
    assert_eq!(&*tfl[0].id, "00002.00865");
    assert_eq!(tfl[0].heading_deg, Some(270.0));
}

#[test]
fn volcano_cameras_that_stopped_are_left_out_and_geonet_is_latitude_first() {
    let usgs = one(
        WebcamSource::UsgsAshCam,
        r#"{"webcams":[
            {"webcamCode":"akunIsland-N","webcamName":"Akun Island - N","latitude":54.146948,
             "longitude":-165.60517,"bearingDeg":350,"lastImageTimestamp":1796470000,
             "currentImageUrl":"https://volcview.wr.usgs.gov/ashcam-api/images/webcams/akunIsland-N/current.jpg",
             "externalUrl":"http://avcams.faa.gov/viewsite.php?bookmark=74IBZOLY"},
            {"webcamCode":"old","webcamName":"Old","latitude":54,"longitude":-165,
             "lastImageTimestamp":1743400286,
             "currentImageUrl":"https://volcview.wr.usgs.gov/ashcam-api/images/webcams/old/current.jpg"},
            {"webcamCode":"hvo","webcamName":"No place","latitude":0,"longitude":0,
             "lastImageTimestamp":1796470000,
             "currentImageUrl":"https://volcview.wr.usgs.gov/ashcam-api/images/webcams/hvo/current.jpg"}
        ]}"#,
    );
    assert_eq!(usgs.len(), 1);
    assert_eq!(usgs[0].heading_deg, Some(350.0));
    // A page that is not HTTPS is not offered.
    assert_eq!(usgs[0].page, None);
    let geonet = one(
        WebcamSource::GeoNet,
        r#"[{"features":[{"geometry":{"type":"Point","coordinates":[-39.16732,175.48055]},
              "properties":{"latest-image-large":"latest/ngauruhoe.jpg","title":"Ngauruhoe from West","azimuth":84},
              "type":"Feature","id":"ngauruhoe"}]},
            {"features":[{"geometry":{"type":"Point","coordinates":[-39.16732,175.48055]},
              "properties":{"latest-image-large":"latest/ngauruhoe.jpg","title":"Ngauruhoe from West","azimuth":84},
              "type":"Feature","id":"ngauruhoe"}]}]"#,
    );
    assert_eq!(geonet.len(), 1);
    assert_eq!((geonet[0].lat, geonet[0].lon), (-39.16732, 175.48055));
    assert_eq!(
        &*geonet[0].views[0],
        "https://images.geonet.org.nz/volcano/cameras/latest/ngauruhoe.jpg"
    );
}

#[test]
fn an_empty_or_broken_list_is_an_error() {
    assert!(list(WebcamSource::Panomax, br#"{"instances":[]}"#, NOW).is_err());
    assert!(list(WebcamSource::Tfl, b"<html>", NOW).is_err());
    assert!(list(WebcamSource::Dgt, b"<a><b></a>", NOW).is_err());
}

#[test]
fn pictures_come_only_from_their_services_hosts() {
    assert!(allowed_picture(
        WebcamSource::Panomax,
        "https://live-image.panomax.com/cams/7/recent_default.jpg"
    ));
    for refused in [
        "http://live-image.panomax.com/cams/7/recent_default.jpg",
        "https://live-image.panomax.com:8443/x.jpg",
        "https://live-image.panomax.com.evil.example/x.jpg",
        "https://127.0.0.1/x.jpg",
        "file:///etc/passwd",
    ] {
        assert!(
            !allowed_picture(WebcamSource::Panomax, refused),
            "{refused}"
        );
    }
    assert!(!allowed_picture(
        WebcamSource::Tfl,
        "https://live-image.panomax.com/cams/7/recent_default.jpg"
    ));
}

#[test]
fn every_service_has_a_code_and_https_hosts() {
    for source in WebcamSource::ALL {
        assert_eq!(WebcamSource::from_code(source.code()), Some(source));
        assert!(source.list().starts_with("https://"));
        assert!(!source.image_hosts().is_empty());
    }
}

#[test]
fn large_pictures_are_scaled_down() {
    let mut bytes = Vec::new();
    image::RgbImage::new(16_000, 800)
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Jpeg,
        )
        .unwrap();
    let picture = picture(&bytes).unwrap();
    assert_eq!((picture.width, picture.height), (8192, 410));
}

#[test]
fn recorded_cameras_show_as_one_list_and_per_service() {
    let mut webcams = LiveWebcams::default();
    let cameras = one(
        WebcamSource::Nzta,
        r#"{"response":{"camera":[{"id":714,"imageUrl":"/camera/714.jpg","latitude":-43.9,"longitude":171.7}]}}"#,
    );
    webcams.show_recorded(cameras);
    assert_eq!(webcams.shared_snapshot().len(), 1);
    let nzta = webcams
        .sources()
        .into_iter()
        .find(|status| status.source == WebcamSource::Nzta)
        .unwrap();
    assert_eq!((nzta.cameras, nzta.error), (1, None));
}

#[test]
fn the_network_table_lists_every_host_the_webcams_use() {
    let service = crate::network::SERVICES
        .iter()
        .find(|service| service.id == "webcams")
        .unwrap();
    for source in WebcamSource::ALL {
        let list = crate::network::host_of_url(source.list()).unwrap();
        assert!(service.hosts.contains(&list), "{list}");
        for host in source.image_hosts() {
            assert!(service.hosts.contains(host), "{host}");
        }
    }
}
