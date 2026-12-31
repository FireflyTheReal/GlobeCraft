fn parse_kml(xml: &str, lang: Lang) -> Result<Vec<Placemark>, crate::Error> {
    Ok(parse_tree(xml, lang)?.markers(false).cloned().collect())
}
fn places(marks: &[Placemark]) -> Places {
    Places {
        roots: marks.iter().cloned().map(PlaceNode::marker).collect(),
    }
}
use super::*;
#[test]
fn cdata_entities_fallback_names_and_incomplete_envelope() {
    let marks = parse_kml("<Placemark><description><![CDATA[A & B]]></description><Point><coordinates>-50,-15,0</coordinates></Point>", Lang::PtBr).unwrap();
    assert_eq!(marks.len(), 1);
    assert_eq!(marks[0].name, "Sem nome");
    assert_eq!(marks[0].desc, "A & B");
    let marks = parse_kml(
        "<Placemark><name>A &amp; B</name><coordinates>1,2</coordinates></Placemark>",
        Lang::En,
    )
    .unwrap();
    assert_eq!(marks[0].name, "A & B");
}

#[test]
fn kml_roundtrip_preserves_names_descriptions_and_coordinate_order() {
    let path = std::env::temp_dir().join(format!(
        "globecraft-kml-{}-{}.kml",
        std::process::id(),
        globecraft_core::math::now_unix()
    ));
    let marks = [Placemark {
        name: "São Paulo & <home>".into(),
        desc: "A & B > C".into(),
        lat: -23.5,
        lon: -46.6,
        ..Default::default()
    }];
    save_kml(path.to_str().unwrap(), &places(&marks)).unwrap();
    let loaded: Vec<_> = load_kml(path.to_str().unwrap(), Lang::PtBr)
        .unwrap()
        .markers(false)
        .cloned()
        .collect();
    std::fs::remove_file(path).unwrap();
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].name, marks[0].name);
    assert_eq!(loaded[0].desc, marks[0].desc);
    assert_eq!((loaded[0].lat, loaded[0].lon), (marks[0].lat, marks[0].lon));
}

#[test]
fn namespaced_nested_folders_keep_marker_order_and_localized_fallbacks() {
    let xml = r#"<k:kml xmlns:k="http://www.opengis.net/kml/2.2"><k:Document>
      <k:name>GlobeCraft</k:name><k:Folder><k:name>Folder &amp; name</k:name>
        <k:Placemark><k:name> São Paulo &amp; &lt;home&gt; </k:name>
          <k:description> A &#38; B &amp;amp; C </k:description>
          <k:Point><k:coordinates>-46.6,-23.5,0</k:coordinates></k:Point>
        </k:Placemark>
        <k:Folder><k:Placemark><k:Point><k:coordinates>179.9,89.9</k:coordinates>
          <k:altitudeMode>clampToGround</k:altitudeMode></k:Point></k:Placemark></k:Folder>
      </k:Folder>
      <k:Placemark><k:name></k:name><k:Point><k:coordinates>-179.9,-89.9,10</k:coordinates></k:Point></k:Placemark>
    </k:Document></k:kml>"#;
    let actual = parse_kml(xml, Lang::PtBr).unwrap();
    assert_eq!(actual.len(), 3);
    assert_eq!(actual[0].name, "São Paulo & <home>");
    assert_eq!(actual[0].desc, "A & B &amp; C");
    assert_eq!((actual[0].lat, actual[0].lon), (-23.5, -46.6));
    assert_eq!(actual[1].name, "Sem nome");
    assert_eq!(actual[2].name, "");
}

#[test]
fn empty_points_are_skipped_without_losing_valid_siblings() {
    for coordinates in [
        "",
        "<coordinates/>",
        "<coordinates></coordinates>",
        "<coordinates> </coordinates>",
        "<coordinates><![CDATA[]]></coordinates>",
        "<coordinates><![CDATA[\u{2003}]]></coordinates>",
        "<coordinates>&#x20;&#9;</coordinates>",
        "<coordinates><!-- none --></coordinates>",
        "<coordinates>1,2</coordinates><coordinates/>",
    ] {
        let xml = format!(
            "<kml><Document><Placemark><Point>{coordinates}</Point></Placemark><Placemark><name>Valid</name><Point><coordinates>1,2,0</coordinates></Point></Placemark></Document></kml>"
        );
        let marks = parse_kml(&xml, Lang::En).unwrap();
        assert_eq!(marks.len(), 1, "{coordinates}");
        assert_eq!(marks[0].name, "Valid");
        assert_eq!((marks[0].lat, marks[0].lon), (2.0, 1.0));
    }
    let xml = "<Placemark><Point/></Placemark><Placemark><Point><coordinates><![CDATA[1,2]]></coordinates></Point></Placemark>";
    assert_eq!(parse_kml(xml, Lang::En).unwrap().len(), 1);
}

#[test]
fn incomplete_containers_are_completed_but_truncated_fields_are_errors() {
    for xml in [
        "<Placemark><Point><coordinates>1,2</coordinates></Point>",
        "<Placemark><Point><coordinates>1,2</coordinates>",
        "<kml><Document><Placemark><Point><coordinates>1,2</coordinates></Point></Placemark>",
        "<Placemark><coordinates>1,2</coordinates>",
    ] {
        let marks = parse_kml(xml, Lang::En).unwrap();
        assert_eq!(marks.len(), 1);
        assert_eq!((marks[0].lat, marks[0].lon), (2.0, 1.0));
    }
    for xml in [
        "<Placemark><Point><coordinates>1,2",
        "<Placemark><name>unfinished",
        "<Placemark><Point></wrong>",
    ] {
        assert!(parse_kml(xml, Lang::En).is_err(), "{xml}");
    }
}

#[test]
fn lines_and_polygons_are_paths_and_other_geometry_a_marker_at_its_first_point() {
    let path = |geometry: &str| {
        let xml = format!("<Placemark><name>Line</name>{geometry}</Placemark>");
        let places = parse_tree(&xml, Lang::En).unwrap();
        assert_eq!(places.markers(false).count(), 0, "{geometry}");
        places
            .paths(false)
            .next()
            .map(|(_, path)| path.clone())
            .unwrap()
    };
    let line = path("<LineString><coordinates>1,2,0 3,4,0</coordinates></LineString>");
    assert_eq!(
        (line.points, line.closed),
        (vec![(2.0, 1.0), (4.0, 3.0)], false)
    );
    // The repeated first point of a ring is dropped.
    let ring = "<coordinates>1,2,0 3,4,0 5,2,0 1,2,0</coordinates>";
    for geometry in [
        format!("<LinearRing>{ring}</LinearRing>"),
        format!(
            "<Polygon><outerBoundaryIs><LinearRing>{ring}</LinearRing></outerBoundaryIs>\
             <innerBoundaryIs><LinearRing><coordinates>2,2.5 3,3 4,2.5 2,2.5</coordinates>\
             </LinearRing></innerBoundaryIs></Polygon>"
        ),
        format!(
            "<MultiGeometry><Polygon><outerBoundaryIs><LinearRing>{ring}</LinearRing></outerBoundaryIs></Polygon></MultiGeometry>"
        ),
    ] {
        let polygon = path(&geometry);
        assert_eq!(
            polygon.points,
            vec![(2.0, 1.0), (4.0, 3.0), (2.0, 5.0)],
            "{geometry}"
        );
        assert!(polygon.closed);
        let holes = usize::from(geometry.contains("innerBoundaryIs"));
        assert_eq!(polygon.holes.len(), holes, "{geometry}");
    }
    for geometry in [
        "<LineString><coordinates>1,2,0</coordinates></LineString>",
        "<Polygon><outerBoundaryIs><LinearRing><coordinates>1,2,0 3,4,0 1,2,0</coordinates></LinearRing></outerBoundaryIs></Polygon>",
        "<MultiGeometry><Point/><MultiGeometry><Point><coordinates>1,2</coordinates></Point><LineString><coordinates>3,4 5,6</coordinates></LineString></MultiGeometry></MultiGeometry>",
    ] {
        let xml = format!("<Placemark><name>Marker</name>{geometry}</Placemark>");
        let marks = parse_kml(&xml, Lang::En).unwrap();
        assert_eq!(marks.len(), 1, "{geometry}");
        assert_eq!((marks[0].lat, marks[0].lon), (2.0, 1.0));
    }
}

#[test]
fn path_styles_are_read_inline_and_shared_and_written_back() {
    // Google Earth's own form: a StyleMap whose normal style is shared.
    let xml = r#"<kml><Document>
      <Style id="line"><LineStyle><color>ff0000ff</color><width>4</width></LineStyle></Style>
      <Style id="area"><LineStyle><color>ff00ff00</color></LineStyle>
        <PolyStyle><color>7fff0000</color></PolyStyle></Style>
      <StyleMap id="area-map"><Pair><key>normal</key><styleUrl>#area</styleUrl></Pair>
        <Pair><key>highlight</key><styleUrl>#line</styleUrl></Pair></StyleMap>
      <Placemark><name>Red</name><styleUrl>#line</styleUrl>
        <LineString><coordinates>1,2 3,4</coordinates></LineString></Placemark>
      <Placemark><name>Blue</name><styleUrl>#area-map</styleUrl>
        <Polygon><outerBoundaryIs><LinearRing><coordinates>1,2 3,4 5,2 1,2</coordinates>
        </LinearRing></outerBoundaryIs></Polygon></Placemark>
      <Placemark><name>Hollow</name><Style><LineStyle><width>1.5</width></LineStyle>
        <PolyStyle><fill>0</fill></PolyStyle></Style>
        <Polygon><outerBoundaryIs><LinearRing><coordinates>1,2 3,4 5,2 1,2</coordinates>
        </LinearRing></outerBoundaryIs></Polygon></Placemark>
    </Document></kml>"#;
    let places = parse_tree(xml, Lang::En).unwrap();
    let paths: Vec<PlacePath> = places.paths(false).map(|(_, path)| path.clone()).collect();
    assert_eq!(paths.len(), 3);
    assert_eq!(
        (paths[0].style.line, paths[0].style.width_points),
        ([255, 0, 0, 255], 4.0)
    );
    assert_eq!(paths[1].style.line, [0, 255, 0, 255]);
    assert_eq!(paths[1].style.fill, [0, 0, 255, 0x7f]);
    // Inline over the defaults: the width only, and no fill.
    assert_eq!(paths[2].style.width_points, 1.5);
    assert_eq!(
        paths[2].style.line,
        globecraft_core::placemark::PathStyle::default().line
    );
    assert_eq!(paths[2].style.fill[3], 0);

    let file = std::env::temp_dir().join(format!(
        "globecraft-kml-paths-{}-{}.kml",
        std::process::id(),
        globecraft_core::math::now_unix()
    ));
    save_kml(file.to_str().unwrap(), &places).unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    let again = load_kml(file.to_str().unwrap(), Lang::En).unwrap();
    std::fs::remove_file(file).unwrap();
    assert!(
        text.contains("<LineString>") && text.contains("<Polygon>"),
        "{text}"
    );
    assert!(text.contains("<color>7fff0000</color>"), "{text}");
    let back: Vec<PlacePath> = again.paths(false).map(|(_, path)| path.clone()).collect();
    assert_eq!(back, paths);
}

#[test]
fn a_polygon_is_filled_on_its_side_of_the_date_line() {
    // An L-shaped (concave) polygon: four triangles of its six points.
    let l = [
        (0.0, 0.0),
        (0.0, 2.0),
        (1.0, 2.0),
        (1.0, 1.0),
        (2.0, 1.0),
        (2.0, 0.0),
    ];
    assert_eq!(fill_triangles(&l, &[]).len(), 4);
    // Across the date line: two triangles covering the 2° square, not the 358° one.
    let across = [(0.0, 179.0), (0.0, -179.0), (1.0, -179.0), (1.0, 179.0)];
    let triangles = fill_triangles(&across, &[]);
    assert_eq!(triangles.len(), 2);
    assert!(fill_triangles(&across[..2], &[]).is_empty());
}

#[test]
fn library_errors_are_typed_and_cdata_is_literal_text() {
    let xml = "<Placemark><description><![CDATA[A &amp; B <b>bold</b>]]></description><Point><coordinates>1,2</coordinates></Point></Placemark>";
    assert_eq!(
        parse_kml(xml, Lang::En).unwrap()[0].desc,
        "A &amp; B <b>bold</b>"
    );
    for xml in [
        "<Placemark><Point><coordinates>bad,2</coordinates></Point></Placemark>",
        "<Placemark><Point><altitudeMode>custom-mode</altitudeMode><coordinates>1,2</coordinates></Point></Placemark>",
    ] {
        assert!(matches!(
            parse_kml(xml, Lang::En),
            Err(crate::Error::Kml(_))
        ));
    }
}

#[test]
fn deep_nesting_is_rejected_and_empty_imports_are_valid() {
    let xml = format!(
        "{}<Placemark><Point><coordinates>1,2</coordinates></Point></Placemark>{}",
        "<Folder>".repeat(150),
        "</Folder>".repeat(150)
    );
    assert!(
        parse_kml(&xml, Lang::En)
            .err()
            .unwrap()
            .to_string()
            .contains("nesting")
    );
    for empty in [
        "",
        "<kml><Document></Document></kml>",
        "<Placemark></Placemark>",
    ] {
        assert!(parse_kml(empty, Lang::En).unwrap().is_empty());
    }
}

#[test]
fn invalid_import_and_export_coordinates_use_shared_validation() {
    for coords in ["0,91", "181,0", "NaN,0"] {
        let xml =
            format!("<Placemark><Point><coordinates>{coords}</coordinates></Point></Placemark>");
        assert!(parse_kml(&xml, Lang::En).is_err(), "{coords}");
    }
    let path = std::env::temp_dir().join(format!(
        "globecraft-invalid-coordinates-{}.kml",
        std::process::id()
    ));
    std::fs::write(&path, "keep original").unwrap();
    let pm = Placemark {
        name: "Invalid".into(),
        desc: String::new(),
        lat: 91.0,
        lon: 0.0,
        ..Default::default()
    };
    assert!(matches!(
        save_kml(path.to_str().unwrap(), &places(&[pm])),
        Err(crate::Error::Coordinates(_))
    ));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "keep original");
    std::fs::remove_file(path).unwrap();
}

#[test]
fn tree_roundtrip_preserves_distinct_folders_visibility_and_empty_groups() {
    let xml = r#"<kml><Document><name>My places</name><description>A &amp; B</description>
      <Folder><name>Asia</name><visibility>0</visibility><Folder><name>Empty</name></Folder>
      <Placemark><name>Peak</name><visibility>1</visibility><Point><coordinates>86,27</coordinates></Point></Placemark></Folder>
      <Folder><name>Asia</name><Placemark><name>Other</name><visibility>0</visibility><Point><coordinates>87,28</coordinates></Point></Placemark></Folder>
    </Document></kml>"#;
    let tree = parse_tree(xml, Lang::En).unwrap();
    assert_eq!(tree.len(), 2);
    assert_eq!(tree.markers(true).count(), 0);
    let PlaceItem::Folder {
        name,
        description,
        children,
        document,
        ..
    } = &tree.roots[0].item
    else {
        panic!("document");
    };
    assert_eq!(name, "My places");
    assert_eq!(description, "A & B");
    assert!(document);
    assert_eq!(children.len(), 2);
    assert!(!children[0].visible);
    assert_ne!(children[0].id(), children[1].id());
    let PlaceItem::Folder {
        children: nested, ..
    } = &children[0].item
    else {
        panic!("folder");
    };
    assert!(matches!(&nested[0].item, PlaceItem::Folder { children, .. } if children.is_empty()));
    let path = std::env::temp_dir().join(format!("globecraft-tree-{}.kml", std::process::id()));
    save_kml(path.to_str().unwrap(), &tree).unwrap();
    let restored = load_kml(path.to_str().unwrap(), Lang::En).unwrap();
    save_kml(path.to_str().unwrap(), &restored).unwrap();
    let serialized = std::fs::read_to_string(&path).unwrap();
    assert_eq!(serialized.matches("<Document").count(), 1);
    let restored = load_kml(path.to_str().unwrap(), Lang::En).unwrap();
    std::fs::remove_file(path).unwrap();
    let PlaceItem::Folder { children, .. } = &restored.roots[0].item else {
        panic!("document");
    };
    assert_eq!(children.len(), 2);
    assert!(!children[0].visible);
    assert_eq!(restored.markers(true).count(), 0);
    assert_eq!(
        restored
            .markers(false)
            .map(|pm| pm.name.as_str())
            .collect::<Vec<_>>(),
        ["Peak", "Other"]
    );
}

#[test]
fn damaged_documents_are_refused_without_panicking() {
    let xml = br#"<?xml version="1.0"?><kml><Document><name>Places</name><Folder><name>A &amp; B</name><Placemark><name>P</name><description><![CDATA[x < y]]></description><Point><coordinates>-46.6,-23.5,10</coordinates></Point></Placemark><Placemark><LineString><coordinates>1,2 3,4</coordinates></LineString></Placemark></Folder></Document></kml>"#;
    let mut inputs = crate::test_inputs::Inputs::new(14);
    for _ in 0..10_000 {
        let damaged = inputs.mutate(xml);
        let _ = parse_tree(&String::from_utf8_lossy(&damaged), Lang::En);
    }
}

#[test]
fn files_in_older_encodings_or_with_a_byte_order_mark_are_read() {
    const BODY: &str = "<kml><Placemark><name>S\u{e3}o Paulo</name><Point><coordinates>-46.6,-23.5</coordinates></Point></Placemark></kml>";
    let latin1: Vec<u8> = BODY.chars().map(|c| c as u8).collect();
    let mut utf8_marked = vec![0xef, 0xbb, 0xbf];
    utf8_marked.extend_from_slice(BODY.as_bytes());
    let utf16 = |big_endian: bool| -> Vec<u8> {
        std::iter::once(0xfeff)
            .chain(BODY.encode_utf16())
            .flat_map(|unit| {
                if big_endian {
                    unit.to_be_bytes()
                } else {
                    unit.to_le_bytes()
                }
            })
            .collect()
    };
    for (label, bytes) in [
        ("UTF-8", BODY.as_bytes().to_vec()),
        ("UTF-8 with a mark", utf8_marked),
        ("Latin-1", latin1),
        ("UTF-16 little-endian", utf16(false)),
        ("UTF-16 big-endian", utf16(true)),
    ] {
        let path = std::env::temp_dir().join(format!(
            "globecraft-encoding-{}-{}.kml",
            std::process::id(),
            label.len()
        ));
        std::fs::write(&path, bytes).unwrap();
        let loaded = load_kml(path.to_str().unwrap(), Lang::En);
        std::fs::remove_file(&path).unwrap();
        let places = loaded.unwrap_or_else(|error| panic!("{label}: {error}"));
        assert_eq!(places.first().unwrap().name, "S\u{e3}o Paulo", "{label}");
    }
}

#[test]
fn a_save_replaces_the_file_whole_and_leaves_nothing_beside_it() {
    let dir = std::env::temp_dir().join(format!("globecraft-kml-save-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("places.kml");
    let mark = |name: &str| Placemark {
        name: name.into(),
        desc: String::new(),
        lat: 1.0,
        lon: 2.0,
        ..Default::default()
    };
    save_kml(path.to_str().unwrap(), &places(&[mark("First")])).unwrap();
    save_kml(path.to_str().unwrap(), &places(&[mark("Second")])).unwrap();
    let names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["places.kml"]);
    let loaded = load_kml(path.to_str().unwrap(), Lang::En).unwrap();
    assert_eq!(loaded.first().unwrap().name, "Second");
    // A place that cannot be written leaves the file as it was.
    let bad = Placemark {
        lat: 95.0,
        ..mark("Bad")
    };
    assert!(save_kml(path.to_str().unwrap(), &places(&[bad])).is_err());
    assert_eq!(
        load_kml(path.to_str().unwrap(), Lang::En)
            .unwrap()
            .first()
            .unwrap()
            .name,
        "Second"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn place_times_are_read_and_written_back() {
    let text = r#"<?xml version="1.0" encoding="UTF-8"?>
<kml xmlns="http://www.opengis.net/kml/2.2"><Document>
  <Placemark><name>Stamp</name><TimeStamp><when>2026-10-20T12:00:00Z</when></TimeStamp>
    <Point><coordinates>130,18,0</coordinates></Point></Placemark>
  <Placemark><name>Span</name><TimeSpan><begin>1997</begin><end>2001-06</end></TimeSpan>
    <Point><coordinates>7.6,45.9,0</coordinates></Point></Placemark>
  <Placemark><name>Open</name><TimeSpan><begin>2026-11-04</begin></TimeSpan>
    <Point><coordinates>0,0,0</coordinates></Point></Placemark>
  <Placemark><name>None</name><Point><coordinates>1,1,0</coordinates></Point></Placemark>
</Document></kml>"#;
    let places = parse_tree(text, Lang::En).unwrap();
    let times: Vec<_> = places.markers(false).map(|pm| pm.time).collect();
    let at = |iso: &str| globecraft_core::time::parse_iso(iso).unwrap();
    assert_eq!(
        times,
        [
            Some(PlaceTime::Stamp(at("2026-10-20T12:00Z"))),
            Some(PlaceTime::Span {
                begin: Some(at("1997-01-01")),
                end: Some(at("2001-06-01")),
            }),
            Some(PlaceTime::Span {
                begin: Some(at("2026-11-04")),
                end: None,
            }),
            None,
        ]
    );
    // Saved and read again: the same times.
    let path = std::env::temp_dir().join(format!("globecraft-timed-{}.kml", std::process::id()));
    save_kml(path.to_str().unwrap(), &places).unwrap();
    let again = load_kml(path.to_str().unwrap(), Lang::En);
    std::fs::remove_file(&path).unwrap();
    let again = again.unwrap();
    let again: Vec<_> = again.markers(false).map(|pm| pm.time).collect();
    assert_eq!(again, times);
}

/// Saved to a file and read again.
fn again(places: &Places, name: &str) -> (String, Places) {
    let file = format!("globecraft-{name}-{}.kml", std::process::id());
    let path = std::env::temp_dir().join(file);
    save_kml(path.to_str().unwrap(), places).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let read = load_kml(path.to_str().unwrap(), Lang::En);
    std::fs::remove_file(&path).unwrap();
    (text, read.unwrap())
}

#[test]
fn icons_and_label_colours_are_read_and_written_back() {
    let xml = r#"<kml><Document>
      <Style id="hut"><IconStyle><scale>1.4</scale><color>ff0000ff</color>
        <Icon><href>https://example.org/hut.png</href></Icon></IconStyle>
        <LabelStyle><color>8000ff00</color><scale>0</scale></LabelStyle></Style>
      <Style id="pin"><IconStyle><Icon>
        <href>http://maps.google.com/mapfiles/kml/pushpin/ylw-pushpin.png</href></Icon></IconStyle></Style>
      <Placemark><name>Hut</name><styleUrl>#hut</styleUrl>
        <Point><coordinates>1,2</coordinates></Point></Placemark>
      <Placemark><name>Own</name><styleUrl>#hut</styleUrl>
        <Style><LabelStyle><scale>2</scale></LabelStyle></Style>
        <Point><coordinates>1,2</coordinates></Point></Placemark>
      <Placemark><name>Pin</name><styleUrl>#pin</styleUrl>
        <Point><coordinates>1,2</coordinates></Point></Placemark>
    </Document></kml>"#;
    let places = parse_tree(xml, Lang::En).unwrap();
    let styles =
        |places: &Places| -> Vec<_> { places.markers(false).map(|pm| pm.style.clone()).collect() };
    let read = styles(&places);
    let hut = globecraft_core::placemark::MarkerStyle {
        icon: Some("https://example.org/hut.png".into()),
        color: Some([255, 0, 0, 255]),
        scale: 1.4,
        label: [0, 255, 0, 128],
        label_scale: 0.0,
    };
    let mut own = hut.clone();
    own.label_scale = 2.0;
    assert_eq!(read, [hut, own, Default::default()]);
    let (text, back) = again(&places, "icons");
    assert_eq!(styles(&back), read);
    // A place that looks as usual says nothing of it.
    assert_eq!(text.matches("<IconStyle>").count(), 2, "{text}");
}

#[test]
fn several_shapes_and_holes_are_kept() {
    let ring = |from: f64, to: f64| {
        format!(
            "<LinearRing><coordinates>{from},{from} {to},{from} {to},{to} {from},{to} {from},{from}</coordinates></LinearRing>"
        )
    };
    let xml = format!(
        "<kml><Document><Placemark><name>Park</name><description>Two parts</description>
          <visibility>0</visibility><MultiGeometry>
            <Point><coordinates>5,5</coordinates></Point>
            <Polygon><outerBoundaryIs>{}</outerBoundaryIs><innerBoundaryIs>{}</innerBoundaryIs></Polygon>
          </MultiGeometry></Placemark></Document></kml>",
        ring(0.0, 10.0),
        ring(4.0, 6.0),
    );
    let places = parse_tree(&xml, Lang::En).unwrap();
    let park = places.find_by_name("Park").unwrap();
    assert!(
        !park.visible
            && matches!(&park.item, PlaceItem::Folder { description, .. } if description == "Two parts")
    );
    let (_, back) = again(&places, "holes");
    for places in [&places, &back] {
        assert_eq!(places.markers(false).count(), 1);
        let (_, area) = places.paths(false).next().unwrap();
        assert_eq!((area.name.as_str(), area.points.len()), ("Park 2", 4));
        assert_eq!(
            area.holes,
            [vec![(4.0, 4.0), (4.0, 6.0), (6.0, 6.0), (6.0, 4.0)]]
        );
        // The corners of the hole take part, and nothing is filled inside it.
        let all: Vec<_> = area.points.iter().chain(&area.holes[0]).collect();
        let triangles = fill_triangles(&area.points, &area.holes);
        let filled: f64 = triangles
            .iter()
            .map(|corners| {
                let [a, b, c] = corners.map(|corner| *all[corner]);
                ((b.0 - a.0) * (c.1 - a.1) - (c.0 - a.0) * (b.1 - a.1)).abs() / 2.0
            })
            .sum();
        assert!((filled - 96.0).abs() < 1e-9, "{filled}");
    }
}

#[test]
fn recorded_tracks_keep_their_times() {
    let xml = r#"<kml xmlns="http://www.opengis.net/kml/2.2"
        xmlns:gx="http://www.google.com/kml/ext/2.2"><Document>
      <Placemark><name>Walk</name><gx:Track>
        <when>2026-08-01T10:00:00Z</when><when>2026-08-01T10:10:00Z</when>
        <gx:coord>8 46 500</gx:coord><gx:coord>8.1 46 510</gx:coord></gx:Track></Placemark>
      <Placemark><name>No times</name><gx:MultiTrack><gx:Track>
        <gx:coord>1 2</gx:coord><gx:coord>3 4</gx:coord></gx:Track></gx:MultiTrack></Placemark>
    </Document></kml>"#;
    let places = parse_tree(xml, Lang::En).unwrap();
    let (_, back) = again(&places, "track");
    for places in [&places, &back] {
        let paths: Vec<_> = places.paths(false).map(|(_, path)| path).collect();
        let start = globecraft_core::time::parse_iso("2026-08-01T10:00Z").unwrap();
        assert_eq!(paths[0].times, [start, start + 600.0]);
        assert_eq!(paths[0].points, [(46.0, 8.0), (46.0, 8.1)]);
        assert_eq!(paths[1].times, [0.0; 0]);
        assert_eq!(paths[1].points, [(2.0, 1.0), (4.0, 3.0)]);
    }
}

#[test]
fn places_stay_on_their_world_and_their_data_are_told() {
    use globecraft_core::body::Body;
    // Google Earth's form: the whole file is of Mars.
    let xml = r#"<kml hint="target=mars"><Placemark><name>Gale</name>
      <ExtendedData><Data name="Depth"><value>5 km</value></Data>
        <SchemaData><SimpleData name="Rover">Curiosity</SimpleData></SchemaData></ExtendedData>
      <Point><coordinates>137.4,-4.6</coordinates></Point></Placemark></kml>"#;
    let mut places = parse_tree(xml, Lang::En).unwrap();
    let marker = |places: &Places, world| {
        let found = places.markers_on(world).next();
        found.map(|(_, pm)| pm.desc.clone())
    };
    assert_eq!(
        marker(&places, Body::Mars).as_deref(),
        Some("Depth: 5 km\nRover: Curiosity")
    );
    let (text, back) = again(&places, "mars");
    assert!(text.contains(r#"hint="target=mars""#), "{text}");
    assert!(marker(&back, Body::Mars).is_some());
    // With a place on the Earth beside it, each says where it is.
    places.push(Placemark {
        name: "Home".into(),
        ..Default::default()
    });
    let (text, back) = again(&places, "two-worlds");
    assert!(!text.contains("hint="), "{text}");
    assert!(marker(&back, Body::Mars).is_some() && marker(&back, Body::Earth).is_some());
}

#[test]
fn what_a_file_holds_besides_its_places_is_told_by_name() {
    let text = r#"<kml><Document><name>Mine</name>
        <Placemark><name>Here</name><Point><coordinates>11,50</coordinates></Point></Placemark>
        <Placemark><name>Church</name><Model><Location><longitude>11</longitude>
            <latitude>50</latitude></Location><Link><href>church.dae</href></Link></Model></Placemark>
        <Folder><name>Views</name>
            <PhotoOverlay><name>The valley</name><Icon><href>v/$[level]/$[x]_$[y].jpg</href></Icon></PhotoOverlay>
            <ScreenOverlay><name>Legend</name></ScreenOverlay>
            <Placemark><name>A note</name><description>No place</description></Placemark>
            <Placemark><name>Off the map</name><Point><coordinates>0,91</coordinates></Point></Placemark>
        </Folder></Document></kml>"#;
    let (places, left_out) = read_tree(text, Lang::En).unwrap();
    assert_eq!(places.len(), 1);
    assert_eq!(places.models_on(Body::Earth).count(), 1);
    let told: Vec<(Why, &str)> = (left_out.iter())
        .map(|entry| (entry.why, entry.name.as_str()))
        .collect();
    assert_eq!(
        told,
        [
            (Why::PhotoOverlay, "The valley"),
            (Why::Broken, "Legend"),
            (Why::NoPlace, "A note"),
            (Why::Broken, "Off the map"),
        ]
    );
}
