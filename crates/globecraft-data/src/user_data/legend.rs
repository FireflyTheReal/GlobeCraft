//! The legend a WMS draws for a layer (GetLegendGraphic), or an ArcGIS service lists,
//! shown under the layer in the Layers pane.
use image::RgbaImage;

/// A row of a legend: a symbol and what it stands for.
#[derive(Clone, Debug)]
pub struct LegendEntry {
    pub symbol: RgbaImage,
    pub label: String,
}

/// A layer's legend, as its service gives it.
pub enum LegendPicture {
    /// Drawn whole, its words in it.
    Whole(RgbaImage),
    /// Symbol by symbol.
    Entries(Vec<LegendEntry>),
}

/// The largest legend read, and the largest side kept.
const MAX_LEGEND_BYTES: u64 = 4 * 1024 * 1024;
const MAX_LEGEND_SIDE_PX: u32 = 2048;
/// Legends smaller than this on either side hold nothing to read (GEBCO answers
/// with a 35×5 strip) and are not shown.
const MIN_LEGEND_SIDE_PX: u32 = 8;
/// Query keys of a GetMap request that do not carry over to GetLegendGraphic.
const GET_MAP_KEYS: [&str; 12] = [
    "service",
    "request",
    "version",
    "layers",
    "styles",
    "crs",
    "srs",
    "bbox",
    "width",
    "height",
    "format",
    "transparent",
];

/// The GetLegendGraphic address for a WMS GetMap tile template (see
/// [`super::wms_template`]): its first layer and style, the service's own extra
/// parameters (MapServer's `map=`, say) kept. `None` for other templates.
pub fn wms_legend_url(template: &str) -> Option<String> {
    let (base, query) = template.split_once('?')?;
    let params: Vec<(&str, &str)> = query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .collect();
    let value = |key: &str| {
        params
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| *v)
    };
    if !value("request")?.eq_ignore_ascii_case("GetMap") {
        return None;
    }
    let layer = value("layers")?
        .split(',')
        .next()
        .filter(|l| !l.is_empty())?;
    let style = value("styles")
        .and_then(|styles| styles.split(',').next())
        .filter(|s| !s.is_empty());
    let version = value("version").unwrap_or("1.3.0");
    let mut url = format!("{base}?");
    for (key, value) in &params {
        if !GET_MAP_KEYS.iter().any(|k| key.eq_ignore_ascii_case(k)) {
            url.push_str(&format!("{key}={value}&"));
        }
    }
    url.push_str(&format!(
        "SERVICE=WMS&REQUEST=GetLegendGraphic&VERSION={version}&FORMAT=image/png&LAYER={layer}&SLD_VERSION=1.1.0"
    ));
    if let Some(style) = style {
        url.push_str(&format!("&STYLE={style}"));
    }
    Some(url)
}

/// NASA GIBS's legend images of the GIBS layers the library offers (WMTS tiles have no
/// GetLegendGraphic; the WMTS capabilities name these, checked 2026-12-09): the layer
/// as its tile address names it, and its horizontal legend.
const GIBS_LEGENDS: [(&str, &str); 4] = [
    (
        "/GHRSST_L4_MUR_Sea_Ice_Concentration/",
        "https://gibs.earthdata.nasa.gov/legends/GHRSST_Sea_Ice_Concentration_H.png",
    ),
    (
        "/VIIRS_NOAA20_AOD_Deep_Blue_Land_Ocean/",
        "https://gibs.earthdata.nasa.gov/legends/MODIS_VIIRS_AOD_H.png",
    ),
    (
        "/OMPS_Ozone_Total_Column/",
        "https://gibs.earthdata.nasa.gov/legends/OMPS_Ozone_Total_Column_H.png",
    ),
    (
        "/IMERG_Precipitation_Rate/",
        "https://gibs.earthdata.nasa.gov/legends/GPM_Precipitation_Rate_H.png",
    ),
];

/// The legend image of a tile layer: a WMS's GetLegendGraphic (`wms_legend_url`), or
/// GIBS's own for its layers the library offers, or an ArcGIS service's list.
pub fn legend_url(template: &str) -> Option<String> {
    let own = wms_legend_url(template).or_else(|| super::arcgis::legend_url(template));
    own.or_else(|| {
        GIBS_LEGENDS
            .iter()
            .find(|(layer, _)| {
                template.starts_with("https://gibs.earthdata.nasa.gov/") && template.contains(layer)
            })
            .map(|(_, legend)| (*legend).to_string())
    })
}

/// Fetches the legend at an address `legend_url` gave.
pub async fn legend(url: String) -> Result<LegendPicture, crate::Error> {
    if url.ends_with("/legend?f=json") {
        return super::arcgis::legend(&url)
            .await
            .map(LegendPicture::Entries);
    }
    legend_image(url).await.map(LegendPicture::Whole)
}

/// Fetches and decodes a legend image.
async fn legend_image(url: String) -> Result<RgbaImage, crate::Error> {
    let client = crate::http::client(crate::http::Policy::UserData)?;
    let bytes = crate::http::body(client.get(&url), MAX_LEGEND_BYTES).await?;
    let image = crate::cpu::run(crate::cpu::Service::Tiles, move || {
        super::raster::decode(&bytes)
    })
    .await?;
    if image.width() < MIN_LEGEND_SIDE_PX || image.height() < MIN_LEGEND_SIDE_PX {
        return Err(crate::Error::msg(format!(
            "the legend is {}×{} pixels, too small to show",
            image.width(),
            image.height()
        )));
    }
    if image.width() > MAX_LEGEND_SIDE_PX || image.height() > MAX_LEGEND_SIDE_PX {
        return Err(crate::Error::msg(format!(
            "the legend is {}×{} pixels, larger than {MAX_LEGEND_SIDE_PX}",
            image.width(),
            image.height()
        )));
    }
    Ok(image)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_library_s_gibs_layers_have_their_legends() {
        for code in ["sea_ice", "aerosols", "ozone", "gibs_imerg"] {
            let preset = crate::user_data::presets::find(code).expect(code);
            let crate::user_data::UserSource::Tiles { template, .. } = preset.source() else {
                panic!("{code} is tiles");
            };
            let url = legend_url(&template).expect(code);
            assert!(
                url.starts_with("https://gibs.earthdata.nasa.gov/legends/"),
                "{url}"
            );
        }
        assert_eq!(legend_url("https://tiles.example/{z}/{x}/{y}.png"), None);
    }

    #[test]
    fn a_get_map_template_gives_its_first_layer_legend() {
        let template = super::super::wms_template(
            "https://ows.example/wms?map=/srv/depth.map",
            "emodnet:mean_2018,coastlines",
        );
        let url = wms_legend_url(&template).unwrap();
        assert_eq!(
            url,
            "https://ows.example/wms?map=/srv/depth.map&SERVICE=WMS&REQUEST=GetLegendGraphic\
             &VERSION=1.3.0&FORMAT=image/png&LAYER=emodnet:mean_2018&SLD_VERSION=1.1.0"
        );
        assert!(!url.contains("{bbox}"));
        let styled = template.replace("STYLES=", "STYLES=shaded");
        assert!(wms_legend_url(&styled).unwrap().ends_with("&STYLE=shaded"));
    }

    #[test]
    fn tile_templates_have_no_wms_legend() {
        assert_eq!(
            wms_legend_url("https://tiles.example/{z}/{x}/{y}.png"),
            None
        );
        assert_eq!(
            wms_legend_url("https://tiles.example/{z}/{x}/{y}.png?key=abc"),
            None
        );
    }

    /// The legends of the WMS presets load (network: run on a machine that reaches
    /// the services; this build container does not).
    #[tokio::test]
    #[ignore = "network: fetches the legends of the WMS presets"]
    async fn the_wms_presets_have_legends() {
        for preset in super::super::presets::PRESETS {
            let super::super::UserSource::Tiles { template, .. } = preset.source() else {
                continue;
            };
            let Some(url) = wms_legend_url(&template) else {
                continue;
            };
            // A legend may be too small to show (GEBCO's is); it must still answer.
            match legend_image(url.clone()).await {
                Ok(image) => println!("{}: {}×{}", preset.code, image.width(), image.height()),
                Err(error) if error.to_string().contains("too small") => {
                    println!("{}: {error}", preset.code);
                }
                Err(error) => panic!("{}: {url}: {error}", preset.code),
            }
        }
    }
}
