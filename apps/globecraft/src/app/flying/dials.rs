//! The instruments of the flight simulator, painted over the globe: the horizon with the
//! nose's angle, the heading along the top, speed on the left, height on the right, and
//! throttle, flaps and warnings below.
use eframe::egui::{self, Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, Vec2, pos2, vec2};
use globecraft_core::aeroplane::{Aeroplane, MOST_FLAPS, State};
use globecraft_core::language::Lang;
use globecraft_core::units::DistanceUnits;

const INK: Color32 = Color32::from_rgb(150, 255, 170);
const WARNS: Color32 = Color32::from_rgb(255, 120, 90);
const UNDER: Color32 = Color32::from_rgba_premultiplied(0, 0, 0, 110);
/// The ladder's rungs are so many degrees apart, and so many are shown.
const RUNG_DEG: i32 = 10;
/// The heading's band shows so many degrees, and is so wide (points).
const HEADING_SPAN_DEG: f64 = 60.0;
const HEADING_POINTS: f32 = 320.0;
/// Below the bar with the keys (points).
const HEADING_BELOW: f32 = 118.0;
const BOX: Vec2 = vec2(92.0, 34.0);
const ASIDE_POINTS: f32 = 190.0;

pub(super) struct Seen<'a> {
    pub(super) plane: &'a Aeroplane,
    /// The nose and the bank of the view on the screen, once there is one.
    pub(super) horizon: Option<(f64, f64)>,
    pub(super) over_ground_m: f64,
    pub(super) units: DistanceUnits,
    /// One looks ahead: the horizon's ladder fits the view.
    pub(super) ahead: bool,
}

fn text(painter: &Painter, at: Pos2, align: Align2, says: &str, size: f32, colour: Color32) {
    let font = FontId::proportional(size);
    painter.text(
        at + vec2(1.0, 1.0),
        align,
        says,
        font.clone(),
        Color32::BLACK,
    );
    painter.text(at, align, says, font, colour);
}

fn line(painter: &Painter, a: Pos2, b: Pos2, width: f32) {
    painter.line_segment([a, b], Stroke::new(width + 2.0, UNDER));
    painter.line_segment([a, b], Stroke::new(width, INK));
}

/// A speed: kilometres or miles an hour.
fn speed(units: DistanceUnits, m_s: f64) -> (String, &'static str) {
    match units {
        DistanceUnits::Metric => (format!("{:.0}", m_s * 3.6), "km/h"),
        DistanceUnits::Imperial => (format!("{:.0}", m_s * 2.236_94), "mph"),
    }
}

pub(super) fn paint(ui: &egui::Ui, rect: Rect, seen: &Seen<'_>, lang: Lang) {
    let painter = ui.painter_at(rect);
    let (heading, nose, bank) = seen.plane.angles_deg();
    let (nose, bank) = seen.horizon.unwrap_or((nose, bank));
    let middle = rect.center();
    if seen.ahead {
        ladder(&painter, rect, nose, bank);
        // Where its nose points.
        for side in [-1.0, 1.0] {
            let at = |x: f32, y: f32| middle + vec2(x * side, y);
            line(&painter, at(10.0, 0.0), at(30.0, 0.0), 2.0);
            line(&painter, at(10.0, 0.0), at(10.0, 7.0), 2.0);
        }
    }
    heading_band(&painter, rect, heading, lang);
    let aside = ASIDE_POINTS.min(rect.width() * 0.36);
    let gauge = |x: f32, name: &str, says: &str, below: &str, colour: Color32| {
        let frame = Rect::from_center_size(pos2(x, middle.y), BOX);
        painter.rect_filled(frame, 4.0, UNDER);
        painter.rect_stroke(frame, 4.0, Stroke::new(1.0, INK), egui::StrokeKind::Inside);
        text(
            &painter,
            frame.center(),
            Align2::CENTER_CENTER,
            says,
            18.0,
            colour,
        );
        let above = frame.center_top() - vec2(0.0, 3.0);
        text(&painter, above, Align2::CENTER_BOTTOM, name, 11.0, INK);
        let under = frame.center_bottom() + vec2(0.0, 3.0);
        text(&painter, under, Align2::CENTER_TOP, below, 11.0, INK);
    };
    let plane = seen.plane;
    let (fast, unit) = speed(seen.units, plane.speed_m_s());
    let flies = plane.state() == State::Flying;
    let slow = flies && plane.speed_m_s() < plane.stall_speed_m_s() * 1.1;
    let colour = if slow { WARNS } else { INK };
    let throttle = lang.format(
        "fly-throttle",
        &[("percent", format!("{:.0}", plane.throttle * 100.0).into())],
    );
    let speed_name = format!("{} ({unit})", lang.text("fly-speed"));
    gauge(middle.x - aside, &speed_name, &fast, &throttle, colour);
    let height = seen.units.elevation(plane.height_m());
    let over = lang.format(
        "fly-over-ground",
        &[(
            "height",
            seen.units.elevation(seen.over_ground_m.max(0.0)).into(),
        )],
    );
    gauge(
        middle.x + aside,
        lang.text("fly-height"),
        &height,
        &over,
        INK,
    );
    // How fast it climbs, as a bar beside the height.
    let bar = pos2(middle.x + aside + BOX.x / 2.0 + 8.0, middle.y);
    let climbs = (plane.climb_m_s() / 10.0).clamp(-1.0, 1.0) as f32 * 40.0;
    line(&painter, bar, bar - vec2(0.0, climbs), 4.0);
    line(&painter, bar - vec2(4.0, 0.0), bar + vec2(4.0, 0.0), 1.0);
    let mut below = rect.center_bottom() - vec2(0.0, 74.0);
    if plane.flaps() > 0 {
        let says = [("now", plane.flaps().into()), ("most", MOST_FLAPS.into())];
        let says = lang.format("fly-flaps", &says);
        text(&painter, below, Align2::CENTER_BOTTOM, &says, 13.0, INK);
        below.y -= 20.0;
    }
    if plane.stalled() || slow {
        text(
            &painter,
            below,
            Align2::CENTER_BOTTOM,
            lang.text("fly-stall"),
            20.0,
            WARNS,
        );
    }
}

/// The horizon and lines every ten degrees over and under it, as one would see them.
fn ladder(painter: &Painter, rect: Rect, nose: f64, bank: f64) {
    let half = f64::from(rect.height()) * 0.5 / globecraft_core::fov::half_tan();
    let (sin, cos) = (-bank).to_radians().sin_cos();
    let middle = rect.center();
    let place = |x: f32, degrees: f64| {
        // From the nose: up on the screen for what lies higher.
        let away = (degrees - nose).to_radians();
        let y = -(away.tan() * half) as f32;
        middle
            + vec2(
                x * cos as f32 - y * sin as f32,
                x * sin as f32 + y * cos as f32,
            )
    };
    let nearest = (nose / f64::from(RUNG_DEG)).round() as i32;
    for rung in nearest - 2..=nearest + 2 {
        let degrees = rung * RUNG_DEG;
        if degrees.abs() > 90 || (f64::from(degrees) - nose).abs() > 40.0 {
            continue;
        }
        let at = |x: f32| place(x, f64::from(degrees));
        let (inner, outer) = if degrees == 0 {
            (44.0, 150.0)
        } else {
            (44.0, 84.0)
        };
        for side in [-1.0, 1.0] {
            line(painter, at(inner * side), at(outer * side), 1.5);
        }
        if degrees != 0 {
            let says = degrees.to_string();
            text(
                painter,
                at(outer + 14.0),
                Align2::CENTER_CENTER,
                &says,
                11.0,
                INK,
            );
        }
    }
}

fn heading_band(painter: &Painter, rect: Rect, heading: f64, lang: Lang) {
    let wide = HEADING_POINTS.min(rect.width() * 0.6);
    let y = (rect.top() + HEADING_BELOW).min(rect.center().y - 90.0);
    let a_degree = wide / HEADING_SPAN_DEG as f32;
    let first = ((heading - HEADING_SPAN_DEG / 2.0) / 5.0).ceil() as i32;
    for tick in first..=first + (HEADING_SPAN_DEG / 5.0) as i32 {
        let degrees = f64::from(tick * 5);
        let away = (degrees - heading) as f32;
        if away.abs() > (HEADING_SPAN_DEG / 2.0) as f32 {
            continue;
        }
        let x = rect.center().x + away * a_degree;
        let long = tick % 2 == 0;
        let deep = if long { 8.0 } else { 4.0 };
        line(painter, pos2(x, y), pos2(x, y + deep), 1.0);
        if long {
            let says = format!("{:03.0}", degrees.rem_euclid(360.0));
            text(
                painter,
                pos2(x, y - 2.0),
                Align2::CENTER_BOTTOM,
                &says,
                11.0,
                INK,
            );
        }
    }
    let at = pos2(rect.center().x, y + 12.0);
    let says = globecraft_core::compass::heading_text(heading, lang);
    text(painter, at, Align2::CENTER_TOP, &says, 14.0, INK);
}
