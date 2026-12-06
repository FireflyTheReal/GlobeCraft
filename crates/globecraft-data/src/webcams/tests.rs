//! Each service's list, trimmed from answers recorded on 5 Dec 2026.
use super::archive::{caltrans, digitraffic_frames, foto_webcam, panomax_frames, river};
use super::decode::list;
use super::picture::{picture, sharper};
use super::*;
use std::time::Duration;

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
             "currentImageUrl":"https://volcview.wr.usgs.gov/ashcam-api/images/webcams/hvo/current.jpg"},
            {"webcamCode":"kilauea-k2-cam","webcamName":"kilauea-k2-cam","latitude":0,"longitude":0,
             "bearingDeg":0,"vnum":"332010","lastImageTimestamp":1796470000,
             "currentImageUrl":"https://volcview.wr.usgs.gov/ashcam-api/images/webcams/kilauea-k2-cam/current.jpg"}
        ]}"#,
    );
    assert_eq!(usgs.len(), 2);
    assert_eq!(usgs[0].heading_deg, Some(350.0));
    // HVO's cameras listed at 0, 0: at Kīlauea's summit, no heading.
    assert_eq!((usgs[1].lat, usgs[1].lon), (19.421, -155.287));
    assert_eq!(usgs[1].heading_deg, None);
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
    let shown = picture(&bytes, 8192).unwrap();
    assert_eq!((shown.levels[0].width, shown.levels[0].height), (8192, 410));
    // Halved down to 256 pixels on the longer side: 8192, 4096, … 256.
    let sizes: Vec<(u32, u32)> = shown.levels.iter().map(|l| (l.width, l.height)).collect();
    assert_eq!(sizes.len(), 6);
    assert_eq!(sizes[5], (256, 12));
    assert!(
        shown
            .levels
            .iter()
            .all(|l| l.rgba.len() == (l.width * l.height * 4) as usize)
    );
    // A sharper picture keeps up to twice that.
    let sharp = picture(&bytes, 16_384).unwrap();
    assert_eq!(
        (sharp.levels[0].width, sharp.levels[0].height),
        (16_000, 800)
    );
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
        // Roundshot's pages are on its operators' subdomains (`*.roundshot.com`);
        // Korea's list is on port 9443.
        let list = crate::network::host_of_url(source.list()).unwrap();
        assert!(
            on_hosts(service.hosts, source.list()) || service.hosts.contains(&list),
            "{}",
            source.list()
        );
        for host in source.image_hosts().iter().chain(source.stream_hosts()) {
            assert!(service.hosts.contains(host), "{host}");
        }
    }
}

#[test]
fn river_cameras_with_a_picture_today_and_lithuanian_ones() {
    let rivers = one(
        WebcamSource::UsgsRivers,
        r#"[{"camId":"IL_Lick_Creek_near_Woodside","camDesc":"Lick Creek near Woodside, IL",
             "lat":"39.71553889","lng":"-89.7024444","newestImageDT":"2026-12-05T11:00:02.000Z",
             "smallDir":"https://usgs-nims-images.s3.amazonaws.com/720/IL_Lick_Creek_near_Woodside/",
             "hideCam":false,"ingest":{"intr":15}},
            {"camId":"old","lat":"40","lng":"-90","newestImageDT":"2026-10-01T00:00:00Z",
             "smallDir":"https://usgs-nims-images.s3.amazonaws.com/720/old/"}]"#,
    );
    assert_eq!(rivers.len(), 1);
    assert_eq!(rivers[0].interval_secs, Some(900));
    assert_eq!(rivers[0].refresh(), Duration::from_secs(900));
    let lithuania = one(
        WebcamSource::Lithuania,
        r#"[{"layer":"VKR","features":[{"id":"5","name":"Pabradė 102 41,46",
            "points":[{"min":9,"max":99,"point":[54.956796,25.682000]}]}]}]"#,
    );
    assert_eq!((lithuania[0].lat, lithuania[0].lon), (54.956796, 25.682));
    assert_eq!(
        &*lithuania[0].views[0],
        "https://eismoinfo.lt/eismoinfo-backend/image-provider/camera/last?id=5"
    );
    assert!(!WebcamSource::Lithuania.default_on() && WebcamSource::UsgsRivers.default_on());
}

#[test]
fn windy_answers_give_both_pictures_and_the_box_is_north_east_south_west() {
    let cameras = one(
        WebcamSource::Windy,
        r#"{"webcams":[{"title":"St. Gallen › East: Klosterplatz","webcamId":1227972392,"status":"active",
            "images":{"current":{"preview":"https://imgproxy.windy.com/_/preview/plain/current/1227972392/original.jpg?v=2"},
                      "daylight":{"preview":"https://imgproxy.windy.com/_/preview/plain/daylight/1227972392/original.jpg?v=2"}},
            "location":{"latitude":47.42,"longitude":9.37},
            "urls":{"detail":"https://www.windy.com/webcams/1227972392"}}]}"#,
    );
    assert_eq!(cameras[0].views.len(), 2);
    assert_eq!(
        cameras[0].page.as_deref(),
        Some("https://www.windy.com/webcams/1227972392")
    );
    assert_eq!(
        super::windy::bbox(47.0, 11.0, 111.2),
        "48.0000,12.4663,46.0000,9.5337"
    );
}

#[test]
fn archives_name_each_past_picture() {
    let date = chrono::NaiveDate::from_ymd_opt(2026, 12, 4).unwrap();
    let day = serde_json::json!({"date":"2026-12-04","storage":43,
        "images":[{"time":"07:20:00","available":true},{"time":"07:30:00","available":false}]});
    let frames = panomax_frames("927", date, &day);
    assert_eq!(frames.len(), 1);
    assert_eq!(&*frames[0].label, "2026-12-04 07:20");
    assert_eq!(
        &*frames[0].address,
        "https://panodata43.panomax.com/cams/927/2026/12/04/07-20-00_default.jpg"
    );
    assert!(allowed_picture(WebcamSource::Panomax, &frames[0].address));
    // Foto-Webcam.eu: one every interval of a past day, up to now today.
    let view = "https://www.foto-webcam.eu/webcam/bardolino/current/1200.jpg";
    let noon = chrono::DateTime::parse_from_rfc3339("2026-12-04T11:05:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);
    let today = foto_webcam(view, Some(1800), date, noon);
    // 00:00 to 12:05 Berlin time, every half hour.
    assert_eq!(today.len(), 25);
    assert_eq!(
        &*today[24].address,
        "https://www.foto-webcam.eu/webcam/bardolino/2026/12/04/1200_lm.jpg"
    );
    let earlier = date.pred_opt().unwrap();
    assert_eq!(foto_webcam(view, Some(1800), earlier, noon).len(), 48);
    let history = serde_json::json!({"presets":[{"id":"C0150301","history":[
        {"lastModified":"2026-12-04T18:18:12Z","imageUrl":"https://weathercam.digitraffic.fi/C0150301.jpg?versionId=a"}]},
        {"id":"C0150302","history":[{"lastModified":"2026-12-04T18:18:12Z","imageUrl":"https://weathercam.digitraffic.fi/C0150302.jpg?versionId=b"}]}]});
    let finnish = digitraffic_frames("https://weathercam.digitraffic.fi/C0150301.jpg", &history);
    assert_eq!(finnish.len(), 1);
    assert_eq!(&*finnish[0].label, "2026-12-04 20:18");
    let rivers = river(
        "https://usgs-nims-images.s3.amazonaws.com/720/IL_x/",
        vec![
            "IL_x___2026-12-05T18-00-02Z.jpg".into(),
            "IL_x___2026-12-05T17-45-01Z.jpg".into(),
        ],
    );
    assert_eq!(&*rivers[0].label, "2026-12-05 17:45 UTC");
    assert!(
        rivers[1]
            .address
            .ends_with("IL_x___2026-12-05T18-00-02Z.jpg")
    );
}

#[test]
fn sharper_pictures_and_wildcard_hosts() {
    assert_eq!(
        sharper(
            WebcamSource::Panomax,
            "https://live-image.panomax.com/cams/7/recent_default.jpg"
        ),
        "https://live-image.panomax.com/cams/7/recent_hd.jpg"
    );
    assert_eq!(
        sharper(
            WebcamSource::FotoWebcam,
            "https://www.foto-webcam.eu/webcam/x/current/1200.jpg"
        ),
        "https://www.foto-webcam.eu/webcam/x/current/1920.jpg"
    );
    // `*.panomax.com` is any host under it, not the domain itself or a look-alike.
    assert!(allowed_picture(
        WebcamSource::Panomax,
        "https://panodata9.panomax.com/cams/7/x.jpg"
    ));
    for refused in [
        "https://panomax.com/x.jpg",
        "https://evilpanomax.com/x.jpg",
        "https://panomax.com.evil.example/x.jpg",
    ] {
        assert!(
            !allowed_picture(WebcamSource::Panomax, refused),
            "{refused}"
        );
    }
}

#[test]
fn caltrans_and_virginia_cameras_with_their_video_and_caltrans_past_pictures() {
    let california = one(
        WebcamSource::Caltrans,
        r#"{"data":[{"cctv":{"index":"1","location":{"district":"7","locationName":"I-110 : (196) Avenue 26 Off Ramp",
            "longitude":"-118.2215","latitude":"34.0837","direction":"South"},"inService":"true",
            "imageData":{"streamingVideoURL":"https://wzmedia.dot.ca.gov/D7/CCTV-196.stream/playlist.m3u8",
            "static":{"currentImageUpdateFrequency":"2",
            "currentImageURL":"https://cwwp2.dot.ca.gov/data/d7/cctv/image/i110196avenue26offramp/i110196avenue26offramp.jpg"}}}},
            {"cctv":{"index":"2","location":{"district":"7","latitude":"34","longitude":"-118"},"inService":"false",
            "imageData":{"static":{"currentImageURL":"https://cwwp2.dot.ca.gov/data/d7/cctv/image/x/x.jpg"}}}}]}"#,
    );
    assert_eq!(california.len(), 1);
    assert_eq!(&*california[0].id, "7-1");
    assert_eq!(california[0].heading_deg, Some(180.0));
    assert_eq!(california[0].interval_secs, Some(120));
    assert_eq!(
        california[0].stream.as_deref(),
        Some("https://wzmedia.dot.ca.gov/D7/CCTV-196.stream/playlist.m3u8")
    );
    let past = caltrans(&california[0].views[0]);
    assert_eq!(past.len(), 8);
    assert_eq!(&*past[0].label, "−120 min");
    assert_eq!(
        &*past[7].address,
        "https://cwwp2.dot.ca.gov/data/d7/cctv/image/i110196avenue26offramp/previous/i110196avenue26offramp-1.jpg"
    );
    let virginia = one(
        WebcamSource::Vdot,
        r#"{"features":[{"geometry":{"type":"Point","coordinates":[-77.3055,38.84519]},
            "properties":{"active":true,"id":"3958","description":"University Drive and Sager Avenue",
            "image_url":"https://snapshot.vdotcameras.com/thumbs/0i6a.flv.png",
            "https_url":"https://media-sfs7.vdotcameras.com/rtplive/0i6a/playlist.m3u8","direction":""}}]}"#,
    );
    assert_eq!(virginia.len(), 1);
    assert!(virginia[0].stream.is_some());
    assert_eq!(virginia[0].heading_deg, None);
}

#[test]
fn open_data_hub_shows_cc0_pictures_and_leaves_viewers_feratel_and_other_services_out() {
    let cameras = one(
        WebcamSource::OpenDataHub,
        r#"{"TotalResults":5,"Items":[
            {"Id":"A22_68","Active":true,"Shortname":"km 68",
             "Webcamname":{"de":"Bozen Nord","it":"Bolzano Nord"},
             "GpsPoints":{"position":{"Latitude":46.53,"Longitude":11.37}},
             "Webcamurl":"https://www.autobrennero.it/WebCamImg/km68.jpg",
             "LicenseInfo":{"License":"CC0"}},
            {"Id":"DSS_1773848339","Active":true,"Shortname":"3 Zinnen Racing Area",
             "GpsPoints":{"position":{"Latitude":46.7275,"Longitude":12.2025}},
             "Webcamurl":"https://wtvthmb.feratel.com/thumbnails/6202.jpeg?t=38&design=v5",
             "Streamurl":"https://webtv.feratel.com/webtv/?design=v4&cam=6202",
             "LicenseInfo":{"License":"CC0"}},
            {"Id":"FERATEL_X_5630","Active":true,"Shortname":"A viewer, not a picture",
             "GpsPoints":{"position":{"Latitude":46.99,"Longitude":12.59}},
             "Webcamurl":"http://webtv.feratel.com/webtv/?cam=5630",
             "LicenseInfo":{"License":"CC0"}},
            {"Id":"DSS_2848","Active":true,"Shortname":"Ciampac (Panomax lists it)",
             "GpsPoints":{"position":{"Latitude":46.45,"Longitude":11.77}},
             "Webcamurl":"https://panodata.panomax.com/cams/1674/skiareaciampac.jpg",
             "LicenseInfo":{"License":"CC0"}},
            {"Id":"1B6AFC7F-90AC","Active":true,"Shortname":"No licence",
             "GpsPoints":{"position":{"Latitude":46.9,"Longitude":11.9}},
             "Webcamurl":"https://webcams.kronplatz.com/webcam/x/webcam3.jpg",
             "LicenseInfo":{"License":""}}
        ]}"#,
    );
    assert_eq!(cameras.len(), 1, "Feratel thumbnails are left out");
    let a22 = &cameras[0];
    assert_eq!((&*a22.id, &*a22.name), ("A22_68", "Bozen Nord"));
    assert_eq!((a22.lat, a22.lon), (46.53, 11.37));
    assert!(allowed_picture(
        WebcamSource::OpenDataHub,
        "https://kastelruth.it-wms.com/panorama1.jpg"
    ));
}

#[test]
fn windy_cameras_link_their_timelapse_players() {
    let camera = Webcam {
        source: WebcamSource::Windy,
        id: "1592498510".into(),
        name: "Innsbruck".into(),
        lat: 47.27,
        lon: 11.39,
        heading_deg: None,
        fov_deg: None,
        views: Arc::from([Arc::from(
            "https://imgproxy.windy.com/_/preview/plain/current/1592498510/original.jpg?v=2",
        )]),
        page: None,
        interval_secs: None,
        stream: None,
    };
    let players = camera.timelapses();
    assert_eq!(players.len(), 4);
    assert_eq!(
        players[3].1,
        "https://webcams.windy.com/webcams/public/embed/player/1592498510/lifetime"
    );
    let panomax = Webcam {
        source: WebcamSource::Panomax,
        ..camera
    };
    assert!(panomax.timelapses().is_empty());
}

#[test]
fn delaware_cameras_are_their_streams() {
    let cameras = one(
        WebcamSource::Deldot,
        r#"{"cameraCount":3,"videoCameras":[
            {"urls":{"m3u8":"http://video.deldot.gov:1935/live/KCAM001.stream/playlist.m3u8",
                     "m3u8s":"https://video.deldot.gov:443/live/KCAM001.stream/playlist.m3u8"},
             "id":"KCAM001","title":"DE 1 @ MILFORD NECK RD (NORTH OFF)","county":"Kent",
             "lat":38.990956,"lon":-75.448636,"enabled":true,"status":"Active"},
            {"urls":{"m3u8s":"https://video.deldot.gov/live/KCAM002.stream/playlist.m3u8"},
             "id":"KCAM002","title":"Down","lat":39.0,"lon":-75.5,"enabled":true,
             "status":"Unavailable"},
            {"urls":{"m3u8s":"https://elsewhere.example/live/x/playlist.m3u8"},
             "id":"KCAM003","title":"Elsewhere","lat":39.0,"lon":-75.5,"enabled":true,
             "status":"Active"}
        ]}"#,
    );
    assert_eq!(cameras.len(), 1);
    let stream = "https://video.deldot.gov/live/KCAM001.stream/playlist.m3u8";
    assert_eq!(&*cameras[0].views[0], stream);
    assert_eq!(cameras[0].stream.as_deref(), Some(stream));
}
#[test]
fn round_six_road_lists_decode() {
    let maryland = one(
        WebcamSource::Maryland,
        r#"[{"cctvIp":"strmr5.sha.maryland.gov","commMode":"ONLINE","description":"I-270 & Old Hundred Rd (MD 109)(CAM 165)",
             "id":"7a00a1dc01250075004d823633235daa","lat":39.2773,"lon":-77.3236,"name":"I-270 & Old Hundred Rd",
             "opStatus":"OK","publicVideoURL":"https://chart.maryland.gov/Video/GetVideo/7a00a1dc01250075004d823633235daa"},
            {"cctvIp":"strmr3.sha.maryland.gov","id":"0b","lat":39.0,"lon":-77.0,"opStatus":"COMM_FAILURE"},
            {"cctvIp":"evil.example/x","id":"0c","lat":39.0,"lon":-77.0,"opStatus":"OK"}]"#,
    );
    assert_eq!(maryland.len(), 1);
    let stream =
        "https://strmr5.sha.maryland.gov/rtplive/7a00a1dc01250075004d823633235daa/playlist.m3u8";
    assert_eq!(maryland[0].stream.as_deref(), Some(stream));
    let ontario = one(
        WebcamSource::Ibi(crate::webcams::sources::Ibi511::Ontario),
        r#"[{"Id":455,"Source":"COMPASS - Central","Roadway":"Highway 407","Direction":"Unknown",
             "Latitude":43.992,"Longitude":-78.6864,"Location":"Highway 407 East of Bethesda",
             "Views":[{"Id":815,"Url":"https://511on.ca/map/Cctv/815","Status":"Enabled","Description":""},
                      {"Id":816,"Url":"https://511on.ca/map/Cctv/816","Status":"Disabled"}]}]"#,
    );
    assert_eq!(&*ontario[0].views[0], "https://511on.ca/map/Cctv/815");
    assert_eq!(ontario[0].views.len(), 1);
    let wsdot = one(
        WebcamSource::Wsdot,
        r#"[{"CameraID":9007,"Title":"I-5 at NE 45th St","ImageURL":"http://images.wsdot.wa.gov/nw/005vc16952.jpg",
             "IsActive":true,"DisplayLatitude":47.66,"DisplayLongitude":-122.32,
             "CameraLocation":{"Latitude":47.66,"Longitude":-122.32}}]"#,
    );
    assert_eq!(
        &*wsdot[0].views[0],
        "https://images.wsdot.wa.gov/nw/005vc16952.jpg"
    );
}

#[test]
fn round_six_city_and_asia_lists_decode() {
    let calgary = one(
        WebcamSource::Calgary,
        r#"[{"camera_url":{"url":"https://trafficcam.calgary.ca/loc0.jpg","description":"Camera 1"},
             "quadrant":"SW/SE","camera_location":"Glenmore Trail / Macleod Trail S",
             "point":{"type":"Point","coordinates":[-114.0715855,50.993989]}}]"#,
    );
    assert_eq!((&*calgary[0].id, calgary[0].lat), ("loc0", 50.993989));
    let drivebc = one(
        WebcamSource::DriveBc,
        "\u{feff}id,cam_group,camName,links_camDetailsPage,links_imageURL,highway_number,caption,credit,region_name,orientation,latitude,longitude,elevation\n\
         999,998,Haney Bypass - SE,https://www.drivebc.ca/cameras/999,https://www.drivebc.ca/images/999.jpg,7,\"Highway 7, near River Road, looking southeast.\",,Lower Mainland,SE,49.211874,-122.602518,15\n",
    );
    assert_eq!(&*drivebc[0].name, "Haney Bypass - SE");
    assert_eq!(drivebc[0].heading_deg, Some(135.0));
    let hong_kong = one(
        WebcamSource::HongKong,
        "<image-list><image><key>H429F</key><description>Aberdeen Praya Road near Fish Market [H429F]</description>\
         <latitude>22.24845</latitude><longitude>114.1505</longitude>\
         <url>https://tdcctv.data.one.gov.hk/H429F.JPG</url></image></image-list>",
    );
    assert_eq!(
        &*hong_kong[0].views[0],
        "https://tdcctv.data.one.gov.hk/H429F.JPG"
    );
    let qld = one(
        WebcamSource::Qld,
        r#"{"type":"FeatureCollection","features":[{"type":"Feature","geometry":{"type":"Point","coordinates":[151.95,-27.56]},
             "properties":{"id":5,"url":"http://api.qldtraffic.qld.gov.au/v1/webcams/5",
             "description":"Toowoomba - Down the Range - East","direction":"East",
             "image_url":"http://qldtraffic.qld.gov.au/cameras/toowoomba_range-east.jpg"}}]}"#,
    );
    assert_eq!(qld[0].heading_deg, Some(90.0));
    assert!(qld[0].views[0].starts_with("https://"));
}
