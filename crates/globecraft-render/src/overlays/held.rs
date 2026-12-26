//! The names of the country, the state and the municipality one looks at, held in view:
//! drawn near, each has its place far off the screen, and nothing told where one is
//! (Julien, 26 Dec 2026: "When zoomed in … disappear. Same is with place or map names").
use super::OverlayProjection;
use emath::{Pos2, Rect, Vec2, vec2};
use globecraft_core::language::Lang;
use globecraft_core::math::{ll_to_v3, v3_to_ll};
use globecraft_data::boundaries::{
    AdminAreas, AdminLookup, AdminTiles, BoundaryData, LabelKind, MapLabel,
};
use std::cell::RefCell;

/// Lower than this (km) a country, a state and a municipality are not named any more.
const COUNTRY_FROM_KM: f64 = 15.0;
const STATE_FROM_KM: f64 = 3.0;
const MUNICIPALITY_FROM_KM: f64 = 0.3;
/// The outlines of the countries are coarse: so near to one (degrees, at least, and as a
/// share of the height) it is not told which side one is on.
const UNSURE_DEG: f64 = 0.12;
/// Held names stay this far inside the view: as shares of it, and points at most.
const INSET_SHARE: Vec2 = Vec2::new(0.22, 0.15);
const INSET_POINTS: Vec2 = Vec2::new(90.0, 125.0);
/// Two held names are this far from each other, one way or the other.
const APART: Vec2 = Vec2::new(170.0, 30.0);

/// A name held in view.
pub(super) struct Held {
    pub position: Pos2,
    pub label: MapLabel,
}

/// The names to hold: only those whose own place is not well inside the view.
pub(super) fn names(view: &OverlayProjection<'_>, boundaries: &BoundaryData) -> Vec<Held> {
    let altitude = view.altitude_km;
    let Some(centre) = view.basis.pick(view.rect, view.rect.center()) else {
        return Vec::new();
    };
    let mut held: Vec<Held> = Vec::new();
    let mut hold = |label: &MapLabel, inside: &dyn Fn(f64, f64) -> bool| {
        let taken: Vec<Pos2> = held.iter().map(|one| one.position).collect();
        if let Some(position) = spot(view, centre, (label.lat, label.lon), &taken, inside) {
            held.push(Held {
                position,
                label: label.clone(),
            });
        }
    };
    if altitude >= COUNTRY_FROM_KM
        && let Some(name) = country(boundaries, centre, altitude)
    {
        let label = (boundaries.labels.iter())
            .find(|label| label.kind == LabelKind::Country && label.en == name);
        if let Some(label) = label {
            hold(label, &|lat, lon| {
                boundaries.country_name_at(lat, lon, Lang::En) == Some(name)
            });
        }
    }
    if altitude < MUNICIPALITY_FROM_KM {
        return held;
    }
    // The way from the middle to the name crosses no border: all along it is inside.
    let areas = areas_at(boundaries, centre, altitude);
    if view.layers.states
        && (STATE_FROM_KM..view.state_visible_max_km).contains(&altitude)
        && let AdminLookup::Found(label) = &areas.state
    {
        hold(label, &|_, _| true);
    }
    if let AdminLookup::Found(label) = &areas.municipality
        && label.visible_with_detail(altitude, boundaries.municipal_detail_max_km)
    {
        hold(label, &|_, _| true);
    }
    held
}

/// The country one looks at, by its English name, where its coarse outline leaves no doubt.
fn country(boundaries: &BoundaryData, (lat, lon): (f64, f64), altitude: f64) -> Option<&str> {
    let name = boundaries.country_name_at(lat, lon, Lang::En)?;
    let off = UNSURE_DEG.min(altitude / 1_000.0).max(UNSURE_DEG / 2.0);
    let wide = off / lat.to_radians().cos().max(0.05);
    [(off, 0.0), (-off, 0.0), (0.0, wide), (0.0, -wide)]
        .iter()
        .all(|(up, east)| boundaries.country_name_at(lat + up, lon + east, Lang::En) == Some(name))
        .then_some(name)
}

/// The state and the municipality there, kept while one hardly moves: borders are read for
/// it.
fn areas_at(boundaries: &BoundaryData, (lat, lon): (f64, f64), altitude: f64) -> AdminAreas {
    // The tiles are kept with the answer, so their address stays theirs.
    type Kept = Option<((usize, i64, i64), AdminTiles, AdminAreas)>;
    thread_local!(static KEPT: RefCell<Kept> = const { RefCell::new(None) });
    // A fiftieth of the view's height.
    let step = (altitude / 50.0 / 111.0).max(1e-5);
    let tiles = &boundaries.osm_borders.admin;
    let key = (
        tiles.id(),
        (lat / step).round() as i64,
        (lon / step).round() as i64,
    );
    KEPT.with_borrow_mut(|kept| match kept {
        Some((of, _, areas)) if *of == key => areas.clone(),
        _ => {
            let areas = tiles.areas_at(lat, lon);
            *kept = Some((key, tiles.clone(), areas.clone()));
            areas
        }
    })
}

/// Where a name is held: on the straight way from the middle of the view to its own place,
/// as far out as it is well inside the view and clear of the names held already. `None`
/// where its own place is as good.
fn spot(
    view: &OverlayProjection<'_>,
    centre: (f64, f64),
    own: (f64, f64),
    taken: &[Pos2],
    inside: &dyn Fn(f64, f64) -> bool,
) -> Option<Pos2> {
    let size = view.rect.size();
    let inset = (size * INSET_SHARE).min(INSET_POINTS);
    let within = Rect::from_min_max(view.rect.min + inset, view.rect.max - inset);
    let (from, to) = (ll_to_v3(centre.0, centre.1), ll_to_v3(own.0, own.1));
    let place = |share: f64| v3_to_ll((from + (to - from) * share).normalize());
    let at = |share: f64| {
        let (lat, lon) = place(share);
        (view.basis)
            .project(view.surface(lat, lon), view.rect)
            .filter(|at| within.contains(*at))
    };
    if at(1.0).is_some() {
        return None;
    }
    let (mut near, mut far) = (0.0, 1.0);
    for _ in 0..26 {
        let middle = (near + far) / 2.0;
        if at(middle).is_some() {
            near = middle;
        } else {
            far = middle;
        }
    }
    let clear = |at: Pos2| {
        taken.iter().all(|other| {
            let off = (at - *other).abs();
            off.x > APART.x || off.y > APART.y
        })
    };
    // Back towards the middle until it fits.
    (0..24).find_map(|step| {
        let share = near * (1.0 - f64::from(step) / 23.0);
        let (lat, lon) = place(share);
        at(share).filter(|at| clear(*at) && inside(lat, lon))
    })
}

/// Names whose place is a little beside the view still show as far as they reach in.
pub(super) fn reach(rect: Rect) -> Rect {
    rect.expand2(vec2(70.0, 12.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlays::{BorderDashes, OverlayLayers};
    use globecraft_core::camera::{Basis, Cam};

    fn over(basis: &Basis, altitude_km: f64) -> OverlayProjection<'_> {
        OverlayProjection {
            basis,
            rect: Rect::from_min_size(Pos2::ZERO, vec2(400.0, 800.0)),
            altitude_km,
            state_visible_max_km: 1609.0,
            dashes: BorderDashes::default(),
            layers: OverlayLayers {
                coastlines: false,
                countries: true,
                states: true,
                cities: true,
                labels: true,
                sun: None,
            },
            ground: None,
            depth: None,
        }
    }

    fn camera(tilt: f64, alt: f64) -> Basis {
        Cam {
            lat: 53.0,
            lon: 9.0,
            heading: 0.0,
            alt,
            tilt,
            look_up: 0.0,
        }
        .basis(0.5)
    }

    #[test]
    fn a_name_far_off_the_view_is_held_towards_its_place() {
        for tilt in [0.0, 60.0] {
            let basis = camera(tilt, 100.0);
            let view = over(&basis, 100.0);
            let middle = view.rect.center();
            let centre = basis.pick(view.rect, middle).unwrap();
            // A thousand kilometres to the south-east, and behind the horizon.
            for own in [(45.0, 16.0), (-30.0, 60.0)] {
                let at = spot(&view, centre, own, &[], &|_, _| true).unwrap();
                assert!(view.rect.shrink(80.0).contains(at), "{at:?}");
                assert!(at.x > middle.x + 20.0, "{at:?}");
            }
            // Its own place in view: nothing to hold.
            assert!(spot(&view, centre, centre, &[], &|_, _| true).is_none());
        }
    }

    #[test]
    fn held_names_keep_apart_and_inside_their_country() {
        let basis = camera(0.0, 100.0);
        let view = over(&basis, 100.0);
        let centre = basis.pick(view.rect, view.rect.center()).unwrap();
        let first = spot(&view, centre, (40.0, 9.0), &[], &|_, _| true).unwrap();
        let second = spot(&view, centre, (41.0, 9.0), &[first], &|_, _| true).unwrap();
        assert!((first.y - second.y).abs() > APART.y);
        // A border a little to the south: the name stays north of it.
        let held = spot(&view, centre, (40.0, 9.0), &[], &|lat, _| lat > 52.95).unwrap();
        assert!(held.y < first.y);
        assert!(spot(&view, centre, (40.0, 9.0), &[], &|_, _| false).is_none());
    }
}
