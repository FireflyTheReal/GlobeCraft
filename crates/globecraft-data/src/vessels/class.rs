//! The kinds of ship, by their AIS type: their names, colours and wording.

/// What kind of ship it is, from its AIS ship-and-cargo type: each kind its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VesselClass {
    Cargo,
    Tanker,
    Passenger,
    Fishing,
    HighSpeed,
    Tug,
    Service,
    Military,
    Pleasure,
    Other,
    Unknown,
}

impl VesselClass {
    pub const ALL: [Self; 11] = [
        Self::Cargo,
        Self::Tanker,
        Self::Passenger,
        Self::Fishing,
        Self::HighSpeed,
        Self::Tug,
        Self::Service,
        Self::Military,
        Self::Pleasure,
        Self::Other,
        Self::Unknown,
    ];

    /// The AIS ship-and-cargo groups (ITU-R M.1371, table 53).
    pub fn from_code(code: Option<u16>) -> Self {
        match code {
            Some(30) => Self::Fishing,
            Some(31 | 32 | 52) => Self::Tug,
            Some(35 | 55) => Self::Military,
            Some(36 | 37) => Self::Pleasure,
            Some(40..=49) => Self::HighSpeed,
            Some(50 | 51 | 53 | 54 | 58 | 59) => Self::Service,
            Some(60..=69) => Self::Passenger,
            Some(70..=79) => Self::Cargo,
            Some(80..=89) => Self::Tanker,
            Some(90..=99) => Self::Other,
            _ => Self::Unknown,
        }
    }

    /// The selector the tooltip's message chooses its wording by.
    pub fn selector(self) -> &'static str {
        match self {
            Self::Cargo => "cargo",
            Self::Tanker => "tanker",
            Self::Passenger => "passenger",
            Self::Fishing => "fishing",
            Self::HighSpeed => "high_speed",
            Self::Tug => "tug",
            Self::Service => "service",
            Self::Military => "military",
            Self::Pleasure => "pleasure",
            Self::Other => "other",
            Self::Unknown => "unknown",
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Cargo => "vessel-class-cargo",
            Self::Tanker => "vessel-class-tanker",
            Self::Passenger => "vessel-class-passenger",
            Self::Fishing => "vessel-class-fishing",
            Self::HighSpeed => "vessel-class-high-speed",
            Self::Tug => "vessel-class-tug",
            Self::Service => "vessel-class-service",
            Self::Military => "vessel-class-military",
            Self::Pleasure => "vessel-class-pleasure",
            Self::Other => "vessel-class-other",
            Self::Unknown => "vessel-class-unknown",
        }
    }

    /// Its colour on the globe (red, green, blue).
    pub fn rgb(self) -> [u8; 3] {
        match self {
            Self::Cargo => [112, 216, 96],
            Self::Tanker => [240, 92, 92],
            Self::Passenger => [84, 154, 255],
            Self::Fishing => [255, 162, 92],
            Self::HighSpeed => [255, 224, 72],
            Self::Tug => [52, 224, 229],
            Self::Service => [40, 178, 150],
            Self::Military => [176, 136, 255],
            Self::Pleasure => [255, 112, 204],
            Self::Other => [222, 222, 222],
            Self::Unknown => [160, 168, 178],
        }
    }
}
