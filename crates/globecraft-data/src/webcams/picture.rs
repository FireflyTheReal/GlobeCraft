//! A picked camera's picture: its current one, a sharper one for the large view, or
//! one from its archive, fetched in the background from its service's image hosts.
use super::{Webcam, WebcamSource, allowed_picture};
use crate::street_photos::Picture;
use std::sync::Arc;

/// The largest picture: a Panomax panorama at its sharpest size is about 5 MB.
const MAX_PICTURE_BYTES: u64 = 24 * 1024 * 1024;
/// A picture is scaled down to at most this many pixels on its longer side: room for
/// a panorama strip (Panomax 7889 × 800) within one GPU texture's usual limit.
const MAX_SIDE: u32 = 8192;
/// A sharper picture may be up to twice that; the large view splits it into textures.
const MAX_SHARPER_SIDE: u32 = 16_384;
/// The smallest picture made when halving one for showing it smaller (pixels on its
/// longer side).
const MIN_LEVEL_SIDE: u32 = 256;
/// The largest answer naming a river camera's newest pictures.
const MAX_LISTING_BYTES: u64 = 1024 * 1024;
/// Where USGS names a river camera's pictures, newest first.
const RIVER_LISTING: &str = "https://api.waterdata.usgs.gov/nims/v0/listFiles";

/// Which picture of a camera.
#[derive(Clone, Debug, PartialEq)]
pub enum PictureAsk {
    /// The current picture of a view.
    Current(usize),
    /// The current picture of a view at the sharpest size its service offers.
    Sharper(usize),
    /// A picture from its archive (an address from [`super::WebcamArchive`]).
    Past(Arc<str>),
}

/// A camera's picture at its size and halved again and again: the GPU cannot shrink
/// a picture well by itself (it would skip pixels and shimmer), so one this many
/// times smaller is drawn when it is shown that much smaller.
pub struct WebcamPicture {
    /// The picture first, each next one half as wide and tall.
    pub levels: Vec<Picture>,
}

/// A picked camera's picture, fetched in the background (by default: none coming).
#[derive(Default)]
pub struct WebcamPick {
    arrived: Arc<std::sync::Mutex<Arrived>>,
}

type Arrived = Option<Result<WebcamPicture, crate::Error>>;

impl WebcamPick {
    /// Starts fetching `ask` of `camera`; `repaint` is called when it is done, either
    /// way.
    pub fn start(
        runtime: &crate::runtime::ServiceRuntime,
        camera: &Webcam,
        ask: PictureAsk,
        repaint: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let arrived: Arc<std::sync::Mutex<Arrived>> = Arc::default();
        let slot = Arc::clone(&arrived);
        let camera = camera.clone();
        runtime.spawn(async move {
            let result = fetch(&camera, ask).await;
            if let Err(error) = &result {
                crate::log_line!("A webcam picture did not load: {error}");
            }
            if let Ok(mut slot) = slot.lock() {
                *slot = Some(result);
            }
            repaint();
        });
        Self { arrived }
    }

    /// The picture once it has arrived, handed over once.
    pub fn take(&self) -> Option<Result<WebcamPicture, crate::Error>> {
        self.arrived.lock().ok()?.take()
    }
}

async fn fetch(camera: &Webcam, ask: PictureAsk) -> Result<WebcamPicture, crate::Error> {
    let view = |index: usize| {
        camera
            .views
            .get(index)
            .cloned()
            .ok_or_else(|| crate::Error::msg("the camera has no such view"))
    };
    let (address, max_side): (String, u32) = match ask {
        PictureAsk::Current(index) => (current(camera, &view(index)?).await?, MAX_SIDE),
        PictureAsk::Sharper(index) => {
            let current = current(camera, &view(index)?).await?;
            (sharper(camera.source, &current), MAX_SHARPER_SIDE)
        }
        PictureAsk::Past(address) => (address.to_string(), MAX_SIDE),
    };
    // A camera with only a live stream: a still from it.
    if camera.stream.as_deref() == Some(address.as_str()) || address.contains(".m3u8") {
        let still = super::video::still(&address, camera.source.stream_hosts()).await?;
        return crate::cpu::run(crate::cpu::Service::Files, move || {
            Ok(levels(
                image::RgbaImage::from_raw(still.width, still.height, still.rgba)
                    .ok_or_else(|| crate::Error::msg("a video picture of the wrong size"))?,
            ))
        })
        .await;
    }
    if !allowed_picture(camera.source, &address) {
        return Err(crate::Error::msg(format!(
            "a {} picture outside its image hosts was refused",
            camera.source.name()
        )));
    }
    let camera_source = camera.source;
    let client = crate::http::client(crate::http::Policy::Webcams)?;
    let bytes = crate::http::body(client.get(&address), MAX_PICTURE_BYTES).await?;
    crate::cpu::run(crate::cpu::Service::Files, move || {
        // TxDOT answers its snapshot as base64 inside JSON.
        let bytes = if camera_source == WebcamSource::TxDot {
            let json: serde_json::Value = serde_json::from_slice(&bytes)?;
            super::texas::snapshot(&json)
                .ok_or_else(|| crate::Error::msg("TxDOT's answer has no snapshot"))?
        } else {
            bytes
        };
        picture(&bytes, max_side)
    })
    .await
}

/// A view's current picture: its address, except for a river camera, whose newest
/// picture's name is asked for first.
async fn current(camera: &Webcam, view: &str) -> Result<String, crate::Error> {
    if camera.source == WebcamSource::Roundshot {
        let client = crate::http::client(crate::http::Policy::Webcams)?;
        let bytes =
            crate::http::body(client.get(view), super::roundshot::MAX_STRUCTURE_BYTES).await?;
        let structure: serde_json::Value = serde_json::from_slice(&bytes)?;
        return super::roundshot::newest(&structure, super::roundshot::SHOWN_SIZE)
            .ok_or_else(|| crate::Error::msg("the Roundshot camera names no panorama"));
    }
    if camera.source == WebcamSource::Singapore {
        // Each picture has an address of its own: the newest one, asked for again.
        let client = crate::http::client(crate::http::Policy::Webcams)?;
        let bytes = crate::http::body(client.get(camera.source.list()), MAX_LISTING_BYTES).await?;
        let json: serde_json::Value = serde_json::from_slice(&bytes)?;
        return Ok(super::asia_pacific::singapore_newest(&json, &camera.id)
            .unwrap_or_else(|| view.to_owned()));
    }
    match camera.source {
        // The picture on its page (Vancouver's), or the newest one its page lists (JMA's).
        // A Vancouver camera whose page did not answer when its list was read.
        WebcamSource::Vancouver if !view.ends_with(".htm") => return Ok(view.to_owned()),
        WebcamSource::OnTheSnow => {
            let key = camera
                .source
                .key()
                .and_then(crate::keys::get)
                .ok_or_else(|| crate::Error::msg("OnTheSnow needs a key"))?;
            return super::onthesnow::newest(&camera.id, &key).await;
        }
        // The name of its current picture, asked for each time.
        WebcamSource::Usap => {
            let client = crate::http::client(crate::http::Policy::Webcams)?;
            let bytes = crate::http::body(client.get(view), MAX_LISTING_BYTES).await?;
            return super::polar::usap_picture(&String::from_utf8_lossy(&bytes));
        }
        // The newest picture its station's page names.
        WebcamSource::Aad => {
            let client = crate::http::client(crate::http::Policy::Webcams)?;
            let bytes = crate::http::body(client.get(view), MAX_LISTING_BYTES).await?;
            return super::polar::aad_picture(&String::from_utf8_lossy(&bytes))
                .ok_or_else(|| crate::Error::msg("an AAD station page named no picture"));
        }
        WebcamSource::Vancouver | WebcamSource::JmaVolcano => {
            let client = crate::http::client(crate::http::Policy::Webcams)?;
            let bytes = crate::http::body(client.get(view), MAX_LISTING_BYTES).await?;
            let html = String::from_utf8_lossy(&bytes);
            let newest = if camera.source == WebcamSource::Vancouver {
                super::americas_more::vancouver_picture(view, &html)
            } else {
                super::science::jma_newest(&html)
            };
            return newest.ok_or_else(|| {
                crate::Error::msg(format!("a {} page named no picture", camera.source.name()))
            });
        }
        // The user's certificate, kept out of the camera list.
        WebcamSource::Ottawa => {
            let certificate = camera
                .source
                .key()
                .and_then(crate::keys::get)
                .ok_or_else(|| crate::Error::msg("City of Ottawa needs a certificate"))?;
            return super::americas_more::ottawa_picture(view, &certificate)
                .ok_or_else(|| crate::Error::msg("an Ottawa camera address did not parse"));
        }
        WebcamSource::UsgsRivers => {}
        _ => return Ok(view.to_owned()),
    }
    let names = river_pictures(&camera.id, 1).await?;
    let name = names
        .first()
        .ok_or_else(|| crate::Error::msg("the river camera has no picture"))?;
    Ok(format!("{view}{name}"))
}

/// A river camera's newest `count` picture names, newest first.
pub(super) async fn river_pictures(id: &str, count: usize) -> Result<Vec<String>, crate::Error> {
    let client = crate::http::client(crate::http::Policy::Webcams)?;
    let request = client
        .get(RIVER_LISTING)
        .query(&[("camId", id.to_owned()), ("limit", count.to_string())]);
    let bytes = crate::http::body(request, MAX_LISTING_BYTES).await?;
    let names: Vec<String> = serde_json::from_slice(&bytes)?;
    // Only a plain file name can be put after the camera's directory.
    Ok(names
        .into_iter()
        .filter(|name| {
            name.ends_with(".jpg") && !name.contains(['/', '\\', '?', '#']) && !name.contains("..")
        })
        .collect())
}

/// The sharpest size of a current picture its service offers.
pub(super) fn sharper(source: WebcamSource, current: &str) -> String {
    let swap = |from: &str, to: &str| {
        current
            .strip_suffix(from)
            .map_or_else(|| current.to_owned(), |base| format!("{base}{to}"))
    };
    match source {
        // 10650 × 1080 for a typical camera (`full`, 20195 wide, would not fit).
        WebcamSource::Panomax => swap("recent_default.jpg", "recent_hd.jpg"),
        WebcamSource::FotoWebcam => swap("/1200.jpg", "/1920.jpg"),
        WebcamSource::Roundshot => super::roundshot::sharper(current),
        _ => current.to_owned(),
    }
}

/// A JPEG (or PNG, WebP) as RGBA pixels, scaled down to `max_side`, and its halvings
/// down to `MIN_LEVEL_SIDE`.
pub(super) fn picture(bytes: &[u8], max_side: u32) -> Result<WebcamPicture, crate::Error> {
    let mut image = crate::bounded::image(bytes, crate::bounded::ImageLimit::WORLD)?;
    if image.width().max(image.height()) > max_side {
        image = image.resize(max_side, max_side, image::imageops::FilterType::Triangle);
    }
    Ok(levels(image.to_rgba8()))
}

/// A picture and its halvings down to `MIN_LEVEL_SIDE`.
fn levels(mut level: image::RgbaImage) -> WebcamPicture {
    let mut levels = Vec::new();
    loop {
        let (width, height) = level.dimensions();
        let next = (width.max(height) / 2 >= MIN_LEVEL_SIDE).then(|| {
            // A triangle filter at half size averages each 2 × 2 block's neighbourhood.
            image::imageops::resize(
                &level,
                (width / 2).max(1),
                (height / 2).max(1),
                image::imageops::FilterType::Triangle,
            )
        });
        levels.push(Picture {
            width,
            height,
            rgba: level.into_raw(),
        });
        match next {
            Some(smaller) => level = smaller,
            None => break,
        }
    }
    WebcamPicture { levels }
}
