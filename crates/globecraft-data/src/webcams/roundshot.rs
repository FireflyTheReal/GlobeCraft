//! Roundshot (Seitz Phototechnik) 360° livecams. Roundshot publishes no list of its
//! cameras: each camera's `settings.json` lists its operator's other cameras and some
//! nearby ones, with their place, view width and where north lies in the panorama.
//! Starting from known cameras ([`SEEDS`]) and following those lists finds about
//! 1,100 cameras (5 Dec 2026, about 660 pages). The crawl runs only with the service
//! turned on (it is off by default: Roundshot's terms route its pictures to others
//! through sharing partners such as Windy) and is kept on disk for a week.
//! A camera's newest pictures are named in its `structure.json`.
use super::archive::Frame;
use super::decode::{Fields, camera, place};
use super::{Webcam, WebcamSource};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Duration;

/// Cameras the crawl starts from (host and path, under `https://`).
const SEEDS: &[&str] = &[
    "airolo.roundshot.com/sassodellaboggia",
    "albinen.roundshot.com",
    "andermatt-sedrun-disentis.roundshot.com/cuolmdavi",
    "andermatt-sedrun-disentis.roundshot.com/gemsstock",
    "andermatt.roundshot.com/baezberg",
    "anzere.roundshot.com/village",
    "ascona.roundshot.com",
    "aspen.roundshot.com/buttermilk",
    "bantiger.roundshot.com",
    "baqueira.roundshot.com/bosque",
    "belalp.roundshot.com/hohbiel",
    "bern.roundshot.com/gurten-tv",
    "bernairport.roundshot.com",
    "braunwald.roundshot.com/z_grotzenbuel",
    "chaeserrugg.roundshot.com",
    "champery.roundshot.com",
    "courchevel.roundshot.com/signal",
    "davos.roundshot.com/jatzhutte",
    "ebenalp.roundshot.com",
    "engadin.roundshot.com/tarasp",
    "epfl.roundshot.com",
    "fiesch.roundshot.com",
    "flumserberg.roundshot.com/leist",
    "glacier3000.roundshot.com",
    "grindelwald.roundshot.com/mittellegihuette",
    "jacksonhole.roundshot.com/rendezvous-lodge",
    "jungfrau.roundshot.com/interlaken-harderkulm",
    "juratourisme.roundshot.com/saignelegier",
    "klewenalp.roundshot.com",
    "kronberg.roundshot.com/gipfel",
    "laax.roundshot.com/talstation",
    "laplagne.roundshot.com/montalbert",
    "lenk.roundshot.com/leiterli",
    "lenzerheide.roundshot.com/alpstaetz",
    "leukerbad.roundshot.com/thermalbad",
    "leysin.roundshot.com/tobogganing-park",
    "locarno.roundshot.com",
    "lugano.roundshot.com",
    "lustdorf.roundshot.com",
    "malbun.roundshot.com/sareis",
    "meteoschweiz.roundshot.com/saentis-old",
    "meteoswiss.roundshot.com/geneve-cointrin",
    "monte-tamaro.roundshot.com",
    "morgins.roundshot.com",
    "mtbuller.roundshot.com/pendergast-hut",
    "mthotham.roundshot.com",
    "nendaz.roundshot.com/greppon-blanc",
    "obergoms.roundshot.com/ulrichen",
    "pilatus.roundshot.com",
    "pizol.roundshot.com/sac-bergstation",
    "portesdusoleil.roundshot.com",
    "queenstown.roundshot.com",
    "rheinfall.roundshot.com/schaffhausen",
    "rigi.roundshot.com",
    "saentis.roundshot.com",
    "sattel.roundshot.com",
    "savognin.roundshot.com",
    "schaffhausen.roundshot.com",
    "schilthorn.roundshot.com/birg",
    "serrechevalier.roundshot.com/ratier",
    "stoos.roundshot.com",
    "thyon.roundshot.com/trabanta",
    "tignes.roundshot.com/lac",
    "tissot.roundshot.com",
    "titlis.roundshot.com/titlis",
    "torrent.roundshot.com",
    "tvgd.roundshot.com/meilleret",
    "uetliberg.roundshot.com",
    "valdisere.roundshot.com",
    "valleedutrient.roundshot.com/telemarecottes",
    "verbier.roundshot.com/savoleyres",
    "veysonnaz.roundshot.com/sommet-piste-ours",
    "wildhaus.roundshot.com/oberdorf",
    "zermatt.roundshot.com/glacierparadise",
    "zuerichtourismus.roundshot.com/stadthaus",
];
/// The most camera pages one crawl reads.
const MAX_PAGES: usize = 1200;
/// Pages read at once.
const PARALLEL_PAGES: usize = 4;
/// The largest camera page (they are about 45 KB).
const MAX_PAGE_BYTES: u64 = 1024 * 1024;
/// A crawl kept on disk is used for this long.
const KEEP_CRAWL: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// The crawl kept on disk, in its own format ([`Kept`]).
const KEPT_FILE: &str = "webcams_roundshot.json";
/// The format of the kept crawl; a file in another one is crawled again.
const KEPT_VERSION: u32 = 1;
/// The panorama size shown in the card, and the sharper one of the large view
/// (`half` is 5657 × 1024 for a typical camera, `full` 11313 × 2048).
pub(super) const SHOWN_SIZE: &str = "half";
pub(super) const SHARPER_SIZE: &str = "full";
/// Its picture sizes, smallest first, for a camera without the one asked for.
const SIZES: [&str; 4] = ["quarter", "half", "full", "full2"];
/// The largest `structure.json` (the newest are about 280 KB).
pub(super) const MAX_STRUCTURE_BYTES: u64 = 4 * 1024 * 1024;
/// How panorama times are labelled.
const DATE_CLOCK_UTC: &str = "%Y-%m-%d %H:%M UTC";

/// One camera as a page lists it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Entry {
    id: u64,
    /// Its page, without a trailing slash.
    url: String,
    name: String,
    lat: f64,
    lon: f64,
    /// How wide it sees (degrees).
    angle: f64,
    /// Where north lies in its panorama, in degrees from the left edge.
    north: f64,
}

#[derive(Serialize, Deserialize)]
struct Kept {
    version: u32,
    /// When it was crawled (Unix seconds).
    at: f64,
    entries: Vec<Entry>,
}

/// The cameras: the crawl kept on disk while it is fresh, else a new crawl (kept for
/// next time), else an older kept one.
pub(super) async fn cameras() -> Result<Vec<Webcam>, crate::Error> {
    let path = crate::paths::cache_dir().join(KEPT_FILE);
    let kept: Option<Kept> = tokio::fs::read(&path)
        .await
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .filter(|kept: &Kept| kept.version == KEPT_VERSION);
    let now = globecraft_core::math::now_unix();
    if let Some(kept) = &kept
        && now - kept.at < KEEP_CRAWL.as_secs_f64()
    {
        return Ok(webcams(&kept.entries));
    }
    match crawl().await {
        Ok(entries) => {
            let cameras = webcams(&entries);
            let bytes = serde_json::to_vec(&Kept {
                version: KEPT_VERSION,
                at: now,
                entries,
            })?;
            let written = tokio::task::spawn_blocking(move || {
                crate::paths::write_atomic(&path, &bytes, false)
            })
            .await;
            if let Ok(Err(error)) = written {
                crate::log_line!("Could not keep the Roundshot camera list: {error}");
            }
            Ok(cameras)
        }
        Err(error) => match kept {
            Some(kept) => {
                crate::log_line!("Roundshot's cameras were not crawled again: {error}");
                Ok(webcams(&kept.entries))
            }
            None => Err(error),
        },
    }
}

/// Reads the seeds' pages, then the pages they list, and so on.
async fn crawl() -> Result<Vec<Entry>, crate::Error> {
    let client = crate::http::client(crate::http::Policy::Webcams)?;
    let mut queue: VecDeque<String> = SEEDS.iter().map(|seed| format!("https://{seed}")).collect();
    let mut read: HashSet<String> = HashSet::new();
    let mut found: HashMap<u64, Entry> = HashMap::new();
    let mut pages = tokio::task::JoinSet::new();
    let mut failures = 0;
    loop {
        while pages.len() < PARALLEL_PAGES && read.len() < MAX_PAGES {
            let Some(url) = queue.pop_front() else {
                break;
            };
            if !read.insert(url.clone()) {
                continue;
            }
            let request = client.get(format!("{url}/settings.json"));
            pages.spawn(async move { crate::http::body(request, MAX_PAGE_BYTES).await });
        }
        let Some(page) = pages.join_next().await else {
            break;
        };
        let Ok(Ok(bytes)) = page else {
            failures += 1;
            continue;
        };
        let Ok(json) = serde_json::from_slice::<Value>(&bytes) else {
            failures += 1;
            continue;
        };
        for entry in page_entries(&json) {
            if !read.contains(&entry.url) {
                queue.push_back(entry.url.clone());
            }
            found.entry(entry.id).or_insert(entry);
        }
    }
    if found.is_empty() {
        return Err(crate::Error::msg(format!(
            "no Roundshot camera page answered ({failures} failed)"
        )));
    }
    let mut entries: Vec<Entry> = found.into_values().collect();
    entries.sort_by_key(|entry| entry.id);
    Ok(entries)
}

/// A camera page's camera and the cameras it lists (`list`, keyed by id).
pub(super) fn page_entries(page: &Value) -> Vec<Entry> {
    let listed = page["list"]
        .as_object()
        .into_iter()
        .flat_map(|list| list.values());
    std::iter::once(page)
        .chain(listed)
        .filter_map(|camera| {
            let position = &camera["position"];
            let url = camera["url"].as_str()?.trim_end_matches('/');
            let host = url.strip_prefix("https://")?.split('/').next()?;
            if !host.ends_with(".roundshot.com") || host.contains(':') {
                return None;
            }
            let (lat, lon) = place(
                position["latitude"].as_f64(),
                position["longitude"].as_f64(),
            )?;
            Some(Entry {
                id: camera["id"].as_u64()?,
                url: url.to_owned(),
                name: camera["name"].as_str().unwrap_or_default().to_owned(),
                lat,
                lon,
                angle: position["angle"]
                    .as_f64()
                    .filter(|a| *a > 0.0 && *a <= 360.0)?,
                north: position["north"].as_f64().unwrap_or(0.0),
            })
        })
        .collect()
}

pub(super) fn webcams(entries: &[Entry]) -> Vec<Webcam> {
    entries
        .iter()
        .filter_map(|entry| {
            // North lies `north`° from the left edge, so the left edge looks
            // `-north`° and the middle half the view further.
            let heading = (entry.angle / 2.0 - entry.north).rem_euclid(360.0);
            camera(
                WebcamSource::Roundshot,
                Fields {
                    id: entry.id.to_string(),
                    name: entry.name.clone(),
                    at: (entry.lat, entry.lon),
                    heading_deg: Some(heading as f32),
                    fov_deg: Some(entry.angle as f32),
                    views: vec![format!("{}/structure.json", entry.url)],
                    page: Some(entry.url.clone()),
                    interval_secs: None,
                    stream: None,
                },
            )
        })
        .collect()
}

/// The newest panorama's address at `size` (or the nearest smaller one) in a
/// camera's `structure.json`.
pub(super) fn newest(structure: &Value, size: &str) -> Option<String> {
    picture(structure["images"].as_array()?.first()?, size)
}

fn picture(image: &Value, size: &str) -> Option<String> {
    let wanted = SIZES.iter().position(|known| *known == size)?;
    SIZES[..=wanted]
        .iter()
        .rev()
        .find_map(|size| image["structure"][size]["url_full"].as_str())
        .map(str::to_owned)
}

/// The panoramas a camera's `structure.json` names (the last day or so), oldest first.
pub(super) fn frames(structure: &Value) -> Vec<Frame> {
    let images = structure["images"].as_array().into_iter().flatten();
    let mut frames: Vec<Frame> = images
        .filter(|image| image["status"] == "finished")
        .filter_map(|image| {
            let at = chrono::DateTime::from_timestamp(image["datetime"].as_i64()?, 0)?;
            Some(Frame {
                label: at.format(DATE_CLOCK_UTC).to_string().into(),
                address: picture(image, SHOWN_SIZE)?.into(),
            })
        })
        .collect();
    frames.reverse();
    frames
}

/// The sharper size's address for a shown panorama's.
pub(super) fn sharper(shown: &str) -> String {
    let suffix = format!("_{SHOWN_SIZE}.jpg");
    shown.strip_suffix(&suffix).map_or_else(
        || shown.to_owned(),
        |base| format!("{base}_{SHARPER_SIZE}.jpg"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_page_gives_its_camera_and_the_ones_it_lists() {
        // Zermatt's Glacier Paradise page, trimmed (5 Dec 2026).
        let page = json!({
            "id": 964, "name": "Matterhorn - Glacier Paradise",
            "url": "https://zermatt.roundshot.com/glacierparadise",
            "position": {"longitude": 7.730081, "latitude": 45.938005, "altitude": 3860,
                         "angle": 360, "north": 20},
            "list": {
                "2662": {"url": "https://zermatt.roundshot.com/blauherd/", "id": 2662,
                         "position": {"longitude": 7.786053, "latitude": 46.016699,
                                      "angle": 180, "north": 35},
                         "name": "Blauherd - Zermatt Tourismus"},
                "me": {"me": true},
                "1": {"url": "https://example.com/elsewhere", "id": 1,
                      "position": {"longitude": 7, "latitude": 46, "angle": 360}}
            }
        });
        let entries = page_entries(&page);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[1].url, "https://zermatt.roundshot.com/blauherd");
        let cameras = webcams(&entries);
        let glacier = &cameras[0];
        assert_eq!((&*glacier.id, glacier.lat), ("964", 45.938005));
        assert!(glacier.panorama());
        // North 20° from the left edge: the middle looks 160°. The Matterhorn
        // (318° from there) shows at 93 % across, as it does in the panorama.
        assert_eq!(glacier.heading_deg, Some(160.0));
        assert_eq!(
            &*glacier.views[0],
            "https://zermatt.roundshot.com/glacierparadise/structure.json"
        );
        assert_eq!(cameras[1].heading_deg, Some(55.0));
    }

    #[test]
    fn the_structure_names_the_newest_and_past_panoramas() {
        let base = "https://storage4.roundshot.com/5cda/2026-12-05";
        let structure = json!({"images": [
            {"status": "finished", "datetime": 1796506800, "structure": {
                "half": {"url_full": format!("{base}/21-40-00/2026-12-05-21-40-00_half.jpg")},
                "full": {"url_full": format!("{base}/21-40-00/2026-12-05-21-40-00_full.jpg")}}},
            {"status": "finished", "datetime": 1796506200, "structure": {
                "quarter": {"url_full": format!("{base}/21-30-00/2026-12-05-21-30-00_quarter.jpg")}}},
            {"status": "processing", "datetime": 1796505600, "structure": {}}
        ]});
        let newest = newest(&structure, SHOWN_SIZE).unwrap();
        assert!(newest.ends_with("21-40-00_half.jpg"));
        assert!(sharper(&newest).ends_with("21-40-00_full.jpg"));
        let frames = frames(&structure);
        assert_eq!(frames.len(), 2);
        assert_eq!(&*frames[0].label, "2026-12-05 21:30 UTC");
        assert!(frames[0].address.ends_with("_quarter.jpg"));
    }
}
