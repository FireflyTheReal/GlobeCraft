//! The "511" traveller-information sites built on IBI Group's platform: every one
//! serves `GET /api/v2/get/cameras?key=…&format=json` alike, with a free developer
//! key per site (10 calls a minute), and its cameras' pictures at
//! `{site}/map/Cctv/{view}`. The `Direction` they give is the traffic direction
//! watched, not where the camera looks, so no heading is taken from it.
use super::decode::{Fields, camera, number, place, text_or_number};
use super::{Webcam, WebcamSource};
use serde_json::Value;

/// One "511" site.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Ibi511 {
    Ontario,
    Alberta,
    Yukon,
    NewBrunswick,
    Newfoundland,
    Georgia,
    Arizona,
    Nevada,
    Utah,
    Wisconsin,
    Idaho,
    Louisiana,
    Pennsylvania,
    Florida,
    Connecticut,
    NewEngland,
    Alaska,
    Manitoba,
    Saskatchewan,
    NovaScotia,
    SouthAfrica,
    NorthCarolina,
}

/// What GlobeCraft knows of a site.
pub struct Site {
    /// Its code among the webcam services (`ibi-…`).
    pub code: &'static str,
    pub name: &'static str,
    /// Its host: the list and the pictures come from it.
    pub host: &'static str,
    /// The same, as the hosts its pictures may come from.
    pub hosts: &'static [&'static str],
    pub home: &'static str,
    /// Its key's id in Settings → Keys.
    pub key: &'static str,
    /// Its list (the key is added to it).
    pub list: &'static str,
    /// Where its key is had.
    pub signup: &'static str,
    pub credit: &'static str,
}

macro_rules! site {
    ($code:literal, $name:literal, $host:literal, $credit:literal) => {
        Site {
            code: concat!("ibi-", $code),
            name: $name,
            host: $host,
            hosts: &[$host],
            home: concat!("https://", $host, "/"),
            key: concat!("ibi_", $code),
            list: concat!("https://", $host, "/api/v2/get/cameras?format=json"),
            signup: concat!("https://", $host, "/developers/doc"),
            credit: $credit,
        }
    };
}

static ONTARIO: Site = site!("ontario", "Ontario 511", "511on.ca", "Ontario 511 (MTO)");
static ALBERTA: Site = site!("alberta", "511 Alberta", "511.alberta.ca", "511 Alberta");
static YUKON: Site = site!("yukon", "511 Yukon", "511yukon.ca", "511 Yukon");
static NEW_BRUNSWICK: Site = site!(
    "newbrunswick",
    "New Brunswick 511",
    "511.gnb.ca",
    "New Brunswick 511"
);
static NEWFOUNDLAND: Site = site!(
    "newfoundland",
    "Newfoundland and Labrador 511",
    "511nl.ca",
    "NL 511"
);
static GEORGIA: Site = site!("georgia", "Georgia 511", "511ga.org", "Georgia DOT 511");
static ARIZONA: Site = site!(
    "arizona",
    "AZ511 (Arizona)",
    "az511.gov",
    "Arizona DOT, AZ511"
);
static NEVADA: Site = site!(
    "nevada",
    "NVRoads (Nevada)",
    "www.nvroads.com",
    "Nevada DOT, NVRoads"
);
static UTAH: Site = site!(
    "utah",
    "UDOT Traffic (Utah)",
    "udottraffic.utah.gov",
    "Utah DOT, UDOT Traffic"
);
static WISCONSIN: Site = site!(
    "wisconsin",
    "511 Wisconsin",
    "511wi.gov",
    "Wisconsin DOT, 511WI"
);
static IDAHO: Site = site!(
    "idaho",
    "511 Idaho",
    "511.idaho.gov",
    "Idaho Transportation Department"
);
static LOUISIANA: Site = site!(
    "louisiana",
    "511 Louisiana",
    "511la.org",
    "Louisiana DOTD, 511LA"
);
static PENNSYLVANIA: Site = site!("pennsylvania", "511PA", "511pa.com", "PennDOT, 511PA");
static FLORIDA: Site = site!(
    "florida",
    "FL511 (Florida)",
    "fl511.com",
    "Florida DOT, FL511"
);
static CONNECTICUT: Site = site!(
    "connecticut",
    "CTroads (Connecticut)",
    "ctroads.org",
    "Connecticut DOT, CTroads"
);
static NEW_ENGLAND: Site = site!(
    "newengland",
    "New England 511",
    "newengland511.org",
    "New England 511 (Maine, New Hampshire, Vermont)"
);
static ALASKA: Site = site!(
    "alaska",
    "Alaska 511",
    "511.alaska.gov",
    "Alaska DOT&PF, 511"
);
static MANITOBA: Site = site!(
    "manitoba",
    "Manitoba 511",
    "www.manitoba511.ca",
    "Manitoba Transportation and Infrastructure, Manitoba 511"
);
static SASKATCHEWAN: Site = site!(
    "saskatchewan",
    "Saskatchewan Highway Hotline",
    "hotline.gov.sk.ca",
    "Government of Saskatchewan, Highway Hotline"
);
static NOVA_SCOTIA: Site = site!(
    "novascotia",
    "511 Nova Scotia",
    "511.novascotia.ca",
    "Nova Scotia Public Works, 511"
);
static SOUTH_AFRICA: Site = site!(
    "southafrica",
    "SANRAL i-TRAFFIC (South Africa)",
    "www.i-traffic.co.za",
    "SANRAL, i-TRAFFIC"
);
static NORTH_CAROLINA: Site = site!(
    "northcarolina",
    "DriveNC (North Carolina)",
    "www.drivenc.gov",
    "North Carolina DOT, DriveNC"
);

impl Ibi511 {
    pub const ALL: [Self; 22] = [
        Self::Ontario,
        Self::Alberta,
        Self::Yukon,
        Self::NewBrunswick,
        Self::Newfoundland,
        Self::Georgia,
        Self::Arizona,
        Self::Nevada,
        Self::Utah,
        Self::Wisconsin,
        Self::Idaho,
        Self::Louisiana,
        Self::Pennsylvania,
        Self::Florida,
        Self::Connecticut,
        Self::NewEngland,
        Self::Alaska,
        Self::Manitoba,
        Self::Saskatchewan,
        Self::NovaScotia,
        Self::SouthAfrica,
        Self::NorthCarolina,
    ];

    pub fn site(self) -> &'static Site {
        match self {
            Self::Ontario => &ONTARIO,
            Self::Alberta => &ALBERTA,
            Self::Yukon => &YUKON,
            Self::NewBrunswick => &NEW_BRUNSWICK,
            Self::Newfoundland => &NEWFOUNDLAND,
            Self::Georgia => &GEORGIA,
            Self::Arizona => &ARIZONA,
            Self::Nevada => &NEVADA,
            Self::Utah => &UTAH,
            Self::Wisconsin => &WISCONSIN,
            Self::Idaho => &IDAHO,
            Self::Louisiana => &LOUISIANA,
            Self::Pennsylvania => &PENNSYLVANIA,
            Self::Florida => &FLORIDA,
            Self::Connecticut => &CONNECTICUT,
            Self::NewEngland => &NEW_ENGLAND,
            Self::Alaska => &ALASKA,
            Self::Manitoba => &MANITOBA,
            Self::Saskatchewan => &SASKATCHEWAN,
            Self::NovaScotia => &NOVA_SCOTIA,
            Self::SouthAfrica => &SOUTH_AFRICA,
            Self::NorthCarolina => &NORTH_CAROLINA,
        }
    }
}

/// A site's camera list: `[{Id, Roadway, Location, Latitude, Longitude, Views: [{Id,
/// Url, Status, Description}]}]`; only enabled views' pictures.
pub(super) fn cameras(site: Ibi511, json: &Value) -> Vec<Webcam> {
    let cameras = json.as_array().into_iter().flatten();
    cameras
        .filter_map(|cam| {
            let views: Vec<String> = cam["Views"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|view| view["Status"].as_str().is_none_or(|s| s == "Enabled"))
                .filter_map(|view| view["Url"].as_str().map(str::to_owned))
                .collect();
            let name = cam["Location"]
                .as_str()
                .or_else(|| cam["Roadway"].as_str())
                .unwrap_or_default();
            camera(
                WebcamSource::Ibi(site),
                Fields {
                    id: text_or_number(&cam["Id"])?,
                    name: name.to_owned(),
                    at: place(number(&cam["Latitude"]), number(&cam["Longitude"]))?,
                    heading_deg: None,
                    fov_deg: None,
                    views,
                    page: None,
                    interval_secs: None,
                    stream: None,
                },
            )
        })
        .collect()
}
