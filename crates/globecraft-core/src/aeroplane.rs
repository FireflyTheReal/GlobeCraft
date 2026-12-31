//! The flight simulator's aeroplane: lift, drag, thrust and weight on a rigid body over
//! the ground, in fixed steps. It handles as a stable aeroplane does: it keeps its angle
//! of attack, weathercocks into the wind of its own flight, turns where its lift points,
//! and stalls when flown too slowly. The controls are a pilot's: stick, rudder, throttle,
//! flaps and brakes. With the stick let go it holds the attitude it has, so that it can
//! be flown with keys.
use crate::math::wrap_lon;
use crate::{EARTH_RADIUS_KM, METERS_PER_KM};
use glam::{DQuat, DVec3};

/// One step of the sums (seconds), and the most that is caught up at once.
pub const STEP_S: f64 = 1.0 / 120.0;
const MAX_CATCH_UP_S: f64 = 0.1;
const GRAVITY: f64 = 9.81;
/// Air at sea level (kg/m³), and the height over which it thins to a third or so (m).
const AIR: f64 = 1.225;
const AIR_SCALE_M: f64 = 8_500.0;
/// Near the speed of sound (m/s) the drag grows: from this share of it on, by so much.
const SOUND_M_S: f64 = 330.0;
const WAVES_FROM: f64 = 0.85;
const WAVES: f64 = 0.35;
/// The controls answer fully from this share of the stalling speed on.
const FULL_CONTROL: f64 = 1.3;
/// Let go, a bank below this is levelled (degrees).
const LEVELS_BELOW_DEG: f64 = 4.0;
/// Touching down: harder than this down, banked or nosed over more than this, or off
/// ground steeper than this (rise over run), is a crash.
const HARDEST_LANDING_M_S: f64 = 5.0;
const MOST_BANK_DOWN_DEG: f64 = 25.0;
const LOWEST_NOSE_DOWN_DEG: f64 = -12.0;
const STEEPEST_GROUND: f64 = 0.35;
/// The wheels' and the brakes' share of its weight that slows it.
const ROLL_DRAG: f64 = 0.025;
const BRAKE: f64 = 0.4;

/// What an aeroplane is like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kind {
    pub code: &'static str,
    mass_kg: f64,
    wing_m2: f64,
    /// Lift for each degree of angle of attack, and at none.
    lift_deg: f64,
    lift_zero: f64,
    /// The angle of attack it stalls at (degrees).
    stall_deg: f64,
    drag_zero: f64,
    drag_lift: f64,
    /// Thrust standing still (N), and the engine's power (W), which limits it in flight; a
    /// jet has none to limit.
    thrust_n: f64,
    power_w: Option<f64>,
    /// How fast it rolls and how fast its nose is brought round (degrees a second).
    roll_deg_s: f64,
    pitch_deg_s: f64,
    /// The pilot's eye over the wheels (m).
    pub eye_m: f64,
    /// Where it starts in the air (m/s).
    pub cruise_m_s: f64,
}

/// A light aeroplane with a propeller, and a fast jet: neither is a certain make.
pub const LIGHT: Kind = Kind {
    code: "light",
    mass_kg: 1_100.0,
    wing_m2: 16.2,
    lift_deg: 0.09,
    lift_zero: 0.3,
    stall_deg: 15.0,
    drag_zero: 0.030,
    drag_lift: 0.055,
    thrust_n: 2_900.0,
    power_w: Some(110_000.0),
    roll_deg_s: 55.0,
    pitch_deg_s: 25.0,
    eye_m: 2.0,
    cruise_m_s: 55.0,
};
pub const JET: Kind = Kind {
    code: "jet",
    mass_kg: 12_000.0,
    wing_m2: 28.0,
    lift_deg: 0.075,
    lift_zero: 0.05,
    stall_deg: 22.0,
    drag_zero: 0.020,
    drag_lift: 0.12,
    thrust_n: 95_000.0,
    power_w: None,
    roll_deg_s: 140.0,
    pitch_deg_s: 35.0,
    eye_m: 3.0,
    cruise_m_s: 200.0,
};
pub const KINDS: [Kind; 2] = [LIGHT, JET];

/// The flaps' settings: what each adds to lift and drag.
const FLAPS: [(f64, f64); 4] = [(0.0, 0.0), (0.3, 0.015), (0.55, 0.045), (0.75, 0.09)];
pub const MOST_FLAPS: usize = FLAPS.len() - 1;

/// What the pilot does: the stick back (1, nose up) and to the right (1), the rudder to
/// the right (1).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Controls {
    pub back: f64,
    pub right: f64,
    pub rudder: f64,
    pub brake: bool,
}

/// The ground under the aeroplane: how high it is (m over the sea) and how it rises to the
/// east and north, and how high a house stands there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Under {
    pub ground_m: f64,
    pub slope: (f64, f64),
    pub house_m: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Flying,
    OnGround,
    /// It hit the ground, or a house: it starts anew.
    Crashed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Aeroplane {
    pub kind: Kind,
    lat: f64,
    lon: f64,
    /// Over the sea, its wheels (m).
    height_m: f64,
    /// East, north and up (m/s).
    speed: DVec3,
    /// From the body's axes (right, forward, up) to east, north and up.
    attitude: DQuat,
    /// Degrees a second: nose up, bank right, nose right.
    turning: DVec3,
    pub throttle: f64,
    flaps: usize,
    state: State,
    /// Seconds not yet stepped.
    left_over: f64,
    /// The nose and the bank held while the stick is let go (degrees).
    held: Option<(f64, f64)>,
    stalled: bool,
}

/// A coefficient of lift at `alpha` degrees, before its flaps: straight up to the stall,
/// falling off after it.
fn lift(kind: &Kind, alpha: f64) -> f64 {
    let straight = |alpha: f64| kind.lift_zero + kind.lift_deg * alpha;
    let past = alpha.abs() - kind.stall_deg;
    if past <= 0.0 {
        return straight(alpha);
    }
    // A flat plate's, once it has let go.
    let plate = 1.1 * (2.0 * alpha.to_radians()).sin();
    let gone = (past / 6.0).clamp(0.0, 1.0);
    straight(kind.stall_deg * alpha.signum()) * (1.0 - gone) + plate * gone
}

/// A coefficient of drag with so much lift, before flaps and a stall.
fn drag(kind: &Kind, lift: f64, speed: f64) -> f64 {
    let waves = (speed / SOUND_M_S - WAVES_FROM).max(0.0) * WAVES;
    kind.drag_zero + kind.drag_lift * lift * lift + waves
}

impl Aeroplane {
    /// One in the air `height_m` over the sea, level, at its cruising speed.
    pub fn in_air(kind: Kind, (lat, lon): (f64, f64), height_m: f64, heading_deg: f64) -> Self {
        let mut plane = Self::on_ground(kind, (lat, lon), height_m, heading_deg);
        plane.state = State::Flying;
        plane.speed = plane.attitude * DVec3::Y * kind.cruise_m_s;
        // The nose where the wings carry it, and the thrust that keeps its speed.
        let trim = plane.trim_deg(kind.cruise_m_s);
        let press = 0.5 * plane.air() * kind.cruise_m_s.powi(2) * kind.wing_m2;
        let drags = drag(&kind, lift(&kind, trim), kind.cruise_m_s) * press;
        plane.throttle = 1.0;
        plane.throttle = (drags / plane.thrust_n(kind.cruise_m_s)).min(1.0);
        plane.attitude = attitude(heading_deg, trim, 0.0);
        plane.held = Some((trim, 0.0));
        plane
    }

    /// One standing on the ground, `ground_m` over the sea, its engine idling.
    pub fn on_ground(kind: Kind, (lat, lon): (f64, f64), ground_m: f64, heading_deg: f64) -> Self {
        Self {
            kind,
            lat,
            lon,
            height_m: ground_m,
            speed: DVec3::ZERO,
            attitude: attitude(heading_deg, 0.0, 0.0),
            turning: DVec3::ZERO,
            throttle: 0.0,
            flaps: 0,
            state: State::OnGround,
            left_over: 0.0,
            held: None,
            stalled: false,
        }
    }

    pub fn place(&self) -> (f64, f64) {
        (self.lat, self.lon)
    }
    /// Its wheels over the sea (m).
    pub fn height_m(&self) -> f64 {
        self.height_m
    }
    pub fn state(&self) -> State {
        self.state
    }
    pub fn stalled(&self) -> bool {
        self.stalled
    }
    pub fn flaps(&self) -> usize {
        self.flaps
    }
    /// One setting more or less.
    pub fn move_flaps(&mut self, by: i32) {
        self.flaps = self
            .flaps
            .saturating_add_signed(by as isize)
            .min(MOST_FLAPS);
    }
    /// Through the air (m/s); there is no wind.
    pub fn speed_m_s(&self) -> f64 {
        self.speed.length()
    }
    /// Up (m/s).
    pub fn climb_m_s(&self) -> f64 {
        self.speed.z
    }
    /// The speed below which its wings do not carry it as it is (m/s).
    pub fn stall_speed_m_s(&self) -> f64 {
        let most = lift(&self.kind, self.kind.stall_deg) + FLAPS[self.flaps].0;
        let air = self.air();
        (2.0 * self.kind.mass_kg * GRAVITY / (air * self.kind.wing_m2 * most)).sqrt()
    }

    /// Its heading, clockwise from north; its nose over the horizon; its bank to the right.
    pub fn angles_deg(&self) -> (f64, f64, f64) {
        let forward = self.attitude * DVec3::Y;
        let right = self.attitude * DVec3::X;
        let up = self.attitude * DVec3::Z;
        let heading = forward.x.atan2(forward.y).to_degrees().rem_euclid(360.0);
        let nose = forward.z.clamp(-1.0, 1.0).asin().to_degrees();
        (heading, nose, (-right.z).atan2(up.z).to_degrees())
    }

    fn air(&self) -> f64 {
        AIR * (-self.height_m.max(0.0) / AIR_SCALE_M).exp()
    }

    /// The angle of attack that carries it in level flight at `speed` (degrees).
    fn trim_deg(&self, speed: f64) -> f64 {
        let press = 0.5 * self.air() * speed * speed * self.kind.wing_m2;
        let needed = self.kind.mass_kg * GRAVITY / press.max(1.0) - FLAPS[self.flaps].0;
        ((needed - self.kind.lift_zero) / self.kind.lift_deg).clamp(-4.0, self.kind.stall_deg)
    }

    /// `secs` go by over the ground `under` tells of. Whether it moved.
    pub fn advance(
        &mut self,
        secs: f64,
        controls: Controls,
        under: impl Fn(f64, f64) -> Under,
    ) -> bool {
        self.left_over = (self.left_over + secs.max(0.0)).min(MAX_CATCH_UP_S);
        let mut moved = false;
        while self.left_over >= STEP_S && self.state != State::Crashed {
            self.left_over -= STEP_S;
            self.step(controls, under(self.lat, self.lon));
            moved = true;
        }
        moved
    }

    fn step(&mut self, controls: Controls, under: Under) {
        let dt = STEP_S;
        let kind = self.kind;
        // The wind of its own flight, seen from the body: right, forward, up.
        let wind = self.attitude.inverse() * self.speed;
        let speed = wind.length();
        let (alpha, beta) = if speed > 1.0 {
            (
                (-wind.z).atan2(wind.y).to_degrees(),
                (wind.x / speed).clamp(-1.0, 1.0).asin().to_degrees(),
            )
        } else {
            (0.0, 0.0)
        };
        let press = 0.5 * self.air() * speed * speed * kind.wing_m2;
        self.stalled = self.state == State::Flying && alpha > kind.stall_deg;
        let (flap_lift, flap_drag) = FLAPS[self.flaps];
        let carries = lift(&kind, alpha) + if self.stalled { 0.0 } else { flap_lift };
        let past = ((alpha.abs() - kind.stall_deg) / 20.0).clamp(0.0, 1.0);
        let drags = drag(&kind, carries, speed) + flap_drag + past;
        // Along the way it flies: drag back, lift across it in the body's own upright plane.
        let ahead = self.speed.normalize_or_zero();
        let right = self.attitude * DVec3::X;
        let lifts = right.cross(ahead).normalize_or_zero();
        let mut force = (lifts * carries - ahead * drags) * press;
        // Slipping sideways, the body pushes back.
        force -= right * (0.02 * beta) * press;
        force += self.attitude * DVec3::Y * self.thrust_n(speed);
        force -= DVec3::Z * kind.mass_kg * GRAVITY;
        // Turning: what the stick asks for, as fast as the air lets it.
        let slowest = self.stall_speed_m_s();
        let firm = (speed / (slowest * FULL_CONTROL)).clamp(0.0, 1.0).powi(2);
        self.turn(controls, alpha, beta, firm, dt);
        self.speed += force / kind.mass_kg * dt;
        let on_ground = self.height_m <= under.ground_m + 1e-6;
        if on_ground || self.state == State::OnGround {
            self.roll_on_ground(controls, under, dt);
        } else {
            self.state = State::Flying;
        }
        self.go(dt);
        if self.state == State::Crashed {
            return;
        }
        let over = self.height_m - under.ground_m;
        if under.house_m > 0.0 && over < under.house_m {
            self.state = State::Crashed;
        } else if over < 0.0 && self.state == State::Flying {
            self.touch_down(under);
        }
    }

    fn thrust_n(&self, speed: f64) -> f64 {
        let thin = self.air() / AIR;
        let most = match self.kind.power_w {
            // A propeller turns its power into speed, less and less pull.
            Some(power) => (power * 0.8 / speed.max(1.0)).min(self.kind.thrust_n),
            None => self.kind.thrust_n,
        };
        most * thin.powf(0.8) * self.throttle.clamp(0.0, 1.0)
    }

    /// The nose, the bank and the way it points, `dt` later.
    fn turn(&mut self, controls: Controls, alpha: f64, beta: f64, firm: f64, dt: f64) {
        let kind = self.kind;
        let (_, nose, bank) = self.angles_deg();
        let free = controls.back.abs() < 0.02 && controls.right.abs() < 0.02;
        let (mut up, mut right) = (controls.back, controls.right);
        if free && self.state == State::Flying {
            let (nose_held, bank_held) = *self.held.get_or_insert((
                nose,
                if bank.abs() < LEVELS_BELOW_DEG {
                    0.0
                } else {
                    bank
                },
            ));
            // Held gently; over its back it is left alone.
            if bank.abs() < 75.0 {
                up = ((nose_held - nose) * 0.12 * bank.to_radians().cos()).clamp(-0.5, 0.5);
                // A turn needs the nose pulled round with it.
                up += bank.to_radians().sin().abs() * bank.to_radians().tan().abs().min(1.5) * 0.25;
                right = ((bank_held - bank) * 0.05).clamp(-0.4, 0.4);
            }
        } else {
            self.held = None;
        }
        // It will not be pulled far past the angle it stalls at, and there its nose drops.
        let room = ((kind.stall_deg + 3.0 - alpha) / 4.0).clamp(-1.0, 1.0);
        let asked_nose = if up > 0.0 { up * room.max(0.0) } else { up };
        let drop = if self.stalled { -12.0 } else { 0.0 };
        // Too slow, it weathercocks: the nose falls towards where it flies.
        let cocks = (1.0 - firm) * (-alpha * 0.8).clamp(-20.0, 20.0);
        let asked = DVec3::new(
            asked_nose * kind.pitch_deg_s * firm + drop + cocks,
            right * kind.roll_deg_s * firm,
            (controls.rudder * 12.0 + beta * 1.5) * firm,
        );
        // Quickly, not at once.
        let quick = 1.0 - (-dt / 0.12).exp();
        self.turning += (asked - self.turning) * quick;
        let step = self.turning * dt;
        let (x, y, z) = (
            step.x.to_radians(),
            step.y.to_radians(),
            step.z.to_radians(),
        );
        // Nose up turns about the right wing, a bank to the right about the nose, the
        // nose to the right against up.
        let by = DQuat::from_rotation_x(x) * DQuat::from_rotation_y(y) * DQuat::from_rotation_z(-z);
        self.attitude = (self.attitude * by).normalize();
    }

    /// Wheels on the ground: it rolls where it points, slowed by them and the brakes.
    fn roll_on_ground(&mut self, controls: Controls, under: Under, dt: f64) {
        if self.speed.z > 0.05 && self.state == State::OnGround {
            // Its wings carry it.
            self.state = State::Flying;
            self.height_m += 0.02;
            return;
        }
        self.state = State::OnGround;
        let (heading, nose, _) = self.angles_deg();
        let level = DVec3::new(self.speed.x, self.speed.y, 0.0);
        let mut speed = level.length();
        let slows = (ROLL_DRAG + if controls.brake { BRAKE } else { 0.0 }) * GRAVITY * dt;
        speed = (speed - slows).max(0.0);
        // The nose wheel steers, less the faster it goes.
        let steer = (controls.rudder + controls.right).clamp(-1.0, 1.0);
        let turned = steer * (25.0 * (speed / 5.0).min(1.0)) / (1.0 + speed / 12.0) * dt;
        let heading = heading + turned;
        // It stands level, and its nose comes up only when the air can lift it.
        let nose = if controls.back > 0.0 && speed > self.stall_speed_m_s() * 0.8 {
            (nose + controls.back * 8.0 * dt).min(11.0)
        } else {
            nose * (1.0 - (-dt / 0.3).exp()).mul_add(-1.0, 1.0)
        };
        self.attitude = attitude(heading, nose.max(0.0), 0.0);
        self.turning = DVec3::ZERO;
        self.held = None;
        let (sin, cos) = heading.to_radians().sin_cos();
        let (east, north) = (speed * sin, speed * cos);
        // Up and down with the ground, and up when the wings pull.
        let rises = east * under.slope.0 + north * under.slope.1;
        self.speed = DVec3::new(east, north, self.speed.z.max(rises));
        if self.speed.z <= rises + 1e-9 {
            self.height_m = under.ground_m;
        }
        if under.slope.0.hypot(under.slope.1) > STEEPEST_GROUND && speed > 15.0 {
            self.state = State::Crashed;
        }
    }

    fn touch_down(&mut self, under: Under) {
        let (_, nose, bank) = self.angles_deg();
        let rises = self.speed.x * under.slope.0 + self.speed.y * under.slope.1;
        let hard = rises - self.speed.z;
        let steep = under.slope.0.hypot(under.slope.1) > STEEPEST_GROUND;
        if hard > HARDEST_LANDING_M_S
            || bank.abs() > MOST_BANK_DOWN_DEG
            || nose < LOWEST_NOSE_DOWN_DEG
            || steep
        {
            self.state = State::Crashed;
            return;
        }
        self.height_m = under.ground_m;
        self.speed.z = rises;
        self.state = State::OnGround;
    }

    /// Moves it over the round Earth, turning its axes with the ground's.
    fn go(&mut self, dt: f64) {
        let radius = EARTH_RADIUS_KM * METERS_PER_KM + self.height_m;
        let (east, north) = (self.speed.x * dt / radius, self.speed.y * dt / radius);
        let cos = self.lat.to_radians().cos().max(1e-3);
        let lon_step = east / cos;
        self.height_m += self.speed.z * dt;
        self.lat = (self.lat + north.to_degrees()).clamp(-89.5, 89.5);
        self.lon = wrap_lon(self.lon + lon_step.to_degrees());
        // What keeps its way in space climbs a little over the round ground, and its
        // course turns against the meridians.
        let tilts = DQuat::from_rotation_x(north) * DQuat::from_rotation_y(-east);
        let veers = DQuat::from_rotation_z(-lon_step * self.lat.to_radians().sin());
        let turned = veers * tilts;
        self.attitude = (turned * self.attitude).normalize();
        self.speed = turned * self.speed;
    }
}

/// The attitude of a nose at `heading`, `nose` degrees up, banked `bank` to the right.
fn attitude(heading: f64, nose: f64, bank: f64) -> DQuat {
    DQuat::from_rotation_z(-heading.to_radians())
        * DQuat::from_rotation_x(nose.to_radians())
        * DQuat::from_rotation_y(bank.to_radians())
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: (f64, f64) = (50.0, 11.0);

    fn flat(_: f64, _: f64) -> Under {
        Under {
            ground_m: 300.0,
            ..Under::default()
        }
    }

    fn fly(plane: &mut Aeroplane, secs: f64, controls: Controls) {
        for _ in 0..(secs / 0.05).round() as usize {
            plane.advance(0.05, controls, flat);
        }
    }

    #[test]
    fn angles_come_back_from_the_attitude() {
        for (heading, nose, bank) in [(30.0, 10.0, -20.0), (350.0, -5.0, 60.0), (180.0, 0.0, 0.0)] {
            let mut plane = Aeroplane::on_ground(LIGHT, START, 0.0, 0.0);
            plane.attitude = attitude(heading, nose, bank);
            let (h, n, b) = plane.angles_deg();
            assert!(
                (h - heading).abs() < 1e-9 && (n - nose).abs() < 1e-9 && (b - bank).abs() < 1e-9
            );
        }
    }

    #[test]
    fn let_go_it_flies_on_level_and_straight() {
        for kind in KINDS {
            let mut plane = Aeroplane::in_air(kind, START, 2_000.0, 90.0);
            fly(&mut plane, 60.0, Controls::default());
            let (heading, nose, bank) = plane.angles_deg();
            assert_eq!(plane.state(), State::Flying);
            assert!((heading - 90.0).abs() < 2.0, "{heading}");
            assert!(nose.abs() < 12.0 && bank.abs() < 1.0, "{nose} {bank}");
            assert!(
                (plane.height_m() - 2_000.0).abs() < 60.0,
                "{}",
                plane.height_m()
            );
            assert!(plane.speed_m_s() > plane.stall_speed_m_s());
            // East, by about its speed's way.
            let km = (plane.place().1 - START.1) * 111.2 * 50.0f64.to_radians().cos();
            assert!((km / (kind.cruise_m_s * 0.06) - 1.0).abs() < 0.05, "{km}");
        }
    }

    #[test]
    fn a_bank_turns_it_and_is_kept() {
        let mut plane = Aeroplane::in_air(LIGHT, START, 2_000.0, 0.0);
        let right = Controls {
            right: 0.6,
            ..Default::default()
        };
        while plane.angles_deg().2 < 30.0 {
            fly(&mut plane, 0.05, right);
        }
        let (before, _, _) = plane.angles_deg();
        fly(&mut plane, 10.0, Controls::default());
        let (heading, _, bank) = plane.angles_deg();
        assert!((25.0..38.0).contains(&bank), "{bank}");
        // A 30° bank at 55 m/s: about 6° a second.
        let turned = (heading - before).rem_euclid(360.0);
        assert!((35.0..95.0).contains(&turned), "{turned}");
    }

    #[test]
    fn too_slow_it_stalls_and_its_nose_drops() {
        let mut plane = Aeroplane::in_air(LIGHT, START, 2_500.0, 0.0);
        plane.throttle = 0.0;
        let pull = Controls {
            back: 1.0,
            ..Default::default()
        };
        let (mut stalled, mut sinks) = (false, 0.0f64);
        for _ in 0..600 {
            fly(&mut plane, 0.05, pull);
            stalled |= plane.stalled();
            sinks = sinks.min(plane.climb_m_s());
        }
        assert!(stalled);
        assert!(sinks < -5.0, "{sinks}");
        // Let go with power, it flies again.
        plane.throttle = 1.0;
        let push = Controls {
            back: -0.4,
            ..Default::default()
        };
        fly(&mut plane, 4.0, push);
        fly(&mut plane, 15.0, Controls::default());
        assert!(!plane.stalled() && plane.state() == State::Flying);
        assert!(plane.speed_m_s() > plane.stall_speed_m_s());
    }

    #[test]
    fn it_takes_off_climbs_and_lands_again() {
        for kind in KINDS {
            let mut plane = Aeroplane::on_ground(kind, START, 300.0, 0.0);
            fly(&mut plane, 5.0, Controls::default());
            assert_eq!((plane.state(), plane.speed_m_s()), (State::OnGround, 0.0));
            plane.throttle = 1.0;
            plane.move_flaps(1);
            let mut secs = 0.0;
            while plane.state() == State::OnGround && secs < 90.0 {
                let rotate = plane.speed_m_s() > plane.stall_speed_m_s() * 1.15;
                let back = if rotate { 0.6 } else { 0.0 };
                fly(
                    &mut plane,
                    0.1,
                    Controls {
                        back,
                        ..Default::default()
                    },
                );
                secs += 0.1;
            }
            assert!(secs < 60.0, "{} needs {secs} s", kind.code);
            let run_m = (plane.place().0 - START.0) * 111_195.0;
            assert!((100.0..2_500.0).contains(&run_m), "{} {run_m}", kind.code);
            fly(&mut plane, 30.0, Controls::default());
            assert!(plane.height_m() > 330.0, "{}", plane.height_m());
        }
        // Down again: gently onto the ground, then the brakes.
        let mut plane = Aeroplane::in_air(LIGHT, START, 340.0, 0.0);
        plane.move_flaps(3);
        plane.throttle = 0.1;
        let mut secs = 0.0;
        while plane.state() == State::Flying && secs < 120.0 {
            // The nose for the speed; close to the ground, held off.
            let over = plane.height_m() - 300.0;
            let wanted = if over < 6.0 {
                5.0
            } else {
                (plane.speed_m_s() / plane.stall_speed_m_s() - 1.35) * 40.0
            };
            let back = ((wanted - plane.angles_deg().1) * 0.1).clamp(-0.4, 0.4);
            fly(
                &mut plane,
                0.1,
                Controls {
                    back,
                    ..Default::default()
                },
            );
            secs += 0.1;
        }
        assert_eq!(plane.state(), State::OnGround, "{} s", secs);
        plane.throttle = 0.0;
        let brake = Controls {
            brake: true,
            ..Default::default()
        };
        fly(&mut plane, 30.0, brake);
        assert_eq!(plane.speed_m_s(), 0.0);
    }

    #[test]
    fn the_ground_and_houses_end_a_flight() {
        let mut plane = Aeroplane::in_air(LIGHT, START, 900.0, 0.0);
        let dive = Controls {
            back: -1.0,
            ..Default::default()
        };
        fly(&mut plane, 1.5, dive);
        fly(&mut plane, 40.0, Controls::default());
        assert_eq!(plane.state(), State::Crashed);
        let still = plane.clone();
        fly(&mut plane, 5.0, Controls::default());
        assert_eq!(plane, still);
        let town = |_: f64, _: f64| Under {
            house_m: 60.0,
            ..Under::default()
        };
        let mut low = Aeroplane::in_air(LIGHT, START, 40.0, 0.0);
        low.advance(0.05, Controls::default(), town);
        assert_eq!(low.state(), State::Crashed);
    }

    #[test]
    fn a_long_flight_follows_the_round_earth() {
        // Level at the equator eastward for ten minutes: it keeps its height and way.
        let mut plane = Aeroplane::in_air(JET, (0.0, 10.0), 5_000.0, 90.0);
        fly(&mut plane, 600.0, Controls::default());
        let (heading, nose, bank) = plane.angles_deg();
        assert!((heading - 90.0).abs() < 1.0 && bank.abs() < 1.0 && nose.abs() < 8.0);
        assert!(plane.place().0.abs() < 0.01);
    }
}
