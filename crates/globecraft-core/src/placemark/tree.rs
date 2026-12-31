//! Editable place hierarchy. IDs are session-local and survive moves and snapshots.
use super::{GroundOverlay, NetworkLink, PlaceModel, PlacePath, Placemark, ScreenPicture};
use crate::body::Body;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug, PartialEq)]
pub enum PlaceItem {
    Folder {
        name: String,
        description: String,
        document: bool,
        children: Vec<PlaceNode>,
        /// A network link's (E6): its children are what the link last loaded, never
        /// saved; only the link is.
        link: Option<NetworkLink>,
    },
    Marker(Placemark),
    /// A path or polygon (E4).
    Path(PlacePath),
    /// A tour (E2).
    Tour(crate::tour::Tour),
    /// A picture on the ground (E5).
    Overlay(GroundOverlay),
    /// A 3D model.
    Model(PlaceModel),
    /// A picture that stays on the screen.
    Screen(ScreenPicture),
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlaceNode {
    id: u64,
    pub visible: bool,
    /// The world a placemark, a path or a picture lies on; a folder holds any.
    pub world: Body,
    pub item: PlaceItem,
}
impl PlaceNode {
    pub fn marker(marker: Placemark) -> Self {
        Self::new(PlaceItem::Marker(marker))
    }
    pub fn path(path: PlacePath) -> Self {
        Self::new(PlaceItem::Path(path))
    }
    pub fn tour(tour: crate::tour::Tour) -> Self {
        Self::new(PlaceItem::Tour(tour))
    }
    pub fn overlay(overlay: GroundOverlay) -> Self {
        Self::new(PlaceItem::Overlay(overlay))
    }
    pub fn model(model: PlaceModel) -> Self {
        Self::new(PlaceItem::Model(model))
    }
    pub fn screen(picture: ScreenPicture) -> Self {
        Self::new(PlaceItem::Screen(picture))
    }
    pub fn folder(name: String, description: String, document: bool, children: Vec<Self>) -> Self {
        Self::new(PlaceItem::Folder {
            name,
            description,
            document,
            children,
            link: None,
        })
    }
    /// A network link (E6), empty until it loads.
    pub fn link(name: String, description: String, link: NetworkLink) -> Self {
        Self::new(PlaceItem::Folder {
            name,
            description,
            document: false,
            children: Vec::new(),
            link: Some(link),
        })
    }
    fn new(item: PlaceItem) -> Self {
        Self {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            visible: true,
            world: Body::Earth,
            item,
        }
    }
    pub fn on(mut self, world: Body) -> Self {
        self.world = world;
        self
    }
    pub fn id(&self) -> u64 {
        self.id
    }
    pub fn name(&self) -> &str {
        match &self.item {
            PlaceItem::Folder { name, .. } => name,
            PlaceItem::Marker(pm) => &pm.name,
            PlaceItem::Path(path) => &path.name,
            PlaceItem::Tour(tour) => &tour.name,
            PlaceItem::Overlay(overlay) => &overlay.name,
            PlaceItem::Model(model) => &model.name,
            PlaceItem::Screen(picture) => &picture.name,
        }
    }
    pub fn name_mut(&mut self) -> &mut String {
        match &mut self.item {
            PlaceItem::Folder { name, .. } => name,
            PlaceItem::Marker(pm) => &mut pm.name,
            PlaceItem::Path(path) => &mut path.name,
            PlaceItem::Tour(tour) => &mut tour.name,
            PlaceItem::Overlay(overlay) => &mut overlay.name,
            PlaceItem::Model(model) => &mut model.name,
            PlaceItem::Screen(picture) => &mut picture.name,
        }
    }
    pub fn description_mut(&mut self) -> &mut String {
        match &mut self.item {
            PlaceItem::Folder { description, .. } => description,
            PlaceItem::Marker(pm) => &mut pm.desc,
            PlaceItem::Path(path) => &mut path.desc,
            PlaceItem::Tour(tour) => &mut tour.desc,
            PlaceItem::Overlay(overlay) => &mut overlay.desc,
            PlaceItem::Model(model) => &mut model.desc,
            PlaceItem::Screen(picture) => &mut picture.desc,
        }
    }
    fn contains(&self, id: u64) -> bool {
        self.id == id
            || match &self.item {
                PlaceItem::Folder { children, .. } => children.iter().any(|node| node.contains(id)),
                _ => false,
            }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Places {
    pub roots: Vec<PlaceNode>,
}
impl Places {
    pub fn push(&mut self, marker: Placemark) {
        self.roots.push(PlaceNode::marker(marker));
    }
    pub fn extend(&mut self, other: Self) {
        self.roots.extend(other.roots);
    }
    pub fn len(&self) -> usize {
        self.markers(false).count()
    }
    /// Everything in the tree but its folders: markers, paths, pictures, models, tours.
    pub fn count(&self) -> usize {
        let mut count = 0;
        self.walk(|_, node| count += usize::from(!matches!(node.item, PlaceItem::Folder { .. })));
        count
    }
    pub fn is_empty(&self) -> bool {
        self.roots.is_empty()
    }
    pub fn first(&self) -> Option<&Placemark> {
        self.markers(false).next()
    }
    pub fn markers(&self, visible_only: bool) -> impl Iterator<Item = &Placemark> {
        self.leaves(visible_only)
            .filter_map(|node| match &node.item {
                PlaceItem::Marker(marker) => Some(marker),
                _ => None,
            })
    }
    /// The placemarks with their node ids, in tree order.
    pub fn marker_nodes(&self, visible_only: bool) -> impl Iterator<Item = (u64, &Placemark)> {
        self.leaves(visible_only)
            .filter_map(|node| match &node.item {
                PlaceItem::Marker(marker) => Some((node.id, marker)),
                _ => None,
            })
    }
    /// The paths and polygons (E4) with their node ids, in tree order.
    pub fn paths(&self, visible_only: bool) -> impl Iterator<Item = (u64, &PlacePath)> {
        self.leaves(visible_only)
            .filter_map(|node| match &node.item {
                PlaceItem::Path(path) => Some((node.id, path)),
                _ => None,
            })
    }
    /// The pictures on the ground (E5) with their node ids, in tree order.
    pub fn overlays(&self, visible_only: bool) -> impl Iterator<Item = (u64, &GroundOverlay)> {
        self.leaves(visible_only)
            .filter_map(|node| match &node.item {
                PlaceItem::Overlay(overlay) => Some((node.id, overlay)),
                _ => None,
            })
    }
    /// The placemarks shown on a world, with their node ids.
    pub fn markers_on(&self, world: Body) -> impl Iterator<Item = (u64, &Placemark)> {
        self.shown_on(world).filter_map(|node| match &node.item {
            PlaceItem::Marker(marker) => Some((node.id, marker)),
            _ => None,
        })
    }
    /// The paths and polygons shown on a world, with their node ids.
    pub fn paths_on(&self, world: Body) -> impl Iterator<Item = (u64, &PlacePath)> {
        self.shown_on(world).filter_map(|node| match &node.item {
            PlaceItem::Path(path) => Some((node.id, path)),
            _ => None,
        })
    }
    /// The pictures on the ground shown on a world, with their node ids.
    pub fn overlays_on(&self, world: Body) -> impl Iterator<Item = (u64, &GroundOverlay)> {
        self.shown_on(world).filter_map(|node| match &node.item {
            PlaceItem::Overlay(overlay) => Some((node.id, overlay)),
            _ => None,
        })
    }
    /// The 3D models with their node ids, in tree order.
    pub fn models(&self) -> impl Iterator<Item = (u64, &PlaceModel)> {
        self.leaves(false).filter_map(|node| match &node.item {
            PlaceItem::Model(model) => Some((node.id, model)),
            _ => None,
        })
    }
    /// The 3D models shown on a world, with their node ids.
    pub fn models_on(&self, world: Body) -> impl Iterator<Item = (u64, &PlaceModel)> {
        self.shown_on(world).filter_map(|node| match &node.item {
            PlaceItem::Model(model) => Some((node.id, model)),
            _ => None,
        })
    }
    /// The pictures on the screen shown while `world` is, in tree order.
    pub fn screen_pictures(&self, world: Body) -> impl Iterator<Item = &ScreenPicture> {
        self.shown_on(world).filter_map(|node| match &node.item {
            PlaceItem::Screen(picture) => Some(picture),
            _ => None,
        })
    }
    fn shown_on(&self, world: Body) -> impl Iterator<Item = &PlaceNode> {
        (self.leaves(true)).filter(move |node| node.world == world)
    }
    /// The nodes that are not folders, in tree order; with `visible_only`, those shown
    /// (a hidden folder hides what it holds).
    fn leaves(&self, visible_only: bool) -> impl Iterator<Item = &PlaceNode> {
        let mut stack = vec![self.roots.iter()];
        std::iter::from_fn(move || {
            loop {
                let iter = stack.last_mut()?;
                match iter.next() {
                    None => {
                        stack.pop();
                    }
                    Some(node) if visible_only && !node.visible => {}
                    Some(node) => match &node.item {
                        PlaceItem::Folder { children, .. } => stack.push(children.iter()),
                        _ => return Some(node),
                    },
                }
            }
        })
    }
    /// Every node depth-first in tree order, with its depth (0 for roots).
    pub fn walk(&self, mut visit: impl FnMut(usize, &PlaceNode)) {
        fn walk(nodes: &[PlaceNode], depth: usize, visit: &mut impl FnMut(usize, &PlaceNode)) {
            for node in nodes {
                visit(depth, node);
                if let PlaceItem::Folder { children, .. } = &node.item {
                    walk(children, depth + 1, visit);
                }
            }
        }
        walk(&self.roots, 0, &mut visit);
    }
    /// The first node in tree order whose name matches, ignoring case and surrounding spaces.
    pub fn find_by_name(&self, name: &str) -> Option<&PlaceNode> {
        fn find<'a>(nodes: &'a [PlaceNode], wanted: &str) -> Option<&'a PlaceNode> {
            for node in nodes {
                if node.name().trim().to_lowercase() == wanted {
                    return Some(node);
                }
                if let PlaceItem::Folder { children, .. } = &node.item
                    && let Some(found) = find(children, wanted)
                {
                    return Some(found);
                }
            }
            None
        }
        find(&self.roots, &name.trim().to_lowercase())
    }
    pub fn find(&self, id: u64) -> Option<&PlaceNode> {
        fn find(nodes: &[PlaceNode], id: u64) -> Option<&PlaceNode> {
            nodes.iter().find_map(|node| match &node.item {
                _ if node.id == id => Some(node),
                PlaceItem::Folder { children, .. } => find(children, id),
                _ => None,
            })
        }
        find(&self.roots, id)
    }
    pub fn find_mut(&mut self, id: u64) -> Option<&mut PlaceNode> {
        fn find(nodes: &mut [PlaceNode], id: u64) -> Option<&mut PlaceNode> {
            for node in nodes {
                if node.id == id {
                    return Some(node);
                }
                if let PlaceItem::Folder { children, .. } = &mut node.item
                    && let Some(found) = find(children, id)
                {
                    return Some(found);
                }
            }
            None
        }
        find(&mut self.roots, id)
    }
    pub fn remove(&mut self, id: u64) -> Option<PlaceNode> {
        fn remove(nodes: &mut Vec<PlaceNode>, id: u64) -> Option<PlaceNode> {
            if let Some(index) = nodes.iter().position(|node| node.id == id) {
                return Some(nodes.remove(index));
            }
            for node in nodes {
                if let PlaceItem::Folder { children, .. } = &mut node.item
                    && let Some(found) = remove(children, id)
                {
                    return Some(found);
                }
            }
            None
        }
        remove(&mut self.roots, id)
    }
    /// Removes node `id`, returning its folder (`None` at the top), its index there and the
    /// node itself, for [`Self::insert_at`] to put it back.
    pub fn take(&mut self, id: u64) -> Option<(Option<u64>, usize, PlaceNode)> {
        fn take(
            nodes: &mut Vec<PlaceNode>,
            parent: Option<u64>,
            id: u64,
        ) -> Option<(Option<u64>, usize, PlaceNode)> {
            if let Some(index) = nodes.iter().position(|node| node.id == id) {
                return Some((parent, index, nodes.remove(index)));
            }
            for node in nodes {
                let folder = node.id;
                if let PlaceItem::Folder { children, .. } = &mut node.item
                    && let Some(found) = take(children, Some(folder), id)
                {
                    return Some(found);
                }
            }
            None
        }
        take(&mut self.roots, None, id)
    }
    /// Puts `node` at `index` in folder `parent` (the end when shorter), or at the end of the
    /// top level when that folder is gone.
    pub fn insert_at(&mut self, parent: Option<u64>, index: usize, node: PlaceNode) {
        let siblings = match parent.and_then(|id| self.find_mut(id)) {
            Some(PlaceNode {
                item: PlaceItem::Folder { children, .. },
                ..
            }) => children,
            _ if parent.is_none() => &mut self.roots,
            _ => {
                self.roots.push(node);
                return;
            }
        };
        siblings.insert(index.min(siblings.len()), node);
    }
    pub fn insert(&mut self, parent: Option<u64>, node: PlaceNode) {
        if let Some(parent) = parent.and_then(|id| self.find_mut(id))
            && let PlaceItem::Folder { children, .. } = &mut parent.item
        {
            children.push(node);
            return;
        }
        self.roots.push(node);
    }
    /// Move to the end of a folder/root. Reject cycles and missing/non-folder targets.
    pub fn move_into(&mut self, id: u64, parent: Option<u64>) -> bool {
        let Some(node) = self.find_mut(id) else {
            return false;
        };
        if parent.is_some_and(|parent| node.contains(parent)) {
            return false;
        }
        if let Some(parent) = parent
            && !self
                .find_mut(parent)
                .is_some_and(|node| matches!(node.item, PlaceItem::Folder { .. }))
        {
            return false;
        }
        let Some(node) = self.remove(id) else {
            return false;
        };
        self.insert(parent, node);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn visibility_moves_and_ids_preserve_hierarchy() {
        let mark = PlaceNode::marker(Placemark {
            name: "Peak".into(),
            lat: 27.0,
            lon: 86.0,
            ..Default::default()
        });
        let mark_id = mark.id();
        let nested = PlaceNode::folder("Asia".into(), String::new(), false, vec![mark]);
        let nested_id = nested.id();
        let root = PlaceNode::folder("My Places".into(), String::new(), true, vec![nested]);
        let root_id = root.id();
        let mut places = Places { roots: vec![root] };
        assert!(!places.move_into(root_id, Some(nested_id)));
        assert!(!places.move_into(nested_id, Some(mark_id)));
        places.find_mut(nested_id).unwrap().visible = false;
        assert_eq!(places.markers(true).count(), 0);
        assert_eq!(places.len(), 1);
        assert!(places.move_into(mark_id, None));
        assert_eq!(places.markers(true).next().unwrap().name, "Peak");
        places.find_mut(mark_id).unwrap().world = Body::Mars;
        assert_eq!(places.markers_on(Body::Earth).count(), 0);
        assert_eq!(places.markers_on(Body::Mars).count(), 1);
        assert_eq!(places.roots[1].id(), mark_id);
        assert_eq!(places.clone().roots[0].id(), root_id);
        assert_eq!(
            places.find_by_name(" peak ").map(PlaceNode::id),
            Some(mark_id)
        );
        assert_eq!(
            places.find_by_name("asia").map(PlaceNode::id),
            Some(nested_id)
        );
        let mut depths = Vec::new();
        places.walk(|depth, node| depths.push((depth, node.id())));
        assert_eq!(depths, [(0, root_id), (1, nested_id), (0, mark_id)]);
        assert!(places.remove(nested_id).is_some());
        assert!(places.find_mut(mark_id).is_some());
    }

    #[test]
    fn a_taken_node_goes_back_where_it_was() {
        let marker = |name: &str| {
            PlaceNode::marker(Placemark {
                name: name.into(),
                ..Default::default()
            })
        };
        let folder = PlaceNode::folder(
            "f".into(),
            String::new(),
            false,
            vec![marker("a"), marker("b")],
        );
        let folder_id = folder.id();
        let mut places = Places {
            roots: vec![folder, marker("c")],
        };
        let b = places.find_by_name("b").map(PlaceNode::id).unwrap();
        let (parent, index, node) = places.take(b).unwrap();
        assert_eq!((parent, index), (Some(folder_id), 1));
        places.insert_at(parent, 0, node);
        let mut order = Vec::new();
        places.walk(|_, node| order.push(node.name().to_owned()));
        assert_eq!(order, ["f", "b", "a", "c"]);
        // The folder gone: back at the end of the top level.
        let (_, _, node) = places.take(b).unwrap();
        places.remove(folder_id);
        places.insert_at(Some(folder_id), 0, node);
        assert_eq!(places.roots.last().map(PlaceNode::name), Some("b"));
    }
}
