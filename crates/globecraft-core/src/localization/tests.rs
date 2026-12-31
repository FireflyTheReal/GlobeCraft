use super::*;
use fluent_syntax::{ast, parser};
use std::collections::{BTreeMap, BTreeSet};

fn variables(pattern: &ast::Pattern<&str>, out: &mut BTreeSet<String>) {
    for element in &pattern.elements {
        if let ast::PatternElement::Placeable { expression } = element {
            expression_variables(expression, out);
        }
    }
}
fn expression_variables(expression: &ast::Expression<&str>, out: &mut BTreeSet<String>) {
    match expression {
        ast::Expression::Inline(inline) => inline_variables(inline, out),
        ast::Expression::Select { selector, variants } => {
            inline_variables(selector, out);
            for variant in variants {
                variables(&variant.value, out);
            }
        }
    }
}
fn inline_variables(inline: &ast::InlineExpression<&str>, out: &mut BTreeSet<String>) {
    match inline {
        ast::InlineExpression::VariableReference { id } => {
            out.insert(id.name.to_owned());
        }
        ast::InlineExpression::Placeable { expression } => expression_variables(expression, out),
        ast::InlineExpression::FunctionReference { arguments, .. } => {
            argument_variables(arguments, out)
        }
        ast::InlineExpression::TermReference {
            arguments: Some(arguments),
            ..
        } => argument_variables(arguments, out),
        _ => {}
    }
}
fn argument_variables(args: &ast::CallArguments<&str>, out: &mut BTreeSet<String>) {
    for value in &args.positional {
        inline_variables(value, out);
    }
    for named in &args.named {
        inline_variables(&named.value, out);
    }
}
fn schema(source: &str) -> BTreeMap<String, BTreeSet<String>> {
    let resource = parser::parse(source).expect("valid catalog syntax");
    let mut schema = BTreeMap::new();
    for entry in resource.body {
        if let ast::Entry::Message(message) = entry {
            let mut args = BTreeSet::new();
            variables(&message.value.expect("message value"), &mut args);
            for attribute in &message.attributes {
                variables(&attribute.value, &mut args);
            }
            assert!(
                schema.insert(message.id.name.to_owned(), args).is_none(),
                "duplicate id"
            );
        }
    }
    schema
}
#[test]
fn catalogs_have_matching_keys_variables_and_format_every_message() {
    let en = schema(EN);
    assert_eq!(en, schema(PT));
    assert_eq!(en, schema(DE));
    assert_eq!(en, schema(ES));
    assert_eq!(en, schema(FR));
    assert_eq!(en, schema(JA));
    for (id, variables) in en {
        let args: FluentArgs = variables
            .iter()
            .map(|name| (name.as_str(), "fixture"))
            .collect();
        for lang in Lang::ALL {
            assert!(
                catalog(lang).format(&id, Some(&args)).is_some(),
                "unresolved message {id}"
            );
        }
    }
}
/// The emoji that labels once started with are drawn as vector icons since roadmap 0.6;
/// the wording after them is unchanged.
fn without_emoji_icon(text: &str) -> &str {
    match text.split_once(' ') {
        Some((head, rest)) if head.chars().all(|c| c >= '\u{2190}') => rest,
        _ => text,
    }
}
#[test]
fn all_original_labels_keep_exact_wording_and_help_newlines() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../tests/fixtures/original-ui-strings.json"
    ))
    .unwrap();
    // The fixture holds the wording of the first two languages.
    for (id, values) in fixture.as_object().unwrap() {
        for lang in [Lang::En, Lang::PtBr] {
            let expected = match (id.as_str(), lang) {
                // KMZ support intentionally updates the file-format labels.
                ("kml-open-dialog-title", Lang::En) => "Open KML or KMZ",
                ("kml-open-dialog-title", Lang::PtBr) => "Abrir KML ou KMZ",
                ("kml-save-dialog-title", Lang::En) => "Save KML or KMZ as",
                ("kml-save-dialog-title", Lang::PtBr) => "Salvar KML ou KMZ como",
                // Dropped GeoJSON, GPX and CSV files become layers (roadmap 2.6), and
                // so do MBTiles and PMTiles archives (roadmap 1.2).
                ("kml-drop-type-error", Lang::En) => {
                    "Only KML, KMZ, GeoJSON, GPX, Shapefile, GeoPackage, CSV, MBTiles or PMTiles files can be dropped here."
                }
                ("kml-drop-type-error", Lang::PtBr) => {
                    "Só é possível soltar arquivos KML, KMZ, GeoJSON, GPX, Shapefile, GeoPackage, CSV, MBTiles ou PMTiles aqui."
                }
                ("settings-kml-folder-label", Lang::En) => "KML/KMZ files:",
                ("settings-kml-folder-label", Lang::PtBr) => "Arquivos KML/KMZ:",
                ("settings-kml-folder-dialog-title", Lang::En) => "KML/KMZ folder",
                ("settings-kml-folder-dialog-title", Lang::PtBr) => "Pasta dos KML/KMZ",
                ("kml-drop-zone-hint", Lang::En) => "Drag a .kml or .kmz file here",
                ("kml-drop-zone-hint", Lang::PtBr) => "Arraste um arquivo .kml ou .kmz aqui",
                ("kml-save-tooltip", Lang::En) => "Saves into the KML/KMZ folder (see Settings)",
                ("kml-save-tooltip", Lang::PtBr) => {
                    "Salva na pasta de KML/KMZ (veja Configurações)"
                }
                ("kml-open-action", Lang::En) => "Open KML/KMZ…",
                ("kml-open-action", Lang::PtBr) => "Abrir KML/KMZ…",
                ("menu-kml-open", Lang::En) => "Open KML/KMZ…",
                ("menu-kml-open", Lang::PtBr) => "Abrir KML/KMZ…",
                ("menu-kml-save", Lang::En) => "Save KML/KMZ",
                ("menu-kml-save", Lang::PtBr) => "Salvar KML/KMZ",
                ("menu-kml-save-as", Lang::En) => "Save KML/KMZ As…",
                ("menu-kml-save-as", Lang::PtBr) => "Salvar KML/KMZ como…",
                ("places-empty-help", Lang::En) => {
                    "Open a KML or KMZ file or add a place. Drag places into folders to organize them."
                }
                ("places-empty-help", Lang::PtBr) => {
                    "Abra um arquivo KML ou KMZ ou adicione um lugar. Arraste lugares para pastas para organizá-los."
                }
                // The 0.3 interface draws its own icons beside these labels.
                ("settings-title", Lang::En) => "Settings",
                ("settings-title", Lang::PtBr) => "Configurações",
                ("settings-folders-action", Lang::En) => "Change Folders…",
                ("settings-folders-action", Lang::PtBr) => "Mudar pastas…",
                // Borders and municipal lines come from OpenStreetMap tiles (2026-10-25).
                ("layers-municipal-borders-toggle", Lang::En) => "Municipal borders",
                ("layers-municipal-borders-toggle", Lang::PtBr) => "Limites municipais",
                ("layers-boundary-attribution", Lang::En) => {
                    "Borders and names: OpenStreetMap contributors (ODbL) via OpenFreeMap and OpenMapTiles; Natural Earth (public domain) offline."
                }
                ("layers-boundary-attribution", Lang::PtBr) => {
                    "Fronteiras e nomes: colaboradores do OpenStreetMap (ODbL) via OpenFreeMap e OpenMapTiles; Natural Earth (domínio público) sem internet."
                }
                ("boundaries-osm-loading-status", Lang::En) => "Loading OpenStreetMap borders…",
                ("boundaries-osm-loading-status", Lang::PtBr) => {
                    "Carregando limites do OpenStreetMap…"
                }
                // The trackpad's two-finger turn rotates the view; tilt controls (2026-10-25).
                ("controls-help-text", Lang::En) => {
                    "• Drag (left): rotate the globe\n• Right-drag / Shift+drag / two-finger turn: rotate the view\n• Wheel / pinch or +/-: zoom\n• Shift+scroll / Shift+drag up or down: tilt   • U: look straight down\n• Double-click: fly to the point\n• Arrow keys: move   • N: north up\n• Right-click: context menu"
                }
                ("controls-help-text", Lang::PtBr) => {
                    "• Arrastar (esq.): girar o globo\n• Botão direito/Shift+arrastar/giro com dois dedos: girar a vista\n• Roda/pinça ou +/-: zoom\n• Shift+rolagem / Shift+arrastar para cima ou baixo: inclinar   • U: olhar para baixo\n• Duplo clique: voar até o ponto\n• Setas: mover   • N: norte para cima\n• Botão direito (clique): menu de contexto"
                }
                // Screenshots are lossless WebP (Pro Max stays PNG; Julien 2 Dec 2026).
                ("settings-screenshot-folder-label", Lang::En) => "Screenshots (WebP):",
                ("settings-screenshot-folder-label", Lang::PtBr) => "Capturas de tela (WebP):",
                ("screenshot-save-action", Lang::En) => "Save Screenshot (WebP)",
                ("screenshot-save-action", Lang::PtBr) => "Salvar captura (WebP)",
                // Decorative symbols in the easter egg stay.
                ("flat-earth-title", _) => values[lang.code()].as_str().unwrap(),
                _ => without_emoji_icon(values[lang.code()].as_str().unwrap()),
            };
            assert_eq!(lang.text(id), expected, "{id}");
        }
    }
}
#[test]
fn dynamic_messages_preserve_counts_paths_spacing_and_precision() {
    let args = [
        ("count", 1234usize.into()),
        ("path", "a & b/locais.kml".into()),
    ];
    assert_eq!(
        Lang::En.format("kml-import-success", &args),
        "1234 placemarks imported. — a & b/locais.kml"
    );
    assert_eq!(
        Lang::PtBr.format("kml-import-success", &args),
        "1234 locais importados. — a & b/locais.kml"
    );
    assert_eq!(
        Lang::PtBr.format(
            "search-navigation-status",
            &[("destination", "-23.55000, -46.63000".into())]
        ),
        "Indo para -23.55000, -46.63000"
    );
    assert_eq!(
        Lang::En.format(
            "ruler-measurement-summary",
            &[("count", "2".into()), ("distance", "1.50 km".into())]
        ),
        "Points: 2   Total: 1.50 km"
    );
    assert_eq!(
        Lang::PtBr.format("search-request-error", &[("error", "HTTP 500".into())]),
        "Erro na busca: HTTP 500"
    );
}
#[test]
fn counted_messages_use_singular_only_for_one_in_both_languages() {
    for (count, en_search, pt_search, en_import, pt_import) in [
        (
            0usize,
            "0 results found.",
            "0 resultados encontrados.",
            "0 placemarks imported. — points.kml",
            "0 locais importados. — points.kml",
        ),
        (
            1,
            "1 result found.",
            "1 resultado encontrado.",
            "1 placemark imported. — points.kml",
            "1 local importado. — points.kml",
        ),
        (
            2,
            "2 results found.",
            "2 resultados encontrados.",
            "2 placemarks imported. — points.kml",
            "2 locais importados. — points.kml",
        ),
    ] {
        let args = [("count", count.into()), ("path", "points.kml".into())];
        assert_eq!(Lang::En.format("search-results-status", &args), en_search);
        assert_eq!(Lang::PtBr.format("search-results-status", &args), pt_search);
        assert_eq!(Lang::En.format("kml-import-success", &args), en_import);
        assert_eq!(Lang::PtBr.format("kml-import-success", &args), pt_import);
    }
}
#[test]
fn missing_or_unformattable_translations_fall_back() {
    let en = Catalog::new("en", "hello = Hello\nwelcome = Hello { $name }\n");
    let pt = Catalog::new("pt-BR", "welcome = Olá { $missing }\n");
    let args = FluentArgs::from_iter([("name", "GlobeCraft")]);
    assert_eq!(
        pt.format_or_fallback(&en, "hello", None).as_deref(),
        Some("Hello")
    );
    assert_eq!(
        pt.format_or_fallback(&en, "welcome", Some(&args))
            .as_deref(),
        Some("Hello GlobeCraft")
    );
    assert_eq!(Lang::PtBr.text("unknown-key"), "unknown-key");
    assert_eq!(
        Lang::PtBr.format("search-navigation-status", &[]),
        "search-navigation-status"
    );
}

#[test]
fn original_dynamic_messages_preserve_output_except_requested_pluralization() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../tests/fixtures/original-ui-messages.json"
    ))
    .unwrap();
    for (id, values) in fixture.as_object().unwrap() {
        let args: Vec<(&str, FluentValue)> = values["args"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(name, value)| {
                let value = value.as_str().unwrap();
                if name == "count"
                    && matches!(id.as_str(), "search-results-status" | "kml-import-success")
                {
                    (name.as_str(), value.parse::<usize>().unwrap().into())
                } else {
                    (name.as_str(), value.into())
                }
            })
            .collect();
        for lang in [Lang::En, Lang::PtBr] {
            // These two messages intentionally replace parenthesized plurals.
            // Keep the original fixture intact as provenance for all other output.
            let expected = match (id.as_str(), lang) {
                ("search-results-status", Lang::En) => "1234 results found.",
                ("search-results-status", Lang::PtBr) => "1234 resultados encontrados.",
                ("kml-import-success", Lang::En) => "1234 placemarks imported. — a & b/locais.kml",
                ("kml-import-success", Lang::PtBr) => "1234 locais importados. — a & b/locais.kml",
                _ => without_emoji_icon(values[lang.code()].as_str().unwrap()),
            };
            assert_eq!(lang.format(id, &args), expected, "{id}");
        }
    }
}

#[test]
fn application_and_data_message_references_exist() {
    fn check(path: &std::path::Path, keys: &BTreeMap<String, BTreeSet<String>>) {
        if path.is_dir() {
            for entry in std::fs::read_dir(path).unwrap() {
                check(&entry.unwrap().path(), keys);
            }
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            let source = std::fs::read_to_string(path).unwrap();
            for method in [".text(\"", ".format(\""] {
                for rest in source.split(method).skip(1) {
                    let id = rest.split('"').next().unwrap();
                    assert!(keys.contains_key(id), "missing {id} in {}", path.display());
                }
            }
        }
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let keys = schema(EN);
    check(&root.join("apps/globecraft/src"), &keys);
    check(&root.join("crates/globecraft-data/src"), &keys);
}

#[test]
fn explorer_labels_follow_selected_language_and_keep_variable_interpolation() {
    assert_eq!(
        Lang::En.text("explorer-selected-location"),
        "Selected location"
    );
    assert_eq!(
        Lang::PtBr.text("explorer-selected-location"),
        "Local selecionado"
    );
    assert_eq!(Lang::En.text("top-explore-action"), "Explore +");
    assert_eq!(Lang::PtBr.text("top-explore-action"), "Explorar +");
    assert_eq!(Lang::En.text("explorer-bodies"), "Celestial bodies");
    assert_eq!(Lang::PtBr.text("explorer-bodies"), "Corpos celestes");
    assert_eq!(
        Lang::En.format(
            "explorer-tour-default",
            &[("place", "Rio de Janeiro".into())]
        ),
        "We are exploring Rio de Janeiro. Explore the location on the globe and choose points of interest to continue your tour."
    );
    assert_eq!(
        Lang::PtBr.format(
            "explorer-tour-default",
            &[("place", "Rio de Janeiro".into())]
        ),
        "Estamos explorando Rio de Janeiro. Explore o local no globo e escolha pontos de interesse para continuar seu passeio."
    );
}

/// Buttons, menu items and command names use title-style capitalization in English, as
/// on macOS (HIG: Writing, Menus); checkbox labels, help and tooltips stay sentence-style.
#[test]
fn english_command_names_use_title_style() {
    const SMALL: &[&str] = &[
        "a", "an", "the", "and", "but", "or", "for", "nor", "at", "by", "in", "of", "on", "to",
        "as", "per", "via", "up",
    ];
    let mut wrong = Vec::new();
    for line in EN.lines() {
        let Some((key, value)) = line.split_once(" = ") else {
            continue;
        };
        let named = key.starts_with("cmd-")
            || key.starts_with("ribbon-")
            || key.starts_with("menu-")
            || key.ends_with("-action");
        let prose = key.ends_with("-help")
            || key.ends_with("-hint")
            || key.ends_with("-placeholder")
            || key.ends_with("-tooltip")
            || key.ends_with("-toggle")
            || matches!(
                key,
                "ribbon-help-menu"
                    | "ribbon-tool-more"
                    | "ribbon-scroll-left"
                    | "ribbon-scroll-right"
            );
        let words: Vec<&str> = value.split(' ').collect();
        if !named || prose || value.contains('{') || value.ends_with(['.', '?']) || words.len() > 6
        {
            continue;
        }
        let lower = words.iter().enumerate().skip(1).any(|(i, word)| {
            word.chars().next().is_some_and(char::is_lowercase)
                && (i == words.len() - 1 || !SMALL.contains(word))
        });
        if lower {
            wrong.push(format!("{key} = {value}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "sentence-style names:\n{}",
        wrong.join("\n")
    );
}
