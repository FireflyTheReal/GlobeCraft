//! One bounded frontend worker discovers installed fonts and loads selected faces.
use eframe::egui;
use fontdb::{Database, Family, Query};
use globecraft_core::language::Lang;
use std::sync::{Arc, mpsc};
const MAX_FONT_BYTES: u64 = 64 * 1024 * 1024;
const MAP_FAMILY: &str = "globecraft-map";
/// The font of the interface and the map unless another is chosen (an empty setting): it
/// comes with GlobeCraft and looks the same everywhere. What a system calls its default is
/// missing on some Linux systems (Julien, 29 Dec 2026). Variable: one file for every weight.
pub(super) const DEFAULT_FAMILY: &str = "Open Sans";
pub(super) const OPEN_SANS: &[u8] = include_bytes!("../../../../assets/fonts/OpenSans.ttf");
/// The setting for the system's own interface font.
pub(super) const SYSTEM_FONT: &str = "system-ui";
const SEMIBOLD_WEIGHT: f32 = 600.0;
/// Installed fonts tried, in order, for scripts the bundled fonts lack (Chinese,
/// Japanese, Korean, Arabic, Hebrew, Thai, Devanagari…): place names come in every
/// script. One broad face is usually enough; macOS ships Arial Unicode MS.
const FALLBACK_FAMILIES: [&str; 9] = [
    "Arial Unicode MS",
    "Noto Sans CJK SC",
    "Noto Sans CJK JP",
    "Microsoft YaHei",
    "Hiragino Sans",
    "Apple SD Gothic Neo",
    "Malgun Gothic",
    "Nirmala UI",
    "Noto Sans",
];
/// Tried before those in Japanese: many characters have another shape in Chinese faces.
const JAPANESE_FAMILIES: [&str; 10] = [
    "Hiragino Sans",
    "Hiragino Kaku Gothic ProN",
    "Yu Gothic UI",
    "Yu Gothic",
    "Meiryo",
    "MS Gothic",
    "Noto Sans CJK JP",
    "Noto Sans JP",
    "IPAexGothic",
    "IPAGothic",
];
/// At most this many fallback faces, and this many bytes of them in memory.
const MAX_FALLBACK_FACES: usize = 2;
const MAX_FALLBACK_BYTES: usize = 40 * 1024 * 1024;
#[derive(Clone, Debug, PartialEq, Eq)]
struct Request {
    ui: String,
    map: String,
    lang: Lang,
}
#[derive(Clone)]
struct Face {
    bytes: Vec<u8>,
    index: u32,
}
enum Response {
    Families(Vec<String>),
    Loaded {
        request: Request,
        ui: Option<Face>,
        ui_semibold: Option<Face>,
        map: Option<Face>,
        fallbacks: Vec<Face>,
        errors: Vec<String>,
    },
}
pub(super) struct FontService {
    send: Option<mpsc::SyncSender<Request>>,
    receive: mpsc::Receiver<Response>,
    wanted: Option<Request>,
    pending: Option<Request>,
    pub(super) families: Vec<String>,
    pub(super) discovering: bool,
    pub(super) error: Option<String>,
}
impl FontService {
    pub(super) fn new(ctx: egui::Context) -> Self {
        let (send, requests) = mpsc::sync_channel::<Request>(1);
        let (responses, receive) = mpsc::sync_channel(2);
        let worker = std::thread::Builder::new()
            .name("globecraft-fonts".into())
            .spawn(move || {
                let mut db = Database::new();
                db.load_system_fonts();
                use_system_ui_font(&mut db);
                let mut families: Vec<_> = db
                    .faces()
                    .flat_map(|face| face.families.iter().map(|(name, _)| name.clone()))
                    .collect();
                families.sort();
                families.dedup();
                if responses.send(Response::Families(families)).is_err() {
                    return;
                }
                let mut fallbacks: Option<(Lang, Vec<Face>)> = None;
                ctx.request_repaint();
                while let Ok(mut request) = requests.recv() {
                    while let Ok(newer) = requests.try_recv() {
                        request = newer;
                    }
                    let mut errors = Vec::new();
                    let mut load = |family: &str, weight| match load_face(&db, family, weight) {
                        Ok(face) => face,
                        Err(error) => {
                            errors.push(error);
                            None
                        }
                    };
                    let ui = load(&request.ui, fontdb::Weight::NORMAL);
                    // The same family's semibold face for headings and active tabs; a family
                    // without one falls back to its nearest weight.
                    let ui_semibold = load(&request.ui, fontdb::Weight::SEMIBOLD);
                    let map = load(&request.map, fontdb::Weight::NORMAL);
                    if fallbacks.as_ref().is_none_or(|(of, _)| *of != request.lang) {
                        fallbacks = Some((request.lang, fallback_faces(&db, request.lang)));
                    }
                    if responses
                        .send(Response::Loaded {
                            request,
                            ui,
                            ui_semibold,
                            map,
                            fallbacks: fallbacks.iter().flat_map(|(_, f)| f.clone()).collect(),
                            errors,
                        })
                        .is_err()
                    {
                        return;
                    }
                    ctx.request_repaint();
                }
            });
        let (send, error) = match worker {
            Ok(_) => (Some(send), None),
            Err(error) => (
                None,
                Some(format!("Font worker initialization failed: {error}")),
            ),
        };
        Self {
            send,
            receive,
            wanted: None,
            pending: None,
            families: Vec::new(),
            discovering: error.is_none(),
            error,
        }
    }
    pub(super) fn poll(
        &mut self,
        ctx: &egui::Context,
        ui_family: &str,
        map_family: &str,
        lang: Lang,
    ) -> bool {
        let desired = Request {
            ui: ui_family.into(),
            map: map_family.into(),
            lang,
        };
        if self.wanted.as_ref() != Some(&desired) {
            self.wanted = Some(desired.clone());
            self.pending = Some(desired.clone());
        }
        if let Some(request) = self.pending.take()
            && let Some(send) = &self.send
        {
            match send.try_send(request) {
                Ok(()) => {}
                Err(mpsc::TrySendError::Full(request)) => self.pending = Some(request),
                Err(mpsc::TrySendError::Disconnected(_)) => {
                    self.error = Some("Font worker disconnected.".into());
                    self.send = None;
                }
            }
        }
        let mut changed = false;
        while let Ok(response) = self.receive.try_recv() {
            match response {
                Response::Families(families) => {
                    self.families = families;
                    self.discovering = false;
                }
                Response::Loaded {
                    request,
                    ui,
                    ui_semibold,
                    map,
                    fallbacks,
                    errors,
                } if request == desired => {
                    ctx.set_fonts(definitions(ui, ui_semibold, map, &fallbacks));
                    self.error = if errors.is_empty() {
                        None
                    } else {
                        Some(errors.join("\n"))
                    };
                    changed = true;
                }
                Response::Loaded { .. } => {}
            }
        }
        changed
    }
}
/// Makes the generic sans-serif the system's interface font: on macOS SF Pro (`SFNS.ttf`, listed
/// under a hidden name), where fontdb's generic sans-serif is Arial (HIG: Typography).
fn use_system_ui_font(db: &mut Database) {
    #[cfg(target_os = "macos")]
    {
        let system = db
            .faces()
            .find(|face| {
                matches!(&face.source, fontdb::Source::File(path)
                    if path.file_name().is_some_and(|name| name == "SFNS.ttf"))
            })
            .and_then(|face| face.families.first())
            .map(|(name, _)| name.clone());
        if let Some(name) = system {
            db.set_sans_serif_family(name);
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = db;
}

/// The installed faces that cover the scripts the bundled fonts lack, best first: in
/// Japanese one Japanese face, then the others.
fn fallback_faces(db: &Database, lang: Lang) -> Vec<Face> {
    let japanese: &[&str] = match lang {
        Lang::Ja => &JAPANESE_FAMILIES,
        _ => &[],
    };
    let mut faces: Vec<Face> = Vec::new();
    let mut bytes = 0;
    let families = japanese.iter().map(|family| (family, 1));
    let others = FALLBACK_FAMILIES
        .iter()
        .map(|family| (family, MAX_FALLBACK_FACES));
    for (family, most) in families.chain(others) {
        if faces.len() >= most {
            continue;
        }
        let Ok(Some(face)) = load_face(db, family, fontdb::Weight::NORMAL) else {
            continue;
        };
        if bytes + face.bytes.len() > MAX_FALLBACK_BYTES {
            continue;
        }
        bytes += face.bytes.len();
        faces.push(face);
    }
    faces
}
/// An installed face; none for the default font, which is always there, and where the
/// system names none of its own.
fn load_face(db: &Database, family: &str, weight: fontdb::Weight) -> Result<Option<Face>, String> {
    if family.is_empty() {
        return Ok(None);
    }
    let families = [if family == SYSTEM_FONT {
        Family::SansSerif
    } else {
        Family::Name(family)
    }];
    let Some(id) = db.query(&Query {
        families: &families,
        weight,
        ..Query::default()
    }) else {
        if family == SYSTEM_FONT {
            return Ok(None);
        }
        return Err(format!(
            "Installed font '{family}' is unavailable; using bundled fonts."
        ));
    };
    if let Some((fontdb::Source::File(path), _)) = db.face_source(id) {
        let size = std::fs::metadata(path)
            .map_err(|error| format!("Font metadata failed: {error}"))?
            .len();
        if size > MAX_FONT_BYTES {
            return Err(format!("Font '{family}' exceeds the font loading limit."));
        }
    }
    let face = db
        .with_face_data(id, |bytes, index| Face {
            bytes: bytes.to_owned(),
            index,
        })
        .ok_or_else(|| format!("Font '{family}' could not be read; using bundled fonts."))?;
    ab_glyph::FontRef::try_from_slice_and_index(&face.bytes, face.index).map_err(|error| {
        format!("Font '{family}' is unsupported: {error}; using bundled fonts.")
    })?;
    Ok(Some(face))
}
/// Bundled fonts only, with every family the interface names: installed before the first frame
/// so no text asks for a family that isn't there yet.
pub(super) fn base_definitions() -> egui::FontDefinitions {
    definitions(None, None, None, &[])
}
fn definitions(
    ui: Option<Face>,
    ui_semibold: Option<Face>,
    map: Option<Face>,
    fallbacks: &[Face],
) -> egui::FontDefinitions {
    let mut definitions = egui::FontDefinitions::default();
    let bold = egui::epaint::text::VariationCoords::new([(b"wght", SEMIBOLD_WEIGHT)]);
    let mut open_sans_bold = egui::FontData::from_static(OPEN_SANS);
    open_sans_bold.tweak.coords = bold.clone();
    for (name, data) in [
        ("open-sans", egui::FontData::from_static(OPEN_SANS)),
        ("open-sans-semibold", open_sans_bold),
    ] {
        definitions.font_data.insert(name.into(), Arc::new(data));
    }
    definitions
        .families
        .get_mut(&egui::FontFamily::Proportional)
        .expect("default proportional family")
        .insert(0, "open-sans".into());
    let mut map_fonts = definitions.families[&egui::FontFamily::Proportional].clone();
    let semibold_family = egui::FontFamily::Name(super::ui::theme::SEMIBOLD_FAMILY.into());
    let mut semibold_fonts = Vec::new();
    if let Some(face) = ui_semibold {
        let mut data = egui::FontData::from_owned(face.bytes);
        data.index = face.index;
        // Variable faces (the macOS system font) are one file for every weight.
        data.tweak.coords = bold;
        definitions
            .font_data
            .insert("installed-ui-semibold".into(), Arc::new(data));
        semibold_fonts.push("installed-ui-semibold".to_owned());
    }
    semibold_fonts.push("open-sans-semibold".to_owned());
    for (name, face, family) in [
        ("installed-ui", ui, egui::FontFamily::Proportional),
        (
            "installed-map",
            map,
            egui::FontFamily::Name(MAP_FAMILY.into()),
        ),
    ] {
        if let Some(face) = face {
            let mut data = egui::FontData::from_owned(face.bytes);
            data.index = face.index;
            definitions.font_data.insert(name.into(), Arc::new(data));
            if family == egui::FontFamily::Proportional {
                definitions
                    .families
                    .get_mut(&family)
                    .expect("default proportional family")
                    .insert(0, name.into());
            } else {
                map_fonts.insert(0, name.into());
            }
        }
    }
    // Fallbacks go last everywhere: they only draw what nothing before them can.
    let first = definitions.families[&egui::FontFamily::Proportional]
        .first()
        .and_then(|name| definitions.font_data.get(name))
        .and_then(|data| heights(&data.font, data.index));
    for (i, face) in fallbacks.iter().enumerate() {
        let name = format!("installed-fallback-{i}");
        let mut data = egui::FontData::from_owned(face.bytes.clone());
        data.index = face.index;
        if let (Some(first), Some(own)) = (first, heights(&face.bytes, face.index)) {
            data.tweak.y_offset_factor = baseline_shift(first, own);
        }
        definitions.font_data.insert(name.clone(), Arc::new(data));
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            if let Some(fonts) = definitions.families.get_mut(&family) {
                fonts.push(name.clone());
            }
        }
        map_fonts.push(name);
    }
    definitions
        .families
        .insert(egui::FontFamily::Name(MAP_FAMILY.into()), map_fonts);
    semibold_fonts.extend(definitions.families[&egui::FontFamily::Proportional].clone());
    definitions.families.insert(semibold_family, semibold_fonts);
    definitions
}
/// A face's height over the baseline and its line's height, in font sizes.
fn heights(bytes: &[u8], index: u32) -> Option<(f32, f32)> {
    use ab_glyph::Font as _;
    let font = ab_glyph::FontRef::try_from_slice_and_index(bytes, index).ok()?;
    let em = font.units_per_em()?;
    let line = font.ascent_unscaled() - font.descent_unscaled() + font.line_gap_unscaled();
    Some((font.ascent_unscaled() / em, line / em))
}

/// How far down (in font sizes) a face's letters go to stand on the baseline of the
/// `first` face: egui puts the middles of their lines together instead.
fn baseline_shift(first: (f32, f32), own: (f32, f32)) -> f32 {
    first.0 - (own.0 + (first.1 - own.1) / 2.0)
}

pub(super) fn map_font(ctx: &egui::Context, size: f32) -> egui::FontId {
    let family = egui::FontFamily::Name(MAP_FAMILY.into());
    let available = ctx.fonts(|fonts| fonts.definitions().families.contains_key(&family));
    egui::FontId::new(
        size,
        if available {
            family
        } else {
            egui::FontFamily::Proportional
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_fallback_stands_on_the_first_faces_baseline() {
        // Helvetica-like, and Noto Sans CJK: 1.16 up, 1.45 in all.
        let (first, own) = ((0.95, 1.2), (1.16, 1.45));
        let shift = baseline_shift(first, own);
        // Where egui puts the baseline of a face within the first one's line.
        let baseline = own.0 + (first.1 - own.1) / 2.0;
        assert!((baseline + shift - first.0).abs() < 1e-6);
        assert_eq!(baseline_shift(first, first), 0.0);
    }
    #[test]
    fn missing_font_falls_back_and_map_family_is_independent() {
        let db = Database::new();
        assert!(load_face(&db, "missing-test-font", fontdb::Weight::NORMAL).is_err());
        for default in ["", SYSTEM_FONT] {
            let face = load_face(&db, default, fontdb::Weight::NORMAL);
            assert!(face.unwrap().is_none());
        }
        // Without a choice Open Sans draws first, and can be read.
        let defs = base_definitions();
        let first = |family| defs.families[&family][0].as_str();
        let semibold = crate::app::ui::theme::SEMIBOLD_FAMILY.into();
        assert_eq!(first(egui::FontFamily::Proportional), "open-sans");
        assert_eq!(
            first(egui::FontFamily::Name(MAP_FAMILY.into())),
            "open-sans"
        );
        assert_eq!(
            first(egui::FontFamily::Name(semibold)),
            "open-sans-semibold"
        );
        assert!(heights(OPEN_SANS, 0).is_some());
        assert!(defs.families.contains_key(&egui::FontFamily::Name(
            crate::app::ui::theme::SEMIBOLD_FAMILY.into()
        )));
        assert_eq!(
            defs.families[&egui::FontFamily::Name(MAP_FAMILY.into())],
            defs.families[&egui::FontFamily::Proportional]
        );
        let bytes = defs.font_data.values().next().unwrap().font.to_vec();
        let custom = definitions(
            Some(Face {
                bytes: bytes.clone(),
                index: 0,
            }),
            None,
            Some(Face {
                bytes: bytes.clone(),
                index: 0,
            }),
            &[Face { bytes, index: 0 }],
        );
        // Fallbacks draw last, in every family.
        for family in [
            egui::FontFamily::Proportional,
            egui::FontFamily::Name(MAP_FAMILY.into()),
            egui::FontFamily::Name(crate::app::ui::theme::SEMIBOLD_FAMILY.into()),
        ] {
            assert_eq!(
                custom.families[&family].last().map(String::as_str),
                Some("installed-fallback-0")
            );
        }
        assert_eq!(
            custom.families[&egui::FontFamily::Proportional][0],
            "installed-ui"
        );
        assert_eq!(
            custom.families[&egui::FontFamily::Name(MAP_FAMILY.into())][0],
            "installed-map"
        );
        assert!(
            !custom.families[&egui::FontFamily::Name(MAP_FAMILY.into())]
                .contains(&"installed-ui".to_owned())
        );
    }
}
