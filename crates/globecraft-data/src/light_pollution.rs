//! How bright cities make the night sky: GlobeCraft's own map of 2024
//! (`scripts/light_pollution`), computed from the lights VIIRS saw from space and how
//! air scatters them, and measured against the night sky over 25 places. Its pictures are
//! a layer of the library; here the brightness over one place is read back from their
//! colours.
use crate::pmtiles::Archive;
use std::path::PathBuf;
use tokio::sync::OnceCell;

/// The map's archive, in the `map-data` release.
pub const ARCHIVE: &str = "https://github.com/FireflyTheReal/GlobeCraft/releases/download/map-data/globecraft-light-pollution-2024.pmtiles";
/// Its finest level, and the width of its pictures.
pub const MAX_ZOOM: u8 = 6;
pub const TILE_PX: u16 = 512;
/// The sky's own light straight up on a clear night without a moon, mcd/m².
pub const NATURAL_MCD: f64 = 0.188;

/// The colours, a value each (three bytes): the first stands for less than 1 % of
/// [`SCALE_UNIT_MCD`], then eight to a doubling.
static SCALE: &[u8] = include_bytes!("../assets/light-pollution-scale.rgb");
const SCALE_UNIT_MCD: f64 = 0.174;
const SCALE_LEAST: f64 = 0.01;
const SCALE_STEPS_PER_DOUBLING: f64 = 8.0;

/// The brightness a colour of the map stands for, mcd/m²; none for other colours.
fn value_of(colour: [u8; 3]) -> Option<f64> {
    let step = SCALE.chunks_exact(3).position(|entry| entry == colour)?;
    if step == 0 {
        return Some(0.0);
    }
    let doublings = (step - 1) as f64 / SCALE_STEPS_PER_DOUBLING;
    Some(SCALE_UNIT_MCD * SCALE_LEAST * doublings.exp2())
}

/// The sky's brightness as astronomers measure it (magnitudes a square arcsecond;
/// darker is more) for a luminance in mcd/m², and back.
pub fn magnitudes(mcd: f64) -> f64 {
    -2.5 * (mcd / 1.08e8).log10()
}
pub fn luminance(magnitudes: f64) -> f64 {
    1.08e8 * 10f64.powf(-0.4 * magnitudes)
}

/// How dark the sky of the Bortle scale's classes 1 to 8 is at least, magnitudes a square
/// arcsecond; a sky less dark is of class 9.
pub const BORTLE_DARKNESS: [f64; 8] = [21.85, 21.6, 21.3, 20.8, 19.7, 18.9, 18.3, 17.8];

/// The Bortle scale's class of a sky, 1 (the darkest) to 9 (in the middle of a city).
pub fn bortle(magnitudes: f64) -> u8 {
    let class = BORTLE_DARKNESS
        .iter()
        .position(|least| magnitudes >= *least);
    class.map_or(9, |class| class as u8 + 1)
}

/// The map's key: a colour for each class of the Bortle scale with the darkness it
/// reaches, from the brightest sky to the darkest.
pub fn key() -> Vec<([u8; 3], String)> {
    let colour = |magnitudes: f64| {
        let added = (luminance(magnitudes) - NATURAL_MCD).max(0.0);
        let mut colours = SCALE.chunks_exact(3).map(|c| [c[0], c[1], c[2]]);
        // The first at least as bright; no city is brighter than the last.
        let brighter = |colour: &[u8; 3]| value_of(*colour).is_some_and(|mcd| mcd >= added);
        colours.find(brighter).unwrap_or_default()
    };
    let mut key = vec![(colour(17.0), "Bortle 9: < 17.8 mag/arcsec²".to_owned())];
    for class in (1..=8).rev() {
        let least = BORTLE_DARKNESS[class - 1];
        // In the middle of the class; the darkest ends at the natural sky.
        let most = class
            .checked_sub(2)
            .map_or(21.95, |darker| BORTLE_DARKNESS[darker]);
        let middle = f64::midpoint(least, most);
        key.push((
            colour(middle),
            format!("Bortle {class}: ≥ {least} mag/arcsec²"),
        ));
    }
    key
}

/// The tile over a place and the pixel in it.
fn pixel(lat: f64, lon: f64) -> ((u32, u32), (u32, u32)) {
    let world = f64::from(1u32 << MAX_ZOOM) * f64::from(TILE_PX);
    let y = lat.clamp(-85.0, 85.0).to_radians().tan().asinh() / std::f64::consts::TAU;
    let at = |share: f64| (share.rem_euclid(1.0) * world).min(world - 1.0) as u32;
    let (x, y) = (at(lon / 360.0 + 0.5), at(0.5 - y));
    let side = u32::from(TILE_PX);
    ((x / side, y / side), (x % side, y % side))
}

/// How much light cities add to the sky straight up over a place on a clear night,
/// mcd/m². The tile read is kept: out in the dark there may be no network.
pub async fn over(lat: f64, lon: f64) -> Result<f64, crate::Error> {
    static OPENED: OnceCell<Archive> = OnceCell::const_new();
    let ((x, y), at) = pixel(lat, lon);
    let kept: PathBuf = crate::paths::cache_dir()
        .join("light_pollution")
        .join(format!("{MAX_ZOOM}-{x}-{y}.webp"));
    let bytes = match tokio::fs::read(&kept).await {
        Ok(bytes) => bytes,
        Err(_) => {
            let open = || Archive::open(ARCHIVE, crate::http::Policy::UserData);
            let archive = OPENED.get_or_try_init(open).await?;
            // Where the archive has no tile the sky is dark: kept as an empty file.
            let bytes = archive.tile(MAX_ZOOM, x, y).await?.unwrap_or_default();
            if let Some(folder) = kept.parent() {
                let _ = tokio::fs::create_dir_all(folder).await;
            }
            let _ = tokio::fs::write(&kept, &bytes).await;
            bytes
        }
    };
    read(&bytes, at)
}

fn read(bytes: &[u8], (x, y): (u32, u32)) -> Result<f64, crate::Error> {
    if bytes.is_empty() {
        return Ok(0.0);
    }
    let picture = crate::bounded::image(bytes, crate::bounded::ImageLimit::TILE)?.into_rgba8();
    let pixel = picture.get_pixel_checked(x, y);
    let colour = pixel.map(|pixel| [pixel[0], pixel[1], pixel[2]]);
    colour
        .and_then(value_of)
        .ok_or_else(|| crate::Error::msg("not a tile of the light pollution map"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_colour_of_the_map_is_a_value_of_its_own() {
        let values: Vec<f64> = (SCALE.chunks_exact(3))
            .map(|colour| value_of([colour[0], colour[1], colour[2]]).unwrap())
            .collect();
        assert_eq!(values.len(), 142);
        assert!(values.is_sorted_by(|a, b| a < b));
        assert_eq!(values[0], 0.0);
        // Eight steps on, twice as bright.
        assert!((values[49] / values[41] - 2.0).abs() < 1e-9);
        assert_eq!(value_of([1, 2, 3]), None);
    }

    #[test]
    fn the_key_goes_from_the_brightest_sky_to_the_darkest() {
        let key = key();
        assert_eq!(key.len(), 9);
        let values: Vec<f64> = key
            .iter()
            .map(|(colour, _)| value_of(*colour).unwrap())
            .collect();
        assert!(values.is_sorted_by(|a, b| a > b), "{values:?}");
        assert_eq!(key[8].1, "Bortle 1: ≥ 21.85 mag/arcsec²");
        // The middle of Vienna, the edge of Jena, the Alps.
        assert_eq!([17.4, 20.0, 21.9].map(bortle), [9, 5, 1]);
    }

    #[test]
    fn a_place_finds_its_pixel() {
        assert_eq!(pixel(0.0, 0.0), ((32, 32), (0, 0)));
        // Berlin on zoom 6: tile 34/20.
        assert_eq!(pixel(52.52, 13.405).0, (34, 20));
        assert_eq!(pixel(0.0, 180.0).0, (0, 32));
    }

    #[test]
    fn brightness_goes_to_magnitudes_and_back() {
        assert!((magnitudes(NATURAL_MCD) - 21.9).abs() < 0.01);
        assert!((luminance(magnitudes(3.0)) - 3.0).abs() < 1e-9);
    }
}
