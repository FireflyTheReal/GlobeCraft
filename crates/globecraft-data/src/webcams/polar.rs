//! Antarctic research stations' cameras (research round 11), listed by the app as
//! their services publish no list: the US Antarctic Program's (its pictures' names
//! change, so the current one is asked for when shown), the British Antarctic
//! Survey's (half-hourly, with an archive) and the Australian Antarctic Division's
//! (the newest named on each station's page), and the University of Wisconsin's
//! AMRDC weather-station cameras near McMurdo.
use super::archive::Frame;
use super::decode::{Fields, camera};
use super::{Webcam, WebcamSource};

/// Where USAP's pictures are, by the name it answers.
const USAP_PICTURES: &str = "https://www.usap.gov/videoclipsandmaps/SouthPoleWebcam/";
/// BAS's newest picture of a station, and its archive (a folder a month).
const BAS_PICTURES: &str = "https://files.bas.ac.uk/webcams/pub/";
/// BAS takes a picture every half hour: a day of them on the timeline.
const BAS_RECENT_FRAMES: usize = 48;
/// How a BAS archive picture is named: `{station}-01-{ISO time}.jpg`.
const BAS_STAMP_FORMAT: &str = "%Y-%m-%dT%H:%M:%S";
const BAS_LABEL_FORMAT: &str = "%Y-%m-%d %H:%M UTC";
/// A BAS archive's month folder (`{YYYY}/{MM}`).
const BAS_MONTH_FORMAT: &str = "%Y/%m";
/// Where AAD's pictures are; the newest is named on each station's page.
const AAD_PICTURES: &str = "https://images.antarctica.gov.au/webcams/";

/// A camera GlobeCraft lists itself.
struct Station {
    id: &'static str,
    name: &'static str,
    at: (f64, f64),
    view: &'static str,
    page: &'static str,
}

const USAP_MCMURDO_PAGE: &str = "https://www.usap.gov/videoclipsandmaps/mcmwebcam.cfm";
const USAP_POLE_PAGE: &str = "https://www.usap.gov/videoclipsandmaps/spwebcam.cfm";
const USAP_PALMER_PAGE: &str = "https://www.usap.gov/videoclipsandmaps/palwebcam.cfm";

/// USAP's cameras, each view its current-picture answer (`webcams.cfc`): McMurdo's, the South Pole's (its Atmospheric Research Observatory
/// and Dark Sector) and Palmer's; the mobile one at McMurdo is left out.
const USAP: [Station; 7] = [
    Station {
        id: "mcmurdo-arrival-heights",
        name: "McMurdo Station, from Arrival Heights",
        at: (-77.8320, 166.6599),
        view: "https://www.usap.gov/components/webcams.cfc?method=outputCurrentCamImage&cameraLocation=McMurdo&camera=arrivalHeights",
        page: USAP_MCMURDO_PAGE,
    },
    Station {
        id: "mcmurdo-boresight",
        name: "McMurdo Station, bore site",
        at: (-77.8463, 166.6682),
        view: "https://www.usap.gov/components/webcams.cfc?method=outputCurrentCamImage&cameraLocation=McMurdo&camera=boreSite",
        page: USAP_MCMURDO_PAGE,
    },
    Station {
        id: "mcmurdo-aims",
        name: "McMurdo Station, AIMS",
        at: (-77.8463, 166.6682),
        view: "https://www.usap.gov/components/webcams.cfc?method=outputCurrentCamImage&cameraLocation=McMurdo&camera=aimsCam",
        page: USAP_MCMURDO_PAGE,
    },
    Station {
        id: "south-pole-aro",
        name: "South Pole, Atmospheric Research Observatory",
        at: (-89.98, -24.8),
        view: "https://www.usap.gov/components/webcams.cfc?method=outputCurrentCamImage&cameraLocation=South%20Pole&camera=aro",
        page: USAP_POLE_PAGE,
    },
    Station {
        id: "south-pole-dark-sector",
        name: "South Pole, Dark Sector telescopes",
        at: (-89.99, -24.8),
        view: "https://www.usap.gov/components/webcams.cfc?method=outputCurrentCamImage&cameraLocation=South%20Pole&camera=darksector",
        page: USAP_POLE_PAGE,
    },
    Station {
        id: "palmer",
        name: "Palmer Station",
        at: (-64.7743, -64.0531),
        view: "https://www.usap.gov/components/webcams.cfc?method=outputCurrentCamImage&cameraLocation=Palmer&camera=palmer",
        page: USAP_PALMER_PAGE,
    },
    Station {
        id: "palmer-penguins",
        name: "Palmer Station, penguins",
        at: (-64.7743, -64.0531),
        view: "https://www.usap.gov/components/webcams.cfc?method=outputCurrentCamImage&cameraLocation=Palmer&camera=penguin",
        page: USAP_PALMER_PAGE,
    },
];

const BAS_PAGE: &str = "https://www.bas.ac.uk/data/our-data/images/webcams/";

/// BAS's stations (its ship, the RRS Sir David Attenborough, moves and is left out).
const BAS: [Station; 6] = [
    Station {
        id: "rothera",
        name: "Rothera Research Station",
        at: (-67.5688, -68.1250),
        view: "https://files.bas.ac.uk/webcams/pub/rothera/latest/latest.jpg",
        page: BAS_PAGE,
    },
    Station {
        id: "halley",
        name: "Halley VI Research Station",
        at: (-75.5800, -26.5700),
        view: "https://files.bas.ac.uk/webcams/pub/halley/latest/latest.jpg",
        page: BAS_PAGE,
    },
    Station {
        id: "signy",
        name: "Signy Research Station",
        at: (-60.7083, -45.5950),
        view: "https://files.bas.ac.uk/webcams/pub/signy/latest/latest.jpg",
        page: BAS_PAGE,
    },
    Station {
        id: "bird_island",
        name: "Bird Island Research Station, South Georgia",
        at: (-54.0098, -38.0542),
        view: "https://files.bas.ac.uk/webcams/pub/bird_island/latest/latest.jpg",
        page: BAS_PAGE,
    },
    Station {
        id: "kep",
        name: "King Edward Point, South Georgia",
        at: (-54.2833, -36.4944),
        view: "https://files.bas.ac.uk/webcams/pub/kep/latest/latest.jpg",
        page: BAS_PAGE,
    },
    Station {
        id: "nyalesund",
        name: "NERC Arctic Research Station, Ny-Ålesund",
        at: (78.9243, 11.9311),
        view: "https://files.bas.ac.uk/webcams/pub/nyalesund/latest/latest.jpg",
        page: BAS_PAGE,
    },
];

/// AAD's stations: each one's page, which names its newest picture.
const AAD: [Station; 4] = [
    Station {
        id: "casey",
        name: "Casey research station",
        at: (-66.2823, 110.5279),
        view: "https://www.antarctica.gov.au/antarctic-operations/webcams/casey/",
        page: "https://www.antarctica.gov.au/antarctic-operations/webcams/casey/",
    },
    Station {
        id: "davis",
        name: "Davis research station",
        at: (-68.5764, 77.9689),
        view: "https://www.antarctica.gov.au/antarctic-operations/webcams/davis/",
        page: "https://www.antarctica.gov.au/antarctic-operations/webcams/davis/",
    },
    Station {
        id: "mawson",
        name: "Mawson research station",
        at: (-67.6033, 62.8738),
        view: "https://www.antarctica.gov.au/antarctic-operations/webcams/mawson/",
        page: "https://www.antarctica.gov.au/antarctic-operations/webcams/mawson/",
    },
    Station {
        id: "macquarie",
        name: "Macquarie Island research station",
        at: (-54.4995, 158.9372),
        view: "https://www.antarctica.gov.au/antarctic-operations/webcams/macquarie-island/",
        page: "https://www.antarctica.gov.au/antarctic-operations/webcams/macquarie-island/",
    },
];

const AMRDC_PAGE: &str =
    "https://amrdc.ssec.wisc.edu/real-time-data/surface/niwc-aws-webcam-images";

/// AMRDC's weather-station cameras that send pictures (December 2026); places from
/// AMRDC's 2023–24 station list (Herbie Alley's from its station history). Ford Rock,
/// White Island South and Phoenix have sent none since 2025–26 and are left out, as is
/// the McMurdo Sound camera, whose place is not published.
const AMRDC: [Station; 4] = [
    Station {
        id: "C100",
        name: "Herbie Alley North weather station",
        at: (-78.08317, 166.68),
        view: "https://amrdc.ssec.wisc.edu/web_products/niwc/webcam/C100_latest.jpg",
        page: AMRDC_PAGE,
    },
    Station {
        id: "C106",
        name: "Cape Royds weather station",
        at: (-77.54495, 166.22738),
        view: "https://amrdc.ssec.wisc.edu/web_products/niwc/webcam/C106_latest.jpg",
        page: AMRDC_PAGE,
    },
    Station {
        id: "C108",
        name: "Biesiada Crevasse weather station",
        at: (-77.84128, 169.27562),
        view: "https://amrdc.ssec.wisc.edu/web_products/niwc/webcam/C108_latest.jpg",
        page: AMRDC_PAGE,
    },
    Station {
        id: "NZFX_Herbie",
        name: "Herbie Alley",
        at: (-78.10, 166.67),
        view: "https://amrdc.ssec.wisc.edu/web_products/niwc/webcam/NZFX_Herbie_latest.jpg",
        page: AMRDC_PAGE,
    },
];

/// The cameras of a polar service, when `source` is one.
pub(super) fn cameras(source: WebcamSource) -> Option<Vec<Webcam>> {
    let table: &[Station] = match source {
        WebcamSource::Usap => &USAP,
        WebcamSource::Bas => &BAS,
        WebcamSource::Aad => &AAD,
        WebcamSource::Amrdc => &AMRDC,
        _ => return None,
    };
    Some(
        table
            .iter()
            .filter_map(|station| {
                camera(
                    source,
                    Fields {
                        id: station.id.to_owned(),
                        name: station.name.to_owned(),
                        at: station.at,
                        heading_deg: None,
                        fov_deg: None,
                        views: vec![station.view.to_owned()],
                        page: Some(station.page.to_owned()),
                        interval_secs: None,
                        stream: None,
                    },
                )
            })
            .collect(),
    )
}

/// USAP's answer for a camera (`spole00042.jpg?=89186491.6597,Live,Live`) as its
/// picture's address; an error naming its status when it is not live.
pub(super) fn usap_picture(answer: &str) -> Result<String, crate::Error> {
    let mut fields = answer.trim().split(',');
    let file = fields.next().unwrap_or_default().trim();
    let state = fields.next().unwrap_or_default().trim();
    let status = fields.next().unwrap_or_default().trim();
    let file = file.split('?').next().unwrap_or_default();
    let named = !file.is_empty()
        && file.ends_with(".jpg")
        && file
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'));
    if state != "Live" || !named || file == "camera-offline.jpg" {
        return Err(crate::Error::msg(format!(
            "this USAP camera is not sending pictures ({status})"
        )));
    }
    Ok(format!("{USAP_PICTURES}{file}"))
}

/// The newest picture an AAD station's page names.
pub(super) fn aad_picture(html: &str) -> Option<String> {
    html.split(AAD_PICTURES).skip(1).find_map(|rest| {
        let path = &rest[..rest.find(['"', '\'', ' ', ')'])?];
        let valid = path.ends_with(".jpg")
            && !path.contains("..")
            && path
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'-' | b'_'));
        valid.then(|| format!("{AAD_PICTURES}{path}"))
    })
}

/// The month's archive folder for a BAS camera (`…/{station}/latest/latest.jpg`) at
/// `now` (Unix seconds).
pub(super) fn bas_archive(view: &str, now: f64) -> Option<String> {
    let now = chrono::DateTime::from_timestamp(now as i64, 0)?;
    let station = view
        .strip_prefix(BAS_PICTURES)?
        .strip_suffix("/latest/latest.jpg")?;
    Some(format!(
        "{BAS_PICTURES}{station}/archive/{}/data/",
        now.format(BAS_MONTH_FORMAT)
    ))
}

/// A BAS archive folder's last day of pictures, oldest first.
pub(super) fn bas_frames(folder: &str, listing: &str) -> Vec<Frame> {
    let Ok(base) = reqwest::Url::parse(folder) else {
        return Vec::new();
    };
    let mut frames: Vec<Frame> = listing
        .split("href=\"./")
        .skip(1)
        .filter_map(|rest| {
            let file = &rest[..rest.find('"')?];
            let stamp = file.strip_suffix(".jpg")?.split_once("-01-")?.1;
            if file.contains(['/', '\\']) {
                return None;
            }
            let taken = chrono::NaiveDateTime::parse_from_str(stamp, BAS_STAMP_FORMAT).ok()?;
            Some(Frame {
                label: taken.format(BAS_LABEL_FORMAT).to_string().into(),
                address: base.join(&format!("./{file}")).ok()?.to_string().into(),
            })
        })
        .collect();
    let skip = frames.len().saturating_sub(BAS_RECENT_FRAMES);
    frames.drain(..skip);
    frames
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_camera_is_on_its_hosts() {
        for (source, count) in [
            (WebcamSource::Usap, USAP.len()),
            (WebcamSource::Bas, BAS.len()),
            (WebcamSource::Aad, AAD.len()),
            (WebcamSource::Amrdc, AMRDC.len()),
        ] {
            assert_eq!(cameras(source).unwrap().len(), count, "{source:?}");
        }
        assert!(cameras(WebcamSource::Tfl).is_none());
    }

    #[test]
    fn usap_answers_name_the_current_picture() {
        assert_eq!(
            usap_picture("spole00042.jpg?=89186491.6597,Live,Live \n").unwrap(),
            "https://www.usap.gov/videoclipsandmaps/SouthPoleWebcam/spole00042.jpg"
        );
        assert!(usap_picture("camera-offline.jpg,Disabled,Seasonal Downtime").is_err());
        assert!(usap_picture("../x.jpg,Live,Live").is_err());
    }

    #[test]
    fn aad_pages_name_their_newest_picture() {
        let page = r#"<a href="https://images.antarctica.gov.au/webcams/casey/2026/12/08/C2612080618s.jpg"><img src="https://images.antarctica.gov.au/webcams/casey/2026/12/08/C2612080618s.jpg"></a>"#;
        assert_eq!(
            aad_picture(page).as_deref(),
            Some("https://images.antarctica.gov.au/webcams/casey/2026/12/08/C2612080618s.jpg")
        );
        assert!(aad_picture("no pictures").is_none());
    }

    #[test]
    fn bas_archive_pictures_of_the_last_day() {
        // 2026-12-08 06:00 UTC.
        let now = 1_796_709_600.0;
        let folder = bas_archive(
            "https://files.bas.ac.uk/webcams/pub/rothera/latest/latest.jpg",
            now,
        )
        .unwrap();
        assert_eq!(
            folder,
            "https://files.bas.ac.uk/webcams/pub/rothera/archive/2026/12/data/"
        );
        let listing: String = (0..60)
            .map(|half_hour| {
                format!(
                    r#"<a href="./rothera-01-2026-12-0{}T{:02}:{:02}:04.jpg">"#,
                    1 + half_hour / 48,
                    (half_hour % 48) / 2,
                    (half_hour % 2) * 30
                )
            })
            .collect();
        let frames = bas_frames(&folder, &listing);
        assert_eq!(frames.len(), BAS_RECENT_FRAMES);
        let last = frames.last().unwrap();
        assert_eq!(&*last.label, "2026-12-02 05:30 UTC");
        assert_eq!(
            &*last.address,
            "https://files.bas.ac.uk/webcams/pub/rothera/archive/2026/12/data/rothera-01-2026-12-02T05:30:04.jpg"
        );
    }
}
