//! What stands in the landscape or on the screen: 3D models (KML `Model` of a
//! placemark), photos (`PhotoOverlay`) and pictures fixed to the screen
//! (`ScreenOverlay`), read and written as GeoRust's plain elements.
use super::overlay::{child, content, number, parent, text};
use ::kml::types::Element;
use globecraft_core::coordinates::validate_coordinates;
use globecraft_core::placemark::{
    Along, HeightFrom, PhotoShape, PlaceModel, Placemark, ScreenPicture, StandingPhoto,
};

const OPAQUE_ALPHA: f32 = 255.0;
/// How a picture cut into tiles by the thousand names them.
const TILED: &str = "$[";

fn figure(name: &str, value: f64) -> Element {
    text(name, value.to_string())
}

fn alpha(opacity: f32) -> Element {
    let alpha = (opacity.clamp(0.0, 1.0) * OPAQUE_ALPHA).round() as u8;
    text("color", format!("{alpha:02x}ffffff"))
}

fn opacity(element: &Element) -> f32 {
    content(element, "color")
        .and_then(|color| u8::from_str_radix(color.get(..2)?, 16).ok())
        .map_or(1.0, |alpha| f32::from(alpha) / OPAQUE_ALPHA)
}

/// `gx:altitudeMode` comes without its prefix.
fn height_from(element: &Element) -> HeightFrom {
    HeightFrom::from_code(content(element, "altitudeMode").unwrap_or_default())
}

pub(super) fn encode_model(model: &PlaceModel) -> Element {
    let [x, y, z] = model.scale;
    let mut children = vec![
        text("altitudeMode", model.from.code().into()),
        parent(
            "Location",
            vec![
                figure("longitude", model.lon),
                figure("latitude", model.lat),
                figure("altitude", model.height_m),
            ],
        ),
        parent(
            "Orientation",
            vec![
                figure("heading", model.heading_deg),
                figure("tilt", model.tilt_deg),
                figure("roll", model.roll_deg),
            ],
        ),
        parent(
            "Scale",
            vec![figure("x", x), figure("y", y), figure("z", z)],
        ),
        parent("Link", vec![text("href", model.href.clone())]),
    ];
    if !model.pictures.is_empty() {
        let alias = |(name, at): &(String, String)| {
            parent(
                "Alias",
                vec![
                    text("targetHref", at.clone()),
                    text("sourceHref", name.clone()),
                ],
            )
        };
        children.push(parent(
            "ResourceMap",
            model.pictures.iter().map(alias).collect(),
        ));
    }
    parent("Model", children)
}

/// The model of a placemark's `Model` element, without its name.
pub(super) fn decode_model(element: &Element) -> Result<PlaceModel, crate::Error> {
    let location = child(element, "Location")
        .ok_or_else(|| crate::Error::msg("a Model without its Location"))?;
    let degrees = |name| {
        number(location, name).ok_or_else(|| crate::Error::msg("a Model without its Location"))
    };
    let (lat, lon) = validate_coordinates(degrees("latitude")?, degrees("longitude")?)?;
    let href = child(element, "Link")
        .or_else(|| child(element, "Icon"))
        .and_then(|link| content(link, "href"))
        .filter(|href| !href.is_empty())
        .ok_or_else(|| crate::Error::msg("a Model without its file"))?;
    let turn = child(element, "Orientation");
    let turned = |name| turn.and_then(|turn| number(turn, name)).unwrap_or(0.0);
    let scale = child(element, "Scale");
    let scaled = |name| scale.and_then(|scale| number(scale, name)).unwrap_or(1.0);
    let aliases = child(element, "ResourceMap").map_or(&[][..], |map| &map.children);
    Ok(PlaceModel {
        name: String::new(),
        desc: String::new(),
        href: href.to_owned(),
        lat,
        lon,
        height_m: number(location, "altitude").unwrap_or(0.0),
        from: height_from(element),
        heading_deg: turned("heading"),
        tilt_deg: turned("tilt"),
        roll_deg: turned("roll"),
        scale: ["x", "y", "z"].map(scaled),
        pictures: (aliases.iter())
            .filter_map(|alias| {
                let named = content(alias, "sourceHref")?.to_owned();
                Some((named, content(alias, "targetHref")?.to_owned()))
            })
            .collect(),
    })
}

pub(super) fn encode_photo(place: &Placemark, photo: &StandingPhoto) -> Vec<Element> {
    let edges = ["leftFov", "rightFov", "bottomFov", "topFov"];
    let mut volume: Vec<Element> = (edges.iter().zip(photo.field_deg))
        .map(|(name, degrees)| figure(name, degrees))
        .collect();
    volume.push(figure("near", photo.near_m));
    let (lat, lon) = (place.lat, place.lon);
    vec![
        parent(
            "Camera",
            vec![
                figure("longitude", lon),
                figure("latitude", lat),
                figure("altitude", photo.height_m),
                figure("heading", photo.heading_deg),
                figure("tilt", photo.tilt_deg),
                figure("roll", photo.roll_deg),
                text("altitudeMode", photo.from.code().into()),
            ],
        ),
        parent("Icon", vec![text("href", photo.href.clone())]),
        figure("rotation", photo.rotation_deg),
        parent("ViewVolume", volume),
        parent("Point", vec![text("coordinates", format!("{lon},{lat},0"))]),
        text("shape", photo.shape.code().into()),
    ]
}

/// A photo and the latitude and longitude it stands at.
type PhotoAndPlace = ((f64, f64), StandingPhoto);

/// The place and the photo of a `PhotoOverlay`, without its name and look. `None` for a
/// picture of thousands of tiles.
pub(super) fn decode_photo(element: &Element) -> Result<Option<PhotoAndPlace>, crate::Error> {
    let href = child(element, "Icon")
        .and_then(|icon| content(icon, "href"))
        .filter(|href| !href.is_empty())
        .ok_or_else(|| crate::Error::msg("a PhotoOverlay without its picture"))?;
    if href.contains(TILED) {
        return Ok(None);
    }
    let camera = child(element, "Camera").or_else(|| child(element, "LookAt"));
    let of_camera = |name| camera.and_then(|camera| number(camera, name));
    let marked = child(element, "Point")
        .and_then(|point| content(point, "coordinates"))
        .and_then(|point| {
            let mut parts = point.split(',').map(|part| part.trim().parse::<f64>());
            let lon = parts.next()?.ok()?;
            Some((parts.next()?.ok()?, lon))
        });
    let (lat, lon) = of_camera("latitude")
        .zip(of_camera("longitude"))
        .or(marked)
        .ok_or_else(|| crate::Error::msg("a PhotoOverlay without its place"))?;
    let place = validate_coordinates(lat, lon)?;
    let volume = child(element, "ViewVolume");
    let edge = |name| (volume.and_then(|volume| number(volume, name))).unwrap_or(0.0);
    Ok(Some((
        place,
        StandingPhoto {
            href: href.to_owned(),
            shape: PhotoShape::from_code(content(element, "shape").unwrap_or_default()),
            field_deg: ["leftFov", "rightFov", "bottomFov", "topFov"].map(edge),
            near_m: edge("near"),
            height_m: of_camera("altitude").unwrap_or(0.0),
            from: camera.map_or(HeightFrom::OnGround, height_from),
            heading_deg: of_camera("heading").unwrap_or(0.0),
            tilt_deg: of_camera("tilt").unwrap_or(90.0),
            rotation_deg: number(element, "rotation").unwrap_or(0.0),
            roll_deg: of_camera("roll").unwrap_or(0.0),
        },
    )))
}

fn encode_point(name: &str, [x, y]: [Along; 2]) -> Element {
    let ((x, xunits), (y, yunits)) = (x.code(), y.code());
    let attributes = [
        ("x", x.to_string()),
        ("y", y.to_string()),
        ("xunits", xunits.to_owned()),
        ("yunits", yunits.to_owned()),
    ];
    Element {
        name: name.into(),
        attrs: (attributes.into_iter())
            .map(|(name, value)| (name.to_owned(), value))
            .collect(),
        ..Default::default()
    }
}

fn decode_point(element: &Element, name: &str, otherwise: [Along; 2]) -> [Along; 2] {
    let Some(point) = child(element, name) else {
        return otherwise;
    };
    let along = |name: &str, units: &str, otherwise: Along| {
        let value = (point.attrs.get(name))
            .and_then(|value| value.trim().parse::<f64>().ok())
            .filter(|value| value.is_finite());
        value.map_or(otherwise, |value| {
            Along::from_code(value, point.attrs.get(units).map_or("", String::as_str))
        })
    };
    [
        along("x", "xunits", otherwise[0]),
        along("y", "yunits", otherwise[1]),
    ]
}

pub(super) fn encode_screen(picture: &ScreenPicture, visible: bool) -> Element {
    parent(
        "ScreenOverlay",
        vec![
            text("name", picture.name.clone()),
            text("description", picture.desc.clone()),
            text("visibility", if visible { "1" } else { "0" }.into()),
            alpha(picture.opacity),
            parent("Icon", vec![text("href", picture.href.clone())]),
            encode_point("overlayXY", picture.anchor),
            encode_point("screenXY", picture.screen),
            encode_point("rotationXY", picture.turn),
            encode_point("size", picture.size),
            figure("rotation", picture.rotation_deg),
        ],
    )
}

pub(super) fn decode_screen(element: &Element) -> Result<ScreenPicture, crate::Error> {
    let href = child(element, "Icon")
        .and_then(|icon| content(icon, "href"))
        .filter(|href| !href.is_empty())
        .ok_or_else(|| crate::Error::msg("a ScreenOverlay without its picture"))?;
    let otherwise = ScreenPicture::default();
    Ok(ScreenPicture {
        name: String::new(),
        desc: (content(element, "description").unwrap_or_default()).to_owned(),
        href: href.to_owned(),
        anchor: decode_point(element, "overlayXY", otherwise.anchor),
        screen: decode_point(element, "screenXY", otherwise.screen),
        size: decode_point(element, "size", otherwise.size),
        rotation_deg: number(element, "rotation").unwrap_or(0.0),
        turn: decode_point(element, "rotationXY", otherwise.turn),
        opacity: opacity(element),
    })
}
