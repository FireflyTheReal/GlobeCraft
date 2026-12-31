//! Ordered, bounded file jobs; native dialogs and applying results stay in app.
mod export;
mod images;
mod link;
mod overlay;
pub(crate) use overlay::{MAX_PICTURE_BYTES, bytes_at, is_web, read_local};
pub mod poster;
pub use link::LinkedPlaces;
pub use overlay::{MAX_PICTURE_SIDE_PX, OverlayPicture, load as load_overlay_picture};
mod screenshot;
pub use export::{ExportContent, ExportFormat, ExportPath};
pub use screenshot::ScreenshotStrips;
mod session;
use globecraft_core::{
    language::Lang,
    placemark::{PlaceModel, Places},
};
pub use images::{ImageSource, ImageTarget, LoadedImage, PlanetSave};
pub use session::RestoredKml;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
};
const PENDING_FILE_JOBS: usize = 4;

pub enum FileOutcome {
    KmlRestored {
        files: Vec<RestoredKml>,
    },
    KmlLoaded {
        path: PathBuf,
        placemarks: Places,
        /// What the file holds that is not among them.
        left_out: Vec<crate::kml::LeftOut>,
    },
    KmlSaved {
        path: PathBuf,
    },
    ImageLoaded {
        target: ImageTarget,
        image: LoadedImage,
    },
    PlanetLoaded {
        planet: crate::planet::LoadedPlanet,
    },
    PlanetSaved {
        path: PathBuf,
    },
    /// Data sources exported (Data pane).
    SourcesSaved {
        path: PathBuf,
        count: usize,
    },
    SourcesLoaded {
        path: PathBuf,
        sources: Vec<crate::user_data::UserLayer>,
    },
    /// Settings exported (File › Export Settings).
    SettingsSaved {
        path: PathBuf,
    },
    SettingsLoaded {
        path: PathBuf,
        settings: Box<crate::settings::Settings>,
    },
    /// What a network link (E6) loaded, or why it could not be loaded.
    LinkLoaded {
        href: String,
        places: LinkedPlaces,
    },
    /// A picture on the ground's picture (E5), or why it could not be had.
    OverlayLoaded {
        href: String,
        picture: OverlayPicture,
    },
    /// A 3D model kept as a place, or why it could not be had.
    ModelLoaded {
        place: Box<PlaceModel>,
        shape: Result<Arc<crate::place_models::ModelShape>, crate::Error>,
    },
    /// Places and ruler paths written as GeoJSON or GPX.
    Exported {
        path: PathBuf,
        places: usize,
        paths: usize,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    RestoreKml,
    OpenKml,
    SaveKml,
    Image(ImageTarget),
    OpenPlanet,
    SavePlanet,
    OpenSources,
    SaveSources,
    OpenSettings,
    SaveSettings,
    Export,
    Overlay,
    Link,
    Model,
}
pub struct FileCompletion {
    pub kind: FileKind,
    pub result: Result<FileOutcome, crate::Error>,
}
enum Job {
    Restore(PathBuf, Lang),
    Open(PathBuf, Lang),
    Save(PathBuf, Places),
    Image(ImageTarget, ImageSource),
    OpenPlanet(PathBuf),
    SavePlanet(PlanetSave),
    OpenSources(PathBuf),
    SaveSources(PathBuf, Vec<crate::user_data::UserLayer>),
    OpenSettings(PathBuf),
    SaveSettings(PathBuf, Box<crate::settings::Settings>),
    Export(PathBuf, ExportFormat, ExportContent),
    Overlay(String),
    Link(String, Lang),
    Model(Box<PlaceModel>),
}
impl Job {
    fn kind(&self) -> FileKind {
        match self {
            Self::Restore(..) => FileKind::RestoreKml,
            Self::Open(..) => FileKind::OpenKml,
            Self::Save(..) => FileKind::SaveKml,
            Self::Image(target, _) => FileKind::Image(*target),
            Self::OpenPlanet(..) => FileKind::OpenPlanet,
            Self::SavePlanet(..) => FileKind::SavePlanet,
            Self::OpenSources(..) => FileKind::OpenSources,
            Self::SaveSources(..) => FileKind::SaveSources,
            Self::OpenSettings(..) => FileKind::OpenSettings,
            Self::SaveSettings(..) => FileKind::SaveSettings,
            Self::Export(..) => FileKind::Export,
            Self::Overlay(..) => FileKind::Overlay,
            Self::Link(..) => FileKind::Link,
            Self::Model(..) => FileKind::Model,
        }
    }
    fn run(self) -> Result<FileOutcome, crate::Error> {
        match self {
            Self::Restore(path, lang) => session::restore(&path, lang),
            Self::Open(path, lang) => {
                let path = std::path::absolute(path)?;
                let (placemarks, left_out) = crate::kml::read_kml(&path.to_string_lossy(), lang)?;
                Ok(FileOutcome::KmlLoaded {
                    path,
                    placemarks,
                    left_out,
                })
            }
            Self::Save(path, marks) => {
                let path = std::path::absolute(path)?;
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                crate::kml::save_kml(&path.to_string_lossy(), &marks)?;
                Ok(FileOutcome::KmlSaved { path })
            }
            Self::Image(target, source) => {
                let encoded = source.read()?;
                let pixels = crate::bounded::image(&encoded, crate::bounded::ImageLimit::WORLD)?
                    .into_rgba8();
                Ok(FileOutcome::ImageLoaded {
                    target,
                    image: LoadedImage { pixels, encoded },
                })
            }
            Self::OpenPlanet(path) => Ok(FileOutcome::PlanetLoaded {
                planet: crate::planet::load_planet(&path)?,
            }),
            Self::SavePlanet(PlanetSave {
                path,
                name,
                texture,
                sky,
            }) => {
                let texture = texture.read()?;
                let sky = sky.map(ImageSource::read).transpose()?.unwrap_or_default();
                let document = crate::planet::encode_planet(
                    &name,
                    texture.as_ref().clone(),
                    sky.as_ref().clone(),
                )?;
                crate::paths::write_atomic(&path, &document, false)?;
                Ok(FileOutcome::PlanetSaved { path })
            }
            Self::OpenSources(path) => Ok(FileOutcome::SourcesLoaded {
                sources: crate::user_data::import_sources(&std::fs::read(&path)?)?,
                path,
            }),
            Self::SaveSources(path, sources) => {
                let document = crate::user_data::export_sources(&sources);
                crate::paths::write_atomic(&path, &document, false)?;
                Ok(FileOutcome::SourcesSaved {
                    path,
                    count: sources.len(),
                })
            }
            Self::OpenSettings(path) => Ok(FileOutcome::SettingsLoaded {
                settings: Box::new(crate::settings::Settings::import(&std::fs::read(&path)?)?),
                path,
            }),
            Self::SaveSettings(path, settings) => {
                crate::paths::write_atomic(&path, &settings.export()?, false)?;
                Ok(FileOutcome::SettingsSaved { path })
            }
            Self::Export(path, format, content) => {
                let path = std::path::absolute(path)?;
                // Encoded whole before the destination is touched.
                let bytes = content.encode(format)?;
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                crate::paths::write_atomic(&path, &bytes, false)?;
                let (places, paths) = content.counts();
                Ok(FileOutcome::Exported {
                    path,
                    places,
                    paths,
                })
            }
            Self::Overlay(_) | Self::Link(..) | Self::Model(_) => Err(crate::Error::msg(
                "this is loaded by the file worker's loop",
            )),
        }
    }
}
pub struct FileJobs {
    sender: tokio::sync::mpsc::Sender<Job>,
    outstanding: Arc<AtomicUsize>,
}
impl FileJobs {
    pub fn new(
        runtime: &tokio::runtime::Handle,
        repaint: impl Fn() + Send + Sync + 'static,
    ) -> (Self, mpsc::Receiver<FileCompletion>) {
        let (sender, mut jobs) = tokio::sync::mpsc::channel::<Job>(PENDING_FILE_JOBS);
        let (results, receiver) = mpsc::channel();
        let repaint: Arc<dyn Fn() + Send + Sync> = Arc::new(repaint);
        let outstanding = Arc::new(AtomicUsize::new(0));
        let worker_outstanding = outstanding.clone();
        runtime.spawn(async move {
            while let Some(job) = jobs.recv().await {
                let kind = job.kind();
                let result = match job {
                    // Downloaded without holding a CPU worker.
                    Job::Overlay(href) => Ok(FileOutcome::OverlayLoaded {
                        picture: overlay::load(&href).await,
                        href,
                    }),
                    Job::Link(href, lg) => Ok(FileOutcome::LinkLoaded {
                        places: link::load(&href, lg).await,
                        href,
                    }),
                    Job::Model(place) => Ok(FileOutcome::ModelLoaded {
                        shape: crate::place_models::load((*place).clone()).await,
                        place,
                    }),
                    job => crate::cpu::run(crate::cpu::Service::Files, move || job.run()).await,
                };
                let published = results.send(FileCompletion { kind, result });
                worker_outstanding.fetch_sub(1, Ordering::Release);
                if published.is_err() {
                    return;
                }
                repaint();
            }
        });
        (
            Self {
                sender,
                outstanding,
            },
            receiver,
        )
    }
    fn reserve(&self) -> Result<tokio::sync::mpsc::Permit<'_, Job>, crate::Error> {
        self.sender.try_reserve().map_err(|error| match error {
            tokio::sync::mpsc::error::TrySendError::Full(_) => {
                crate::Error::msg("file job queue is full")
            }
            tokio::sync::mpsc::error::TrySendError::Closed(_) => {
                crate::Error::msg("file service is unavailable")
            }
        })
    }
    /// Includes queued and active work; restart waits without blocking the UI.
    pub fn is_busy(&self) -> bool {
        self.outstanding.load(Ordering::Acquire) != 0
    }
    fn submit(&self, job: Job) -> Result<(), crate::Error> {
        let permit = self.reserve()?;
        self.outstanding.fetch_add(1, Ordering::Release);
        permit.send(job);
        Ok(())
    }
    /// Restore saved sources on the ordered file worker, without blocking the UI.
    pub fn restore_kml(&self, lang: Lang) -> Result<(), crate::Error> {
        self.submit(Job::Restore(
            crate::paths::config_dir().join("open-kml.json"),
            lang,
        ))
    }
    pub fn open_kml(&self, path: PathBuf, lang: Lang) -> Result<(), crate::Error> {
        self.submit(Job::Open(path, lang))
    }
    pub fn save_kml(&self, path: PathBuf, marks: &Places) -> Result<(), crate::Error> {
        self.submit(Job::Save(path, marks.clone()))
    }
    pub fn load_image(&self, target: ImageTarget, source: ImageSource) -> Result<(), crate::Error> {
        self.submit(Job::Image(target, source))
    }
    /// Reads the picture of a picture on the ground (a file, `archive.kmz#entry` or a
    /// web address); it comes back as [`FileOutcome::OverlayLoaded`].
    pub fn load_overlay(&self, href: String) -> Result<(), crate::Error> {
        self.submit(Job::Overlay(href))
    }
    /// Reads the 3D model of `place` with its pictures; it comes back as
    /// [`FileOutcome::ModelLoaded`].
    pub fn load_model(&self, place: PlaceModel) -> Result<(), crate::Error> {
        self.submit(Job::Model(Box::new(place)))
    }
    /// Loads what a network link points to; it comes back as
    /// [`FileOutcome::LinkLoaded`].
    pub fn load_link(&self, href: String, lg: Lang) -> Result<(), crate::Error> {
        self.submit(Job::Link(href, lg))
    }
    pub fn open_planet(&self, path: PathBuf) -> Result<(), crate::Error> {
        self.submit(Job::OpenPlanet(path))
    }
    pub fn save_planet(&self, snapshot: PlanetSave) -> Result<(), crate::Error> {
        self.submit(Job::SavePlanet(snapshot))
    }
    /// Reads an exported list of data sources.
    pub fn open_settings(&self, path: PathBuf) -> Result<(), crate::Error> {
        self.submit(Job::OpenSettings(path))
    }
    pub fn save_settings(
        &self,
        path: PathBuf,
        settings: &crate::settings::Settings,
    ) -> Result<(), crate::Error> {
        self.submit(Job::SaveSettings(path, Box::new(settings.clone())))
    }
    pub fn open_sources(&self, path: PathBuf) -> Result<(), crate::Error> {
        self.submit(Job::OpenSources(path))
    }
    /// Writes `sources` as a list others can import.
    pub fn save_sources(
        &self,
        path: PathBuf,
        sources: Vec<crate::user_data::UserLayer>,
    ) -> Result<(), crate::Error> {
        self.submit(Job::SaveSources(path, sources))
    }
    /// Writes places and ruler paths for other programs, in `format`.
    pub fn export(
        &self,
        path: PathBuf,
        format: ExportFormat,
        content: ExportContent,
    ) -> Result<(), crate::Error> {
        self.submit(Job::Export(path, format, content))
    }
}

#[cfg(test)]
mod tests;
