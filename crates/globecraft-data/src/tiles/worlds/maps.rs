//! Which maps each world is drawn from.
use globecraft_core::body::Body;

/// A map in latitude and longitude: two tiles across at level 0, from 180° west and
/// 90° north.
pub(super) struct EqMap {
    pub from: From,
    /// The coarsest level it is served in.
    pub min_level: u8,
    pub max_level: u8,
    /// Pixels a tile's side.
    pub side: usize,
    /// Its values stand on its grid's crossings (heights), not in its cells (colours).
    pub crossings: bool,
    /// Where it has nothing, degrees from the equator: it is not asked there.
    pub within_deg: f64,
}

/// Where a map's tiles are.
pub(super) enum From {
    /// `{z}`, `{y}` and `{x}` are a tile's level, row and column.
    Address(&'static str),
    /// In an archive of ours: its level counts from the whole square, one more than the
    /// map's.
    Archive(&'static str),
    /// Cut from a picture of the whole world that comes with the app.
    Picture(&'static [u8]),
}

/// Where a world's colours are from; how bright its ground is, its maps tell.
pub(super) enum Colours {
    /// The map's own, this share of the way from grey: some reach into the infrared.
    Map(f32),
    /// One for all of it: its maps are grey.
    Tone([u8; 3]),
    /// Those of the picture that comes with the app.
    Own,
    /// The map's own; those of the maps that stand in for it from afar, and drawn towards
    /// this tone: they are put together from pictures in three lights that do not fit.
    Coarse([u8; 3]),
    /// Those of a scale that tells how bright the ground is, from dark to bright in equal
    /// steps: a radar sees no colours.
    Scale(&'static [[u8; 3]]),
}

/// How finer maps are laid over the map of the whole.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Laid {
    /// They tell only what is finer than the map under them: from picture to picture they
    /// are not equally bright.
    Even,
    /// As bright on the whole as the map under them has it at this level, but for what is
    /// finer than that they stand alone: the two were taken under other Suns, and their
    /// shadows do not fit. Their own light and shadow are drawn so many times as strong.
    EvenFrom(u8, f32),
}

/// What is known of a world's surface.
pub(super) struct World {
    pub body: Body,
    /// Maps of the whole of it; the first that can be had is drawn. None: `own` is.
    pub imagery: &'static [EqMap],
    /// Finer maps laid over it, each where the one before has gaps.
    pub details: &'static [EqMap],
    pub laid: Laid,
    /// A picture that comes with the app, drawn where no map can be had.
    pub own: Option<EqMap>,
    pub colours: Colours,
    pub heights: Option<EqMap>,
    /// Asked while `heights` is not published, and never kept on disk.
    pub other_heights: Option<EqMap>,
    pub credit: &'static str,
}

impl World {
    /// The finest of its maps.
    pub fn finest(&self) -> &EqMap {
        let maps = self.imagery.iter().chain(self.details).chain(&self.own);
        maps.max_by_key(|map| map.finest_zoom())
            .unwrap_or(&NO_PICTURE)
    }
}

/// For a world without any map, which there is none of.
static NO_PICTURE: EqMap = picture(&[], 0);

macro_rules! trek {
    ($body:literal, $map:literal, $kind:literal) => {
        concat!(
            "https://trek.nasa.gov/tiles/",
            $body,
            "/EQ/",
            $map,
            "/1.0.0/default/default028mm/{z}/{y}/{x}.",
            $kind
        )
    };
}

/// An archive of our own in the `map-data` release (`scripts/world_maps.py`,
/// `scripts/moon_heights.py`): nobody else serves these.
macro_rules! ours {
    ($name:literal) => {
        concat!(
            "https://github.com/FireflyTheReal/GlobeCraft/releases/download/map-data/globecraft-",
            $name,
            ".pmtiles"
        )
    };
}

macro_rules! maps {
    ($($map:expr),* $(,)?) => {
        const { &[$($map),*] }
    };
}

pub(super) const fn map(template: &'static str, max_level: u8) -> EqMap {
    EqMap {
        from: From::Address(template),
        min_level: 0,
        max_level,
        side: 256,
        crossings: false,
        within_deg: 90.0,
    }
}

const fn archived(address: &'static str, max_level: u8) -> EqMap {
    EqMap {
        side: 512,
        from: From::Archive(address),
        ..map("", max_level)
    }
}

/// Heights stand on the grid's crossings, colours fill its cells.
const fn heights(from: From, max_level: u8) -> EqMap {
    EqMap {
        from,
        min_level: 0,
        max_level,
        side: 512,
        crossings: true,
        within_deg: 90.0,
    }
}

const fn picture(bytes: &'static [u8], max_level: u8) -> EqMap {
    EqMap {
        from: From::Picture(bytes),
        ..map("", max_level)
    }
}

const fn bare(body: Body, credit: &'static str) -> World {
    World {
        body,
        imagery: &[],
        details: &[],
        laid: Laid::Even,
        own: None,
        colours: Colours::Map(1.0),
        heights: None,
        other_heights: None,
        credit,
    }
}

pub(super) static WORLDS: [World; 29] = [
    World {
        imagery: maps![map(
            trek!("Moon", "LRO_WAC_Mosaic_Global_303ppd_v02", "jpg"),
            8
        )],
        details: maps![map(trek!("Moon", "CE2_GRAS_DOM_07m", "jpg"), 11)],
        laid: Laid::EvenFrom(2, 1.0),
        own: Some(picture(
            include_bytes!("../../../../globecraft-render/assets/planets/moon.webp"),
            2,
        )),
        colours: Colours::Own,
        heights: Some(heights(From::Archive(ours!("moon-heights")), 5)),
        ..bare(
            Body::Moon,
            "NASA/GSFC/Arizona State University (LRO) · CNSA/CLEP (Chang’e 2) · Relief: NASA LOLA",
        )
    },
    World {
        imagery: maps![
            archived(ours!("map-mars"), 6),
            map(
                trek!("Mars", "Mars_Viking_MDIM21_ClrMosaic_global_232m", "jpg"),
                7
            )
        ],
        details: maps![EqMap {
            side: 512,
            within_deg: 88.0,
            ..map(
                "https://astro.arcgis.com/arcgis/rest/services/OnMars/CTX/MapServer/tile/{z}/{y}/{x}",
                12,
            )
        }],
        // The coarser map's Sun stands low: its shadows, enlarged, lay over the finer one
        // as dark blurs.
        laid: Laid::EvenFrom(1, 1.6),
        own: Some(picture(
            include_bytes!("../../../../globecraft-render/assets/planets/mars.webp"),
            2,
        )),
        colours: Colours::Coarse([172, 122, 94]),
        heights: Some(heights(From::Archive(ours!("heights-mars")), 6)),
        // Esri's server fails on many tiles of these, and answers one in twenty with that of
        // another place: walls kilometres high stood in the plains.
        other_heights: Some(EqMap {
            min_level: 3,
            ..heights(
                From::Address(
                    "https://astro.arcgis.com/arcgis/rest/services/OnMars/MDEM200M/ImageServer/tile/{z}/{y}/{x}",
                ),
                7,
            )
        }),
        ..bare(
            Body::Mars,
            "CNSA/CLEP/NAOC (Tianwen-1), CDS · NASA/JPL/MSSS/The Murray Lab (CTX) · Relief: NASA MOLA, ESA HRSC, USGS",
        )
    },
    World {
        imagery: maps![map(
            trek!(
                "Mercury",
                "Mercury_MESSENGER_MDIS_Basemap_MD3Color_Mosaic_Global_665m",
                "jpg"
            ),
            5
        )],
        details: maps![map(
            trek!(
                "Mercury",
                "Mercury_MESSENGER_MDIS_Basemap_BDR_Mosaic_Global_166m",
                "jpg"
            ),
            7
        )],
        own: Some(picture(
            include_bytes!("../../../../globecraft-render/assets/planets/globes/mercury.webp"),
            1,
        )),
        colours: Colours::Map(0.4),
        heights: Some(heights(From::Archive(ours!("heights-mercury")), 4)),
        ..bare(
            Body::Mercury,
            "NASA/JHUAPL/Carnegie Institution (MESSENGER) · Relief: USGS",
        )
    },
    World {
        imagery: maps![map(
            trek!(
                "Venus",
                "Venus_Magellan_C3-MDIR_Colorized_Global_Mosaic_4641m",
                "png"
            ),
            4
        )],
        details: maps![
            map(
                trek!("Venus", "Venus_Magellan_LeftLook_mosaic_global_75m", "png"),
                10
            ),
            map(
                trek!("Venus", "Venus_Magellan_RightLook_mosaic_global_75m", "png"),
                10
            ),
            map(
                trek!("Venus", "Venus_Magellan_C3-MDIR_Global_Mosaic_2025m", "png"),
                5
            )
        ],
        own: Some(picture(
            include_bytes!("../../../../globecraft-render/assets/planets/globes/venus-radar.webp"),
            1,
        )),
        colours: Colours::Scale(&[
            [12, 2, 0],
            [77, 18, 10],
            [131, 40, 20],
            [170, 70, 32],
            [201, 105, 46],
            [227, 142, 60],
            [247, 181, 85],
            [255, 220, 117],
            [255, 247, 205],
        ]),
        heights: Some(heights(From::Archive(ours!("heights-venus")), 3)),
        ..bare(Body::Venus, "NASA/JPL/USGS (Magellan radar)")
    },
    World {
        imagery: maps![map(
            trek!("Ceres", "CE_LAMO_G_00N_180E_EQU_CLR_scale.eq", "jpg"),
            7
        )],
        own: Some(picture(
            include_bytes!("../../../../globecraft-render/assets/planets/globes/ceres.webp"),
            1,
        )),
        colours: Colours::Map(1.0),
        heights: Some(heights(From::Archive(ours!("heights-ceres")), 4)),
        ..bare(Body::Ceres, "NASA/JPL-Caltech/UCLA/MPS/DLR/IDA (Dawn)")
    },
    World {
        imagery: maps![map(trek!("Vesta", "VestaHAMOLAMOBlend.eq", "png"), 7)],
        own: Some(picture(
            include_bytes!("../../../../globecraft-render/assets/planets/globes/vesta.webp"),
            1,
        )),
        colours: Colours::Tone([134, 128, 122]),
        heights: Some(heights(From::Archive(ours!("heights-vesta")), 4)),
        ..bare(Body::Vesta, "NASA/JPL-Caltech/UCLA/MPS/DLR/IDA (Dawn)")
    },
    World {
        imagery: maps![archived(ours!("map-jupiter"), 4)],
        own: Some(picture(
            include_bytes!("../../../../globecraft-render/assets/planets/jupiter.webp"),
            2,
        )),
        colours: Colours::Map(1.0),
        ..bare(
            Body::Jupiter,
            "NASA/JPL-Caltech/SSI/SwRI/MSSS/ASI/INAF/JIRAM/Björn Jónsson (CC BY 3.0)",
        )
    },
    World {
        imagery: maps![],
        own: Some(picture(
            include_bytes!("../../../../globecraft-render/assets/planets/saturn.webp"),
            2,
        )),
        colours: Colours::Map(1.0),
        ..bare(Body::Saturn, "Solar System Scope (CC BY 4.0)")
    },
    World {
        imagery: maps![map(
            trek!(
                "Io",
                "Io_GalileoSSI_Voyager_Global_Mosaic_ClrMerge_1km",
                "png"
            ),
            4
        )],
        details: maps![map(
            trek!("Io", "Io_GalileoSSI_Voyager_Global_Mosaic_1km", "png"),
            5
        )],
        own: Some(picture(
            include_bytes!("../../../../globecraft-render/assets/planets/globes/io.webp"),
            1,
        )),
        colours: Colours::Map(1.0),
        ..bare(Body::Io, "NASA/JPL/USGS (Galileo, Voyager)")
    },
    World {
        imagery: maps![map(
            trek!("Europa", "20150218_europa_global_map_20000x10000", "png"),
            3
        )],
        details: maps![map(
            trek!(
                "Europa",
                "Europa_Voyager_GalileoSSI_global_mosaic_500m",
                "png"
            ),
            5
        )],
        own: Some(picture(
            include_bytes!("../../../../globecraft-render/assets/planets/globes/europa.webp"),
            1,
        )),
        colours: Colours::Map(0.8),
        ..bare(Body::Europa, "NASA/JPL/USGS (Galileo, Voyager)")
    },
    World {
        imagery: maps![map(
            trek!(
                "Ganymede",
                "Ganymede_Voyager_GalileoSSI_Global_ClrMosaic_1435m",
                "png"
            ),
            3
        )],
        details: maps![map(
            trek!("Ganymede", "Ganymede_global_equi_000_359m_Juno", "png"),
            6
        )],
        own: Some(picture(
            include_bytes!("../../../../globecraft-render/assets/planets/globes/ganymede.webp"),
            1,
        )),
        colours: Colours::Map(1.0),
        ..bare(Body::Ganymede, "NASA/JPL/USGS (Galileo, Voyager, Juno)")
    },
    World {
        imagery: maps![map(
            trek!(
                "Callisto",
                "Callisto_Voyager_GalileoSSI_global_mosaic_1km",
                "png"
            ),
            5
        )],
        own: Some(picture(
            include_bytes!("../../../../globecraft-render/assets/planets/globes/callisto.webp"),
            1,
        )),
        colours: Colours::Tone([134, 128, 119]),
        ..bare(Body::Callisto, "NASA/JPL/USGS (Galileo, Voyager)")
    },
    World {
        details: maps![map(trek!("Mimas", "MI_170630_DLR_basemap", "jpg"), 4)],
        own: Some(picture(
            include_bytes!("../../../../globecraft-render/assets/planets/globes/mimas.webp"),
            2,
        )),
        colours: Colours::Map(0.6),
        ..bare(
            Body::Mimas,
            "NASA/JPL-Caltech/SSI/DLR (Cassini) · Colours: NASA/JPL-Caltech/SSI/LPI",
        )
    },
    World {
        imagery: maps![map(trek!("Enceladus", "Enceladus_cyl_KH", "jpg"), 5)],
        own: Some(picture(
            include_bytes!("../../../../globecraft-render/assets/planets/globes/enceladus.webp"),
            2,
        )),
        colours: Colours::Map(0.6),
        heights: Some(heights(From::Archive(ours!("heights-enceladus")), 0)),
        ..bare(
            Body::Enceladus,
            "NASA/JPL-Caltech/SSI/LPI (Cassini) · Relief: USGS",
        )
    },
    World {
        details: maps![map(trek!("Tethys", "TE_131203_DLR_basemap", "jpg"), 4)],
        own: Some(picture(
            include_bytes!("../../../../globecraft-render/assets/planets/globes/tethys.webp"),
            2,
        )),
        colours: Colours::Map(0.6),
        ..bare(
            Body::Tethys,
            "NASA/JPL-Caltech/SSI/DLR (Cassini) · Colours: NASA/JPL-Caltech/SSI/LPI",
        )
    },
    World {
        details: maps![map(trek!("Dione", "DI_120723_DLR_basemap", "png"), 5)],
        own: Some(picture(
            include_bytes!("../../../../globecraft-render/assets/planets/globes/dione.webp"),
            2,
        )),
        colours: Colours::Map(0.6),
        ..bare(
            Body::Dione,
            "NASA/JPL-Caltech/SSI/DLR (Cassini) · Colours: NASA/JPL-Caltech/SSI/LPI",
        )
    },
    World {
        details: maps![map(trek!("Rhea", "RH_120803_DLR_basemap", "jpg"), 4)],
        own: Some(picture(
            include_bytes!("../../../../globecraft-render/assets/planets/globes/rhea.webp"),
            2,
        )),
        colours: Colours::Map(0.6),
        ..bare(
            Body::Rhea,
            "NASA/JPL-Caltech/SSI/DLR (Cassini) · Colours: NASA/JPL-Caltech/SSI/LPI",
        )
    },
    World {
        imagery: maps![map(trek!("Titan", "TitanISS2018June.proj.scale", "jpg"), 3)],
        details: maps![archived(ours!("map-titan"), 5)],
        own: Some(picture(
            include_bytes!("../../../../globecraft-render/assets/planets/globes/titan.webp"),
            1,
        )),
        colours: Colours::Tone([168, 128, 72]),
        ..bare(
            Body::Titan,
            "NASA/JPL-Caltech/Univ. Arizona (Cassini, near infrared)",
        )
    },
    World {
        details: maps![map(trek!("Iapetus", "IA_080529_DLR_basemap", "jpg"), 4)],
        own: Some(picture(
            include_bytes!("../../../../globecraft-render/assets/planets/globes/iapetus.webp"),
            2,
        )),
        colours: Colours::Map(0.6),
        ..bare(
            Body::Iapetus,
            "NASA/JPL-Caltech/SSI/DLR (Cassini) · Colours: NASA/JPL-Caltech/SSI/LPI",
        )
    },
    World {
        imagery: maps![],
        own: Some(picture(
            include_bytes!("../../../../globecraft-render/assets/planets/globes/uranus.webp"),
            1,
        )),
        colours: Colours::Map(1.0),
        ..bare(Body::Uranus, "NASA/ESA/STScI OPAL (Hubble, CC BY 4.0)")
    },
    World {
        imagery: maps![],
        own: Some(picture(
            include_bytes!("../../../../globecraft-render/assets/planets/globes/miranda.webp"),
            2,
        )),
        colours: Colours::Map(1.0),
        ..bare(Body::Miranda, "NASA/JPL/USGS (Voyager 2)")
    },
    World {
        imagery: maps![],
        own: Some(picture(
            include_bytes!("../../../../globecraft-render/assets/planets/globes/ariel.webp"),
            2,
        )),
        colours: Colours::Map(1.0),
        ..bare(Body::Ariel, "NASA/JPL/USGS (Voyager 2)")
    },
    World {
        imagery: maps![],
        own: Some(picture(
            include_bytes!("../../../../globecraft-render/assets/planets/globes/umbriel.webp"),
            2,
        )),
        colours: Colours::Map(1.0),
        ..bare(Body::Umbriel, "NASA/JPL/USGS (Voyager 2)")
    },
    World {
        imagery: maps![],
        own: Some(picture(
            include_bytes!("../../../../globecraft-render/assets/planets/globes/titania.webp"),
            2,
        )),
        colours: Colours::Map(1.0),
        ..bare(Body::Titania, "NASA/JPL/USGS (Voyager 2)")
    },
    World {
        imagery: maps![],
        own: Some(picture(
            include_bytes!("../../../../globecraft-render/assets/planets/globes/oberon.webp"),
            2,
        )),
        colours: Colours::Map(1.0),
        ..bare(Body::Oberon, "NASA/JPL/USGS (Voyager 2)")
    },
    World {
        imagery: maps![],
        own: Some(picture(
            include_bytes!("../../../../globecraft-render/assets/planets/globes/neptune.webp"),
            1,
        )),
        colours: Colours::Map(1.0),
        ..bare(Body::Neptune, "NASA/ESA/STScI OPAL (Hubble, CC BY 4.0)")
    },
    World {
        details: maps![archived(ours!("map-triton"), 4)],
        own: Some(picture(
            include_bytes!("../../../../globecraft-render/assets/planets/globes/triton.webp"),
            2,
        )),
        colours: Colours::Map(1.0),
        ..bare(Body::Triton, "NASA/JPL/USGS/LPI (Voyager 2)")
    },
    World {
        details: maps![archived(ours!("map-pluto"), 5)],
        own: Some(picture(
            include_bytes!("../../../../globecraft-render/assets/planets/globes/pluto.webp"),
            2,
        )),
        colours: Colours::Map(1.0),
        heights: Some(heights(From::Archive(ours!("heights-pluto")), 4)),
        ..bare(Body::Pluto, "NASA/JHUAPL/SwRI/LPI (New Horizons)")
    },
    World {
        details: maps![archived(ours!("map-charon"), 4)],
        own: Some(picture(
            include_bytes!("../../../../globecraft-render/assets/planets/globes/charon.webp"),
            2,
        )),
        colours: Colours::Map(1.0),
        heights: Some(heights(From::Archive(ours!("heights-charon")), 4)),
        ..bare(Body::Charon, "NASA/JHUAPL/SwRI/LPI (New Horizons)")
    },
];
