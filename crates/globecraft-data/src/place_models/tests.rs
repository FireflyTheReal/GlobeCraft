use super::*;
use crate::kml::{load_kml, save_kml};
use globecraft_core::language::Lang;
use globecraft_core::placemark::{PlaceItem, PlaceNode, Places};

/// A house as SketchUp writes one: inches, z up, a red wall 100 by 50 with a photograph
/// from the material's sampler, and a polygon roof placed by its node.
const HOUSE: &str = r##"<?xml version="1.0"?><COLLADA xmlns="http://www.collada.org/2005/11/COLLADASchema" version="1.4.1">
<asset><unit meter="0.5" name="half"/><up_axis>Z_UP</up_axis></asset>
<library_images><image id="brick" name="brick"><init_from>../images/brick%20wall.png</init_from></image></library_images>
<library_effects>
 <effect id="brick-effect"><profile_COMMON>
  <newparam sid="s1"><surface type="2D"><init_from>brick</init_from></surface></newparam>
  <newparam sid="s2"><sampler2D><source>s1</source></sampler2D></newparam>
  <technique sid="COMMON"><lambert><diffuse><texture texture="s2" texcoord="UVSET0"/></diffuse></lambert></technique>
 </profile_COMMON></effect>
 <effect id="red-effect"><profile_COMMON><technique sid="COMMON"><phong><diffuse><color>1 0 0.5 1</color></diffuse></phong></technique></profile_COMMON></effect>
</library_effects>
<library_materials>
 <material id="brick-material"><instance_effect url="#brick-effect"/></material>
 <material id="red-material"><instance_effect url="#red-effect"/></material>
</library_materials>
<library_geometries>
 <geometry id="wall"><mesh>
  <source id="wall-p"><float_array id="wall-pa" count="12">0 0 0 10 0 0 10 0 4 0 0 4</float_array><technique_common><accessor source="#wall-pa" count="4" stride="3"/></technique_common></source>
  <source id="wall-t"><float_array id="wall-ta" count="8">0 0 5 0 5 2 0 2</float_array><technique_common><accessor source="#wall-ta" count="4" stride="2"/></technique_common></source>
  <vertices id="wall-v"><input semantic="POSITION" source="#wall-p"/></vertices>
  <triangles count="2" material="M1"><input offset="0" semantic="VERTEX" source="#wall-v"/><input offset="1" semantic="TEXCOORD" source="#wall-t" set="0"/><p>0 0 1 1 2 2 0 0 2 2 3 3</p></triangles>
 </mesh></geometry>
 <geometry id="roof"><mesh>
  <source id="roof-p"><float_array id="roof-pa" count="18">0 0 0 4 0 0 4 4 0 2 4 0 2 2 0 0 2 0</float_array><technique_common><accessor source="#roof-pa" count="6" stride="3"/></technique_common></source>
  <vertices id="roof-v"><input semantic="POSITION" source="#roof-p"/></vertices>
  <polylist count="1" material="red-material"><input offset="0" semantic="VERTEX" source="#roof-v"/><vcount>6</vcount><p>0 1 2 3 4 5</p></polylist>
 </mesh></geometry>
</library_geometries>
<library_nodes><node id="top"><instance_geometry url="#roof"/></node></library_nodes>
<library_visual_scenes><visual_scene id="scene"><node>
 <instance_geometry url="#wall"><bind_material><technique_common><instance_material symbol="M1" target="#brick-material"/></technique_common></bind_material></instance_geometry>
 <node><matrix>1 0 0 0 0 1 0 0 0 0 1 4 0 0 0 1</matrix><instance_node url="#top"/></node>
</node></visual_scene></library_visual_scenes>
<scene><instance_visual_scene url="#scene"/></scene></COLLADA>"##;

fn folder(name: &str) -> std::path::PathBuf {
    let folder = std::env::temp_dir().join(format!("gc-model-{name}-{}", std::process::id()));
    std::fs::create_dir_all(folder.join("models")).unwrap();
    std::fs::create_dir_all(folder.join("images")).unwrap();
    std::fs::write(folder.join("models/house.dae"), HOUSE).unwrap();
    image::RgbImage::from_pixel(8, 8, image::Rgb([200, 100, 50]))
        .save(folder.join("images/brick wall.png"))
        .unwrap();
    folder
}

fn run<T>(future: impl Future<Output = T>) -> T {
    (tokio::runtime::Builder::new_multi_thread().enable_all())
        .build()
        .unwrap()
        .block_on(future)
}

#[test]
fn a_collada_house_has_its_size_its_colours_and_its_picture() {
    let parts = collada::read(HOUSE).unwrap();
    assert_eq!(parts.len(), 2);
    let [wall, roof] = &parts[..] else { panic!() };
    // Half a metre a unit.
    assert_eq!(wall.points[2], DVec3::new(5.0, 0.0, 2.0));
    assert_eq!(wall.triangles.len(), 2);
    assert_eq!(
        wall.material.picture,
        Some(Picture::Named("../images/brick%20wall.png".into()))
    );
    // It is repeated five times along, and stands upright.
    assert_eq!(wall.places[1], [5.0, 1.0]);
    assert_eq!(roof.material.colour, [1.0, 0.0, 0.5]);
    // The L of the roof as four triangles of its own area, on top of the wall.
    let area: f64 = (roof.triangles.iter())
        .map(|t| {
            let [a, b, c] = t.map(|i| roof.points[i]);
            0.5 * (b - a).cross(c - a).length()
        })
        .sum();
    assert_eq!((roof.triangles.len(), area), (4, 3.0));
    assert!(roof.points.iter().all(|p| p.z == 2.0));
    // With y up (and without a word on it) the wall lies on its back.
    let lying = collada::read(&HOUSE.replace("Z_UP", "Y_UP")).unwrap();
    assert_eq!(lying[0].points[2], DVec3::new(5.0, -2.0, 0.0));
}

#[test]
fn broken_colladas_are_refused_without_harm() {
    for length in (0..HOUSE.len()).step_by(37) {
        let _ = collada::read(&HOUSE[..length]);
    }
    assert!(collada::read("<kml/>").is_err());
    // A node that holds itself.
    let endless = HOUSE.replace(
        r##"<node id="top"><instance_geometry url="#roof"/></node>"##,
        r##"<node id="top"><instance_node url="#top"/></node>"##,
    );
    assert!(collada::read(&endless).is_err());
    let far = HOUSE.replace("<p>0 0 1 1 2 2 0 0 2 2 3 3</p>", "<p>9 9 99 1 2 2</p>");
    assert_eq!(collada::read(&far).unwrap().len(), 2);
}

#[test]
fn a_model_stands_in_tiles_of_one_picture_each() {
    let folder = folder("stand");
    let place = PlaceModel {
        href: folder.join("models/house.dae").to_string_lossy().into(),
        lat: 50.9,
        lon: 11.6,
        heading_deg: 90.0,
        ..Default::default()
    };
    let shape = run(load(place.clone())).unwrap();
    assert_eq!((shape.missing, shape.triangles()), (0, 6));
    let tiles = shape.stand(&place);
    let [wall, roof] = &tiles[..] else {
        panic!("{}", tiles.len())
    };
    assert!(wall.facade.as_ref().is_some_and(|facade| facade.repeats));
    assert!(roof.facade.is_none());
    let building = &roof.buildings[0];
    assert_eq!(building.faces[0].colour, Some([1.0, 0.0, 0.5]));
    // The roof's points count from the whole house's lowest.
    assert!(building.points.iter().all(|point| point[2] == 2.0));
    assert_eq!((building.height_m, building.radius_m), (2.0, 5.0));
    // Its 5 m of wall now go south.
    let south = wall.buildings[0]
        .points
        .iter()
        .map(|p| p[1])
        .fold(0.0, f32::min);
    assert!((south + 5.0).abs() < 1e-5);
    // On the ground the map's block gives way, in the air it stays.
    let covers = |tiles: &[Arc<ModelTile>]| tiles.iter().any(|tile| tile.covers(50.9, 11.6));
    assert!(covers(&tiles));
    let flying = PlaceModel {
        height_m: 80.0,
        from: HeightFrom::Ground,
        ..place.clone()
    };
    let aloft = shape.stand(&flying);
    assert!(!covers(&aloft));
    assert_eq!(aloft[0].buildings[0].stands, Stands::Over(80.0));
    // A missing picture leaves a wall in its colour.
    std::fs::remove_file(folder.join("images/brick wall.png")).unwrap();
    let bare = run(load(place.clone())).unwrap();
    assert_eq!((bare.missing, bare.stand(&place).len()), (1, 1));
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_model_travels_in_a_kmz_with_its_pictures() {
    let folder = folder("kmz");
    let place = PlaceModel {
        name: "House".into(),
        href: folder.join("models/house.dae").to_string_lossy().into(),
        lat: 50.9,
        lon: 11.6,
        height_m: 12.5,
        from: HeightFrom::Sea,
        heading_deg: 30.0,
        scale: [2.0, 2.0, 3.0],
        ..Default::default()
    };
    let places = Places {
        roots: vec![PlaceNode::model(place.clone())],
    };
    let kmz = folder.join("house.kmz");
    save_kml(kmz.to_str().unwrap(), &places).unwrap();
    std::fs::remove_dir_all(folder.join("models")).unwrap();
    std::fs::remove_dir_all(folder.join("images")).unwrap();
    let back = load_kml(kmz.to_str().unwrap(), Lang::En).unwrap();
    let found = back.models_on(globecraft_core::body::Body::Earth).next();
    let found = found.unwrap().1.clone();
    assert!(found.href.contains(".kmz#files/"), "{}", found.href);
    assert_eq!(
        PlaceModel {
            href: place.href.clone(),
            pictures: Vec::new(),
            ..found.clone()
        },
        place
    );
    let shape = run(load(found)).unwrap();
    assert_eq!((shape.missing, shape.triangles()), (0, 6));
    // The archive itself opens as a model, too.
    let whole = PlaceModel {
        href: kmz.to_string_lossy().into(),
        ..Default::default()
    };
    assert_eq!(run(load(whole)).unwrap().triangles(), 6);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_binary_gltf_brings_its_colours() {
    let json = br#"{"asset":{"version":"2.0"},"nodes":[{"mesh":0}],"meshes":[{"primitives":[{"attributes":{"POSITION":0},"material":0}]}],
        "materials":[{"pbrMetallicRoughness":{"baseColorFactor":[1.0,0.21404114,0.0,1.0]}}],
        "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}],"bufferViews":[{"buffer":0,"byteLength":36}],"buffers":[{"byteLength":36}]}"#;
    let mut json = json.to_vec();
    json.resize(json.len().next_multiple_of(4), b' ');
    let corners: [f32; 9] = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 2.0, 0.0];
    let bin: Vec<u8> = corners.iter().flat_map(|v| v.to_le_bytes()).collect();
    let mut glb = b"glTF".to_vec();
    glb.extend(2_u32.to_le_bytes());
    glb.extend((28 + json.len() as u32 + 36).to_le_bytes());
    for (kind, chunk) in [(b"JSON", &json), (b"BIN\0", &bin)] {
        glb.extend((chunk.len() as u32).to_le_bytes());
        glb.extend(kind);
        glb.extend(chunk);
    }
    let (parts, _) = read(&glb).unwrap();
    // Its y is up.
    assert_eq!(parts[0].points[2], DVec3::new(0.0, 0.0, 2.0));
    let [r, g, b] = parts[0].material.colour;
    assert!((r - 1.0).abs() < 1e-3 && (g - 0.5).abs() < 1e-3 && b == 0.0);
}

#[test]
fn kml_models_photos_and_screen_pictures_come_back() {
    use globecraft_core::placemark::{Along, PhotoShape};
    let kml = r#"<kml xmlns="http://www.opengis.net/kml/2.2"><Document>
      <Placemark><name>House</name><Model id="m"><altitudeMode>relativeToGround</altitudeMode>
        <Location><longitude>11.6</longitude><latitude>50.9</latitude><altitude>3</altitude></Location>
        <Orientation><heading>45</heading><tilt>0</tilt><roll>0</roll></Orientation>
        <Scale><x>1</x><y>1</y><z>2</z></Scale><Link><href>https://example.org/house.dae</href></Link>
        <ResourceMap><Alias><targetHref>https://example.org/a.jpg</targetHref><sourceHref>a.jpg</sourceHref></Alias></ResourceMap>
      </Model></Placemark>
      <PhotoOverlay><name>View</name><Camera><longitude>8</longitude><latitude>46</latitude><altitude>20</altitude><heading>120</heading><tilt>90</tilt></Camera>
        <Icon><href>https://example.org/view.jpg</href></Icon>
        <ViewVolume><leftFov>-30</leftFov><rightFov>30</rightFov><bottomFov>-20</bottomFov><topFov>20</topFov><near>50</near></ViewVolume></PhotoOverlay>
      <PhotoOverlay><name>Huge</name><Icon><href>x/$[level]/$[x]/$[y].jpg</href></Icon></PhotoOverlay>
      <ScreenOverlay><name>Logo</name><visibility>0</visibility><Icon><href>https://example.org/logo.png</href></Icon>
        <overlayXY x="0" y="1" xunits="fraction" yunits="fraction"/><screenXY x="10" y="0.98" xunits="pixels" yunits="fraction"/>
        <size x="0" y="0.1" xunits="fraction" yunits="fraction"/></ScreenOverlay>
    </Document></kml>"#;
    let file = std::env::temp_dir().join(format!("gc-stand-{}.kml", std::process::id()));
    std::fs::write(&file, kml).unwrap();
    let path = file.to_str().unwrap();
    let (places, left_out) = crate::kml::read_kml(path, Lang::En).unwrap();
    assert_eq!(left_out.len(), 1);
    assert_eq!(left_out[0].name, "Huge");
    let check = |places: &Places| {
        let earth = globecraft_core::body::Body::Earth;
        let (_, model) = places.models_on(earth).next().unwrap();
        assert_eq!((model.name.as_str(), model.height_m), ("House", 3.0));
        assert_eq!(model.pictures[0].0, "a.jpg");
        assert_eq!((model.heading_deg, model.scale), (45.0, [1.0, 1.0, 2.0]));
        let view = places.markers(false).next().unwrap();
        let photo = view.photo.as_ref().unwrap();
        assert_eq!((view.lat, view.lon, photo.heading_deg), (46.0, 8.0, 120.0));
        assert_eq!(
            (photo.width_deg(), photo.shape),
            (Some(60.0), PhotoShape::Rectangle)
        );
        let mut logos = Vec::new();
        places.walk(|_, node| {
            if let PlaceItem::Screen(picture) = &node.item {
                logos.push((picture.clone(), node.visible));
            }
        });
        let [(logo, visible)] = &logos[..] else {
            panic!()
        };
        assert!(!visible);
        assert_eq!(logo.screen, [Along::Pixels(10.0), Along::Share(0.98)]);
        assert_eq!(logo.size, [Along::Share(0.0), Along::Share(0.1)]);
    };
    check(&places);
    save_kml(path, &places).unwrap();
    check(&load_kml(path, Lang::En).unwrap());
    std::fs::remove_file(file).unwrap();
}
