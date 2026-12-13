//! Meteosat Third Generation's Lightning Imager (EUMETSAT): the flashes over Europe,
//! Africa, the Atlantic and the Middle East that GOES's mappers do not see (Julien,
//! 12 Dec 2026, instead of Blitzortung, whose rules keep apps off its servers). Its
//! "Lightning Flashes" product (`EO:EUM:DAT:0691`) comes in ten-minute files from the
//! EUMETSAT Data Store, with the user's free consumer key and secret (Settings ›
//! Keys, typed as `key:secret`); the newest are read, each once.
use super::Flash;
use std::io::Read;

const TOKEN_URL: &str = "https://api.eumetsat.int/token";
const SEARCH_URL: &str = "https://api.eumetsat.int/data/search-products/1.0.0/os?format=json&pi=EO%3AEUM%3ADAT%3A0691&si=0&c=4&sort=start,time,0";
/// The flashes kept: the product comes ten minutes at a time, ten to twenty minutes
/// after its end.
pub const WINDOW_SECS: f64 = 1_800.0;
const MAX_JSON_BYTES: u64 = 1 << 20;
/// A product's zip held about 200 KB on 2026-12-12; a storm season's can be larger.
const MAX_ZIP_BYTES: u64 = 32 << 20;
const MAX_ENTRY_BYTES: u64 = 64 << 20;
const MAX_FLASHES_PER_FILE: usize = 200_000;
/// The product's times count from 2000-01-01T00:00:00 UTC.
const EPOCH_2000_UNIX: f64 = 946_684_800.0;
/// The size the flashes are drawn by stands in for GLM's energy: radiance (mW m⁻² sr⁻¹)
/// times this, a scale that draws a common flash like a common GLM one.
const RADIANCE_TO_DRAWN_FJ: f32 = 10.0;

/// The products read and their flashes, carried from one download to the next.
#[derive(Clone, Debug, Default)]
pub(super) struct MtgFlashes {
    pub(super) flashes: Vec<Flash>,
    pub(super) products: Vec<(String, f64)>,
}

/// Reads the newest products not read before, keeping the flashes of the window.
pub(super) async fn download(
    key: String,
    previous: MtgFlashes,
) -> Result<MtgFlashes, crate::Error> {
    let client = crate::http::client(crate::http::Policy::Lightning)?;
    let now = globecraft_core::math::now_unix();
    let since = now - WINDOW_SECS;
    let (consumer, secret) = key.split_once(':').ok_or_else(|| {
        crate::Error::msg("EUMETSAT: type the key as consumer key:consumer secret")
    })?;
    let token = crate::http::body(
        client
            .post(TOKEN_URL)
            .basic_auth(consumer.trim(), Some(secret.trim()))
            .form(&[("grant_type", "client_credentials")]),
        MAX_JSON_BYTES,
    )
    .await?;
    let token: serde_json::Value = crate::http::parse_json(token).await?;
    let token = token["access_token"]
        .as_str()
        .ok_or_else(|| crate::Error::msg("EUMETSAT refused the key"))?
        .to_owned();
    let found: serde_json::Value =
        crate::http::parse_json(crate::http::body(client.get(SEARCH_URL), MAX_JSON_BYTES).await?)
            .await?;
    let mut read = MtgFlashes {
        flashes: previous
            .flashes
            .into_iter()
            .filter(|f| f.unix >= since)
            .collect(),
        products: previous
            .products
            .into_iter()
            .filter(|(_, end)| *end >= since)
            .collect(),
    };
    for product in found["features"].as_array().into_iter().flatten() {
        let Some(id) = product["id"].as_str() else {
            continue;
        };
        let end = product["properties"]["date"]
            .as_str()
            .and_then(|range| range.split('/').nth(1))
            .and_then(globecraft_core::time::parse_iso);
        let Some(end) = end.filter(|end| *end >= since) else {
            continue;
        };
        if read.products.iter().any(|(seen, _)| seen == id) {
            continue;
        }
        let Some(link) = product
            .pointer("/properties/links/data/0/href")
            .and_then(|href| href.as_str())
        else {
            continue;
        };
        let zip = match crate::http::body(client.get(link).bearer_auth(&token), MAX_ZIP_BYTES).await
        {
            Ok(zip) => zip,
            Err(error) => {
                crate::log_line!("Lightning: MTG {id} not read: {error}");
                continue;
            }
        };
        match crate::cpu::run(crate::cpu::Service::Features, move || read_zip(&zip)).await {
            Ok(flashes) => read
                .flashes
                .extend(flashes.into_iter().filter(|f| f.unix >= since)),
            Err(error) => crate::log_line!("Lightning: MTG {id}: {error}"),
        }
        read.products.push((id.to_owned(), end));
    }
    Ok(read)
}

/// The flashes of every NetCDF file in a product's zip.
fn read_zip(bytes: &[u8]) -> Result<Vec<Flash>, crate::Error> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .map_err(|e| crate::Error::msg(format!("MTG product: not a zip: {e}")))?;
    let mut flashes = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|e| crate::Error::msg(format!("MTG product: {e}")))?;
        let name = entry.name().map(|n| n.into_owned()).unwrap_or_default();
        if !name.ends_with(".nc") || entry.size() > MAX_ENTRY_BYTES {
            continue;
        }
        let mut data = Vec::with_capacity(entry.size() as usize);
        entry
            .by_ref()
            .take(MAX_ENTRY_BYTES)
            .read_to_end(&mut data)
            .map_err(|e| crate::Error::msg(format!("MTG product: {e}")))?;
        // The trailer file holds no flashes.
        match read_lfl(&data) {
            Ok(read) => flashes.extend(read),
            Err(error) if name.contains("TRAIL") => drop(error),
            Err(error) => return Err(error),
        }
    }
    Ok(flashes)
}

/// The flashes of one LI-2-LFL NetCDF file: latitude, longitude, time and radiance of
/// each, read from the root or from its `data` group, unpacked by their scale and
/// offset (LI L2 Product User Guide).
pub fn read_lfl(bytes: &[u8]) -> Result<Vec<Flash>, crate::Error> {
    let fail = |what: &str, error: hdf5_reader::error::Error| {
        crate::Error::msg(format!("MTG LFL file: {what}: {error}"))
    };
    let file = hdf5_reader::Hdf5File::from_bytes(bytes).map_err(|e| fail("not HDF5", e))?;
    let get = |name: &str| {
        file.dataset(&format!("data/{name}"))
            .or_else(|_| file.dataset(name))
            .map_err(|e| fail(name, e))
    };
    let values = |name: &str| -> Result<Vec<f64>, crate::Error> {
        let dataset = get(name)?;
        let attribute = |key: &str| {
            dataset
                .attributes()
                .into_iter()
                .find(|attribute| attribute.name == key)
        };
        let number = |key: &str| attribute(key).and_then(|a| a.read_as_f64().ok());
        let (scale, offset) = (
            number("scale_factor").unwrap_or(1.0),
            number("add_offset").unwrap_or(0.0),
        );
        let fill = number("_FillValue");
        let raw: Vec<f64> = dataset
            .read_array::<f64>()
            .map_err(|e| fail(name, e))?
            .into_iter()
            .collect();
        Ok(raw
            .into_iter()
            .map(|v| {
                if fill == Some(v) {
                    f64::NAN
                } else {
                    v * scale + offset
                }
            })
            .collect())
    };
    let lat = values("latitude")?;
    if lat.len() > MAX_FLASHES_PER_FILE {
        return Err(crate::Error::msg(format!(
            "MTG LFL file: {} flashes",
            lat.len()
        )));
    }
    let lon = values("longitude")?;
    let time = values("flash_time")?;
    let radiance = values("radiance").unwrap_or_else(|_| vec![1.0; lat.len()]);
    let n = lat.len();
    if [lon.len(), time.len(), radiance.len()] != [n; 3] {
        return Err(crate::Error::msg(
            "MTG LFL file: flash fields differ in length",
        ));
    }
    Ok((0..n)
        .filter(|&i| (-90.0..=90.0).contains(&lat[i]) && (-180.0..=180.0).contains(&lon[i]))
        .filter(|&i| time[i].is_finite())
        .map(|i| Flash {
            lat: lat[i] as f32,
            lon: lon[i] as f32,
            unix: EPOCH_2000_UNIX + time[i],
            energy_fj: (radiance[i] as f32).max(0.0) * RADIANCE_TO_DRAWN_FJ,
            window_secs: WINDOW_SECS as f32,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_product_is_refused_not_read() {
        assert!(read_lfl(b"not hdf5").is_err());
        assert!(read_zip(b"not a zip").is_err());
    }
}
