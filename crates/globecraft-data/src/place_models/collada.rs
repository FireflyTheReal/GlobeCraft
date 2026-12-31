//! COLLADA (`.dae`), the format of the models in Google Earth's files, as SketchUp and
//! others write it: triangles, polygons and strips, placed by the scene's nodes, in the
//! plain colour or picture of their material. Joints, animations and light are left out.
use super::xml::{self, Node};
use super::{Material, Part, Picture, room};
use glam::{DMat4, DQuat, DVec3};
use std::collections::HashMap;

/// Nodes within nodes deeper than this, and more of them than this, are no model.
const MAX_NODE_DEPTH: usize = 64;
const MAX_NODES: usize = 100_000;

struct Document<'a> {
    root: &'a Node,
    ids: HashMap<&'a str, &'a Node>,
}

/// What a node puts where: the names of a geometry's materials and what they are.
type Bound<'a> = HashMap<&'a str, &'a str>;

/// The parts of the model in `text`, in metres east, north and up.
pub(super) fn read(text: &str) -> Result<Vec<Part>, crate::Error> {
    let root = xml::read(text)?;
    if root.name != "COLLADA" {
        return Err(crate::Error::msg("the model's file is no COLLADA file"));
    }
    let mut ids = HashMap::new();
    root.by_id(&mut ids);
    let document = Document { root: &root, ids };
    let mut out = Vec::new();
    let place = document.axes();
    if let Some(scene) = document.scene() {
        let mut nodes = 0;
        for node in scene.all("node") {
            document.node(node, place, 0, &mut nodes, &mut out)?;
        }
    }
    if out.is_empty() {
        // Without a scene: the geometries as they are.
        let mut geometries = Vec::new();
        root.named("geometry", &mut geometries);
        for geometry in geometries {
            document.geometry(geometry, place, &Bound::new(), &mut out)?;
        }
    }
    Ok(out)
}

/// A reference within the file: `#id`.
fn local(url: &str) -> &str {
    url.trim().trim_start_matches('#')
}

impl<'a> Document<'a> {
    fn find(&self, url: &str) -> Option<&'a Node> {
        self.ids.get(local(url)).copied()
    }

    /// From the file's axes and measure to metres east, north and up.
    fn axes(&self) -> DMat4 {
        let asset = self.root.child("asset");
        let metres = asset
            .and_then(|asset| asset.child("unit")?.attribute("meter")?.parse::<f64>().ok())
            .filter(|metres| metres.is_finite() && *metres > 0.0)
            .unwrap_or(1.0);
        let up = asset.and_then(|asset| asset.child("up_axis"));
        let turned = match up.map_or("Y_UP", |up| up.text.trim()) {
            "Z_UP" => DMat4::IDENTITY,
            "X_UP" => DMat4::from_cols(
                DVec3::Z.extend(0.0),
                (-DVec3::X).extend(0.0),
                (-DVec3::Y).extend(0.0),
                glam::DVec4::W,
            ),
            _ => super::Y_UP,
        };
        turned * DMat4::from_scale(DVec3::splat(metres))
    }

    fn scene(&self) -> Option<&'a Node> {
        let shown = self.root.at(&["scene", "instance_visual_scene"]);
        shown
            .and_then(|shown| self.find(shown.attribute("url")?))
            .or_else(|| self.root.at(&["library_visual_scenes", "visual_scene"]))
    }

    fn node(
        &self,
        node: &'a Node,
        parent: DMat4,
        depth: usize,
        count: &mut usize,
        out: &mut Vec<Part>,
    ) -> Result<(), crate::Error> {
        *count += 1;
        if depth > MAX_NODE_DEPTH || *count > MAX_NODES {
            return Err(crate::Error::msg(
                "the model's parts are nested past reason",
            ));
        }
        let place = node.children.iter().fold(parent, |place, step| {
            let n: Vec<f64> = step.numbers();
            match (step.name.as_str(), n.as_slice()) {
                ("matrix", n) if n.len() == 16 => place * DMat4::from_cols_slice(n).transpose(),
                ("translate", &[x, y, z]) => place * DMat4::from_translation(DVec3::new(x, y, z)),
                ("scale", &[x, y, z]) => place * DMat4::from_scale(DVec3::new(x, y, z)),
                ("rotate", &[x, y, z, degrees]) => {
                    let axis = DVec3::new(x, y, z).normalize_or(DVec3::Z);
                    place * DMat4::from_quat(DQuat::from_axis_angle(axis, degrees.to_radians()))
                }
                _ => place,
            }
        });
        for child in &node.children {
            let there = child.attribute("url").and_then(|url| self.find(url));
            match (child.name.as_str(), there) {
                ("node", _) => self.node(child, place, depth + 1, count, out)?,
                ("instance_node", Some(there)) => self.node(there, place, depth + 1, count, out)?,
                ("instance_geometry", Some(there)) => {
                    let mut named = Vec::new();
                    child.named("instance_material", &mut named);
                    let bound = (named.iter())
                        .filter_map(|bind| {
                            Some((bind.attribute("symbol")?, bind.attribute("target")?))
                        })
                        .collect();
                    self.geometry(there, place, &bound, out)?;
                }
                // A body on joints stands as it was modelled.
                ("instance_controller", Some(there)) => {
                    let skin = there
                        .child("skin")
                        .and_then(|skin| skin.attribute("source"));
                    if let Some(geometry) = skin.and_then(|source| self.find(source)) {
                        self.geometry(geometry, place, &Bound::new(), out)?;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn geometry(
        &self,
        geometry: &'a Node,
        place: DMat4,
        bound: &Bound<'_>,
        out: &mut Vec<Part>,
    ) -> Result<(), crate::Error> {
        let Some(mesh) = geometry.child("mesh") else {
            return Ok(());
        };
        for shapes in &mesh.children {
            let kind = shapes.name.as_str();
            if !matches!(
                kind,
                "triangles" | "polylist" | "polygons" | "tristrips" | "trifans"
            ) {
                continue;
            }
            let Some(corners) = Corners::of(self, shapes) else {
                continue;
            };
            let symbol = shapes.attribute("material").unwrap_or_default();
            let mut part = Part {
                material: self.material(bound.get(symbol).copied().unwrap_or(symbol)),
                ..Part::default()
            };
            let lists: Vec<Vec<usize>> = if kind == "polygons" {
                // One with holes gives its outline.
                let mut lists = Vec::new();
                shapes.named("p", &mut lists);
                lists.into_iter().map(Node::numbers).collect()
            } else {
                shapes.all("p").map(Node::numbers).collect()
            };
            let counts: Vec<usize> = shapes.child("vcount").map_or(Vec::new(), Node::numbers);
            for list in lists {
                // Its corners as they are placed, each with its place on the picture.
                let first = part.points.len();
                for corner in list.chunks_exact(corners.step) {
                    let (point, at) = corners.corner(corner);
                    part.points.push(place.transform_point3(point));
                    part.places.push(at);
                }
                let last = part.points.len();
                room(last)?;
                match kind {
                    "triangles" => {
                        let threes = (first..last).step_by(3).filter(|at| at + 3 <= last);
                        (part.triangles).extend(threes.map(|a| [a, a + 1, a + 2]));
                    }
                    "tristrips" => {
                        (part.triangles).extend((first..last.saturating_sub(2)).map(|a| {
                            let odd = (a - first) % 2;
                            [a, a + 1 + odd, a + 2 - odd]
                        }));
                    }
                    "trifans" => (part.triangles)
                        .extend((first + 1..last.saturating_sub(1)).map(|a| [first, a, a + 1])),
                    "polylist" => {
                        let mut from = first;
                        for &count in &counts {
                            let Some(to) = from.checked_add(count).filter(|to| *to <= last) else {
                                break;
                            };
                            polygon(&part.points, from..to, &mut part.triangles);
                            from = to;
                        }
                    }
                    _ => polygon(&part.points, first..last, &mut part.triangles),
                }
            }
            if corners.places.is_none() {
                part.places.clear();
                part.material.picture = None;
            }
            if !part.triangles.is_empty() {
                out.push(part);
            }
        }
        Ok(())
    }

    /// The colour and the picture of the material `name`.
    fn material(&self, name: &str) -> Material {
        let mut out = Material::default();
        let Some(material) = self.find(name) else {
            return out;
        };
        let effect = (material.child("instance_effect"))
            .and_then(|effect| self.find(effect.attribute("url")?));
        let Some(profile) = effect.and_then(|effect| effect.child("profile_COMMON")) else {
            return out;
        };
        let Some(shading) = profile.child("technique").and_then(|technique| {
            ["phong", "lambert", "blinn", "constant"]
                .iter()
                .find_map(|kind| technique.child(kind))
        }) else {
            return out;
        };
        let shown = (shading.child("diffuse")).or_else(|| shading.child("emission"));
        let Some(shown) = shown else {
            return out;
        };
        if let Some(&[r, g, b]) = shown
            .child("color")
            .map(Node::numbers::<f32>)
            .as_deref()
            .and_then(|rgba| rgba.first_chunk())
        {
            out.colour = [r, g, b].map(|v| v.clamp(0.0, 1.0));
        }
        if let Some(texture) = shown.child("texture").and_then(|t| t.attribute("texture")) {
            out.picture = (self.picture(profile, texture)).map(Picture::Named);
        }
        out
    }

    /// The file of the picture an effect calls `name`: through its sampler and surface,
    /// or by its own id.
    fn picture(&self, profile: &'a Node, name: &str) -> Option<String> {
        let parameter = |name: &str| {
            (profile.all("newparam")).find(|parameter| parameter.attribute("sid") == Some(name))
        };
        let sampler = parameter(name).and_then(|parameter| parameter.child("sampler2D"));
        let image = match sampler {
            Some(sampler) => {
                let newer = sampler
                    .child("instance_image")
                    .and_then(|image| image.attribute("url"));
                match newer {
                    Some(url) => self.find(url),
                    None => {
                        let surface = parameter(sampler.child("source")?.text.trim())?;
                        self.find(&surface.at(&["surface", "init_from"])?.text)
                    }
                }
            }
            None => self.find(name),
        }?;
        let from = image.child("init_from")?;
        let file = from.child("ref").unwrap_or(from).text.trim();
        (!file.is_empty()).then(|| file.to_owned())
    }
}

/// Values of a `source`, `size` to an element.
struct Source {
    values: Vec<f64>,
    step: usize,
    from: usize,
}

impl Source {
    fn of(document: &Document<'_>, url: &str) -> Option<Self> {
        let source = document.find(url)?;
        let accessor = source.at(&["technique_common", "accessor"]);
        let number = |name: &str| accessor?.attribute(name)?.parse::<usize>().ok();
        Some(Self {
            values: source.child("float_array")?.numbers(),
            step: number("stride").unwrap_or(3).max(1),
            from: number("offset").unwrap_or(0),
        })
    }

    fn get<const N: usize>(&self, index: usize) -> Option<[f64; N]> {
        let at = self.from.checked_add(index.checked_mul(self.step)?)?;
        self.values.get(at..)?.first_chunk().copied()
    }
}

/// How the numbers of a list of shapes name corners.
struct Corners {
    /// Numbers to a corner.
    step: usize,
    points: Source,
    point_at: usize,
    places: Option<(Source, usize)>,
}

impl Corners {
    fn of(document: &Document<'_>, shapes: &Node) -> Option<Self> {
        let inputs: Vec<(&str, usize, &str)> = (shapes.all("input"))
            .filter_map(|input| {
                Some((
                    input.attribute("semantic")?,
                    input.attribute("offset")?.parse().ok()?,
                    input.attribute("source")?,
                ))
            })
            .collect();
        let step = inputs.iter().map(|(_, offset, _)| offset + 1).max()?;
        let named = |semantic: &str| inputs.iter().find(|(kind, _, _)| *kind == semantic);
        let &(_, point_at, vertices) = named("VERTEX")?;
        let vertices = document.find(vertices)?;
        let of_vertices = |semantic: &str| {
            (vertices.all("input"))
                .find(|input| input.attribute("semantic") == Some(semantic))
                .and_then(|input| Source::of(document, input.attribute("source")?))
        };
        let places = match named("TEXCOORD") {
            Some(&(_, offset, source)) => Source::of(document, source).map(|s| (s, offset)),
            None => of_vertices("TEXCOORD").map(|source| (source, point_at)),
        };
        Some(Self {
            step,
            points: of_vertices("POSITION")?,
            point_at,
            places,
        })
    }

    /// Its point, and its place on the picture from the left and the top.
    fn corner(&self, numbers: &[usize]) -> (DVec3, [f32; 2]) {
        let point = self.points.get::<3>(numbers[self.point_at]);
        let at = (self.places.as_ref())
            .and_then(|(places, offset)| places.get::<2>(numbers[*offset]))
            .map_or([0.0; 2], |[x, y]| [x as f32, 1.0 - y as f32]);
        (point.map_or(DVec3::NAN, DVec3::from_array), at)
    }
}

/// The polygon of the corners `range` as triangles, on the plane it lies nearest to.
fn polygon(points: &[DVec3], range: std::ops::Range<usize>, out: &mut Vec<[usize; 3]>) {
    let corners = &points[range.clone()];
    if corners.len() <= 3 {
        if corners.len() == 3 {
            out.push([range.start, range.start + 1, range.start + 2]);
        }
        return;
    }
    let next = corners.iter().cycle().skip(1);
    let normal: DVec3 = (corners.iter().zip(next))
        .map(|(a, b)| (*a - corners[0]).cross(*b - corners[0]))
        .sum();
    let size = normal.abs();
    // Seen along its normal's longest part, so that it keeps its shape.
    let flat = |p: &DVec3| -> [f64; 2] {
        if size.z >= size.x && size.z >= size.y {
            [p.x, p.y]
        } else if size.x >= size.y {
            [p.y, p.z]
        } else {
            [p.z, p.x]
        }
    };
    let mut cut: Vec<u32> = Vec::new();
    earcut::Earcut::new().earcut(corners.iter().map(flat), &[], &mut cut);
    let threes = cut.as_chunks::<3>().0;
    out.extend(threes.iter().map(|t| t.map(|i| range.start + i as usize)));
}
