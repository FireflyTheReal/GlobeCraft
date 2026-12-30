//! A street-level photo sharper than its 2,048-pixel picture: in pieces, and only the
//! ones asked for. Panoramax cuts its 360° photos into pieces itself; a photo that
//! comes whole is cut here once it has arrived.
use super::Picture;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

/// A piece's column and row, from the photo's top left.
pub type Piece = (u32, u32);

/// Pieces across and down a photo, all of one size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    pub columns: u32,
    pub rows: u32,
}

/// Where the sharp photo is had.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sharp {
    /// In pieces: the address with `{TileCol}` and `{TileRow}`.
    Pieces { address: String, grid: Grid },
    /// As one picture.
    Whole { address: String },
    /// As a file on this computer.
    File { path: std::path::PathBuf },
}

/// More pieces than this either way is no photo (16 × 8 are the most seen).
const MAX_GRID_SIDE: u32 = 64;
/// Requests at a time for one photo.
const MAX_REQUESTS: usize = 6;
/// A piece that failed is asked for once more.
const MAX_TRIES: u8 = 2;
const MAX_PIECE_BYTES: u64 = 4 * 1024 * 1024;
const MAX_WHOLE_BYTES: u64 = 48 * 1024 * 1024;
/// A whole photo is kept at most this wide, cut into pieces about this large (pixels).
const MAX_WHOLE_SIDE: u32 = 8192;
const CUT_SIDE: u32 = 1024;

impl Sharp {
    /// The pieces a STAC item offers (`asset_templates`, `tiles:tile_matrix_sets`; the
    /// matrix is over the picture itself, its pieces can have fractions of a pixel).
    pub(super) fn from_stac(feature: &serde_json::Value) -> Option<Self> {
        let address = feature
            .get("asset_templates")?
            .get("tiles")?
            .get("href")?
            .as_str()?;
        let matrix = feature
            .get("properties")?
            .get("tiles:tile_matrix_sets")?
            .get("geovisio")?
            .get("tileMatrix")?
            .get(0)?;
        let side = |name: &str| {
            matrix
                .get(name)?
                .as_u64()
                .and_then(|side| u32::try_from(side).ok())
                .filter(|side| (1..=MAX_GRID_SIDE).contains(side))
        };
        let grid = Grid {
            columns: side("matrixWidth")?,
            rows: side("matrixHeight")?,
        };
        let usable = address.starts_with("https://")
            && address.contains("{TileCol}")
            && address.contains("{TileRow}");
        usable.then(|| Self::Pieces {
            address: address.to_owned(),
            grid,
        })
    }
}

/// What has been asked for and what has come.
#[derive(Default)]
struct State {
    grid: Option<Grid>,
    /// Tries so far of each piece asked for.
    tries: BTreeMap<Piece, u8>,
    under_way: usize,
    arrived: Vec<(Piece, Picture)>,
    /// A whole photo's pieces, kept to hand over when asked for.
    cut: BTreeMap<Piece, Picture>,
}

/// The sharp pieces of one photo, fetched in the background as they are wanted.
pub struct SharpPhoto {
    sharp: Sharp,
    state: Arc<Mutex<State>>,
}

impl SharpPhoto {
    pub fn new(sharp: Sharp) -> Self {
        let grid = match &sharp {
            Sharp::Pieces { grid, .. } => Some(*grid),
            Sharp::Whole { .. } | Sharp::File { .. } => None,
        };
        Self {
            sharp,
            state: Arc::new(Mutex::new(State {
                grid,
                ..State::default()
            })),
        }
    }

    /// Whether the photo comes as one large download.
    pub fn whole(&self) -> bool {
        !matches!(self.sharp, Sharp::Pieces { .. })
    }

    /// The pieces' grid; `None` until a whole photo has arrived.
    pub fn grid(&self) -> Option<Grid> {
        self.state.lock().ok()?.grid
    }

    /// Starts fetching a whole photo, once.
    pub fn fetch_whole(
        &self,
        runtime: &crate::runtime::ServiceRuntime,
        repaint: impl Fn() + Send + 'static,
    ) {
        if !self.whole() {
            return;
        }
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        // The one try is noted under the first piece.
        if state.tries.insert((0, 0), 1).is_some() {
            return;
        }
        drop(state);
        let (sharp, slot) = (self.sharp.clone(), Arc::clone(&self.state));
        runtime.spawn(async move {
            match whole(sharp).await {
                Ok((grid, cut)) => {
                    if let Ok(mut state) = slot.lock() {
                        state.grid = Some(grid);
                        state.cut = cut;
                        state.tries.clear();
                    }
                    repaint();
                }
                Err(error) => {
                    crate::log_line!("A sharp street-level photo did not load: {error}");
                }
            }
        });
    }

    /// Fetches `wanted` (the most wanted first), as far as they are not here or on
    /// their way.
    pub fn want(
        &self,
        runtime: &crate::runtime::ServiceRuntime,
        wanted: &[Piece],
        repaint: impl Fn() + Clone + Send + 'static,
    ) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        for &piece in wanted {
            if state.tries.contains_key(&piece) && !state.may_try_again(piece) {
                continue;
            }
            match &self.sharp {
                Sharp::Whole { .. } | Sharp::File { .. } => {
                    if let Some(picture) = state.cut.get(&piece).cloned() {
                        state.tries.insert(piece, MAX_TRIES);
                        state.arrived.push((piece, picture));
                    }
                }
                Sharp::Pieces { address, .. } => {
                    if state.under_way >= MAX_REQUESTS {
                        return;
                    }
                    state.under_way += 1;
                    *state.tries.entry(piece).or_default() += 1;
                    let address = address
                        .replace("{TileCol}", &piece.0.to_string())
                        .replace("{TileRow}", &piece.1.to_string());
                    let (slot, repaint) = (Arc::clone(&self.state), repaint.clone());
                    runtime.spawn(async move {
                        let result = one(&address).await;
                        if let Ok(mut state) = slot.lock() {
                            state.under_way -= 1;
                            match result {
                                Ok(picture) => {
                                    state.tries.insert(piece, MAX_TRIES);
                                    state.arrived.push((piece, picture));
                                }
                                Err(error) => {
                                    state.failed(piece);
                                    crate::log_line!("A piece of a photo did not load: {error}");
                                }
                            }
                        }
                        // Also after a failure: the next piece can start.
                        repaint();
                    });
                }
            }
        }
    }

    /// The pieces that have arrived, handed over once.
    pub fn take(&self) -> Vec<(Piece, Picture)> {
        self.state
            .lock()
            .map(|mut state| std::mem::take(&mut state.arrived))
            .unwrap_or_default()
    }

    /// `dropped` pieces are no longer held: they are fetched again when wanted.
    pub fn forget(&self, dropped: &BTreeSet<Piece>) {
        if let Ok(mut state) = self.state.lock() {
            state.tries.retain(|piece, _| !dropped.contains(piece));
        }
    }
}

/// Marks a piece that failed and may be asked for again.
const FAILED: u8 = 1 << 7;

impl State {
    fn failed(&mut self, piece: Piece) {
        if let Some(tries) = self.tries.get_mut(&piece) {
            *tries |= FAILED;
        }
    }

    /// Whether `piece` failed with a try left; it is under way again then.
    fn may_try_again(&mut self, piece: Piece) -> bool {
        let Some(tries) = self.tries.get_mut(&piece) else {
            return false;
        };
        let again = *tries & FAILED != 0 && *tries & !FAILED < MAX_TRIES;
        if again {
            *tries &= !FAILED;
        }
        again
    }
}

async fn one(address: &str) -> Result<Picture, crate::Error> {
    let client = crate::http::client(crate::http::Policy::StreetPhotos)?;
    let bytes = crate::http::body(client.get(address), MAX_PIECE_BYTES).await?;
    crate::cpu::run(crate::cpu::Service::Files, move || {
        let image = crate::bounded::image(&bytes, crate::bounded::ImageLimit::TILE)?;
        Ok(Picture::from(image.to_rgba8()))
    })
    .await
}

async fn whole(sharp: Sharp) -> Result<(Grid, BTreeMap<Piece, Picture>), crate::Error> {
    let bytes = match sharp {
        Sharp::Whole { address } => {
            let client = crate::http::client(crate::http::Policy::StreetPhotos)?;
            crate::http::body(client.get(address), MAX_WHOLE_BYTES).await?
        }
        Sharp::File { path } => tokio::task::spawn_blocking(move || std::fs::read(path)).await??,
        Sharp::Pieces { .. } => return Err(crate::Error::msg("this photo comes in pieces")),
    };
    crate::cpu::run(crate::cpu::Service::Files, move || {
        let image = crate::bounded::image(&bytes, crate::bounded::ImageLimit::WORLD)?;
        drop(bytes);
        Ok(cut(super::within(image, MAX_WHOLE_SIDE).to_rgba8()))
    })
    .await
}

/// The pieces of a photo that `wanted` picks from its grid, for a picture to save: all at
/// once, and without those that do not come.
pub async fn gather(
    sharp: Sharp,
    wanted: impl FnOnce(Grid) -> Vec<Piece>,
) -> Result<(Grid, Vec<(Piece, Picture)>), crate::Error> {
    use futures_util::StreamExt;
    let Sharp::Pieces { address, grid } = sharp else {
        let (grid, mut cut) = whole(sharp).await?;
        let pieces = wanted(grid).into_iter();
        return Ok((
            grid,
            pieces
                .filter_map(|piece| Some((piece, cut.remove(&piece)?)))
                .collect(),
        ));
    };
    let pieces = wanted(grid).into_iter().map(|piece| {
        let address = address
            .replace("{TileCol}", &piece.0.to_string())
            .replace("{TileRow}", &piece.1.to_string());
        async move {
            let picture = match one(&address).await {
                Ok(picture) => picture,
                Err(_) => one(&address).await.ok()?,
            };
            Some((piece, picture))
        }
    });
    let pieces = futures_util::stream::iter(pieces)
        .buffer_unordered(MAX_REQUESTS)
        .filter_map(std::future::ready)
        .collect()
        .await;
    Ok((grid, pieces))
}

/// `image` in pieces of about [`CUT_SIDE`], each an equal share to the pixel.
fn cut(image: image::RgbaImage) -> (Grid, BTreeMap<Piece, Picture>) {
    let (width, height) = image.dimensions();
    let grid = Grid {
        columns: width.div_ceil(CUT_SIDE).max(1),
        rows: height.div_ceil(CUT_SIDE).max(1),
    };
    let edge = |index: u32, count: u32, side: u32| {
        (f64::from(index) * f64::from(side) / f64::from(count)).round() as u32
    };
    let mut pieces = BTreeMap::new();
    for row in 0..grid.rows {
        for column in 0..grid.columns {
            let (left, right) = (
                edge(column, grid.columns, width),
                edge(column + 1, grid.columns, width),
            );
            let (top, bottom) = (
                edge(row, grid.rows, height),
                edge(row + 1, grid.rows, height),
            );
            let piece = image::imageops::crop_imm(&image, left, top, right - left, bottom - top);
            pieces.insert((column, row), Picture::from(piece.to_image()));
        }
    }
    (grid, pieces)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stac_item_tells_its_pieces() {
        let item = |address: &str, columns: u32| {
            serde_json::json!({
                "asset_templates": {"tiles": {"href": address}},
                "properties": {"tiles:tile_matrix_sets": {"geovisio": {"tileMatrix": [
                    {"tileWidth": 687.5, "tileHeight": 687.5, "matrixWidth": columns, "matrixHeight": 8}
                ]}}}
            })
        };
        let address = "https://panoramax.example/tiles/{TileCol}_{TileRow}.jpg";
        assert_eq!(
            Sharp::from_stac(&item(address, 16)),
            Some(Sharp::Pieces {
                address: address.into(),
                grid: Grid {
                    columns: 16,
                    rows: 8
                }
            })
        );
        assert_eq!(Sharp::from_stac(&item(address, 0)), None);
        assert_eq!(Sharp::from_stac(&item(address, 5_000)), None);
        assert_eq!(
            Sharp::from_stac(&item("file:///{TileCol}{TileRow}", 8)),
            None
        );
        assert_eq!(
            Sharp::from_stac(&item("https://example.com/a.jpg", 8)),
            None
        );
        assert_eq!(Sharp::from_stac(&serde_json::json!({})), None);
    }

    #[test]
    fn a_whole_photo_is_cut_without_losing_a_pixel() {
        let image = image::RgbaImage::from_fn(2_500, 1_100, |x, y| {
            image::Rgba([(x % 251) as u8, (y % 241) as u8, 0, 255])
        });
        let (grid, pieces) = cut(image.clone());
        assert_eq!((grid.columns, grid.rows), (3, 2));
        let across: u32 = (0..3).map(|column| pieces[&(column, 0)].width).sum();
        let down: u32 = (0..2).map(|row| pieces[&(0, row)].height).sum();
        assert_eq!((across, down), (2_500, 1_100));
        let last = &pieces[&(2, 1)];
        assert_eq!(
            last.rgba[last.rgba.len() - 4..],
            image.get_pixel(2_499, 1_099).0
        );
    }

    #[test]
    fn a_failed_piece_gets_one_more_try() {
        let mut state = State::default();
        state.tries.insert((1, 1), 1);
        assert!(!state.may_try_again((1, 1)), "still under way");
        state.failed((1, 1));
        assert!(state.may_try_again((1, 1)));
        *state.tries.get_mut(&(1, 1)).unwrap() += 1;
        state.failed((1, 1));
        assert!(!state.may_try_again((1, 1)));
    }
}
