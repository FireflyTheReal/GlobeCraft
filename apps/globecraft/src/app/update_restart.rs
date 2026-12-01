//! Save through the existing file service, then use the ordinary window close.
use super::App;
use eframe::egui;
use globecraft_data::files::{FileKind, FileOutcome};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

#[derive(Default)]
pub(crate) struct RestartRequest {
    pub(crate) requested: AtomicBool,
    pub(crate) error: Mutex<Option<String>>,
    pub(crate) planet: Mutex<Option<PathBuf>>,
    pub(crate) installed_version: Mutex<Option<String>>,
    pub(crate) settings: Mutex<Option<globecraft_data::settings::Settings>>,
    /// Why the saved settings could not be used at startup, for the status bar.
    pub(crate) load_problem: Mutex<Option<String>>,
}

/// Updates (roadmap 10.2: one of the feature states split out of `App`): the service
/// that finds and installs them, and the restart that finishes one.
pub(super) struct UpdatesState {
    pub(super) service: globecraft_data::updater::UpdateService,
    pub(super) restart: UpdateRestart,
}

pub(super) struct UpdateRestart {
    pub(super) request: Arc<RestartRequest>,
    saving: bool,
    kml: Option<PathBuf>,
    planet: Option<PathBuf>,
    pub(super) error: Option<String>,
}
impl UpdateRestart {
    pub(super) fn new(request: Arc<RestartRequest>) -> Self {
        let error = request
            .error
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        Self {
            request,
            saving: false,
            kml: None,
            planet: None,
            error,
        }
    }
    pub(super) fn is_saving(&self) -> bool {
        self.saving
    }
    pub(super) fn file_completed(
        &mut self,
        kind: FileKind,
        result: &Result<FileOutcome, globecraft_data::Error>,
    ) {
        if !self.saving {
            return;
        }
        match result {
            Ok(FileOutcome::KmlSaved { path }) if self.kml.as_ref() == Some(path) => {
                self.kml = None
            }
            Ok(FileOutcome::PlanetSaved { path }) if self.planet.as_ref() == Some(path) => {
                self.planet = None
            }
            Err(error) if matches!(kind, FileKind::SaveKml | FileKind::SavePlanet) => {
                self.saving = false;
                self.error = Some(format!("Save before restart failed: {error}"));
            }
            _ => {}
        }
    }
}
impl App {
    pub(super) fn request_update_restart(&mut self, ctx: &egui::Context) {
        if !matches!(
            self.updates.service.state(),
            globecraft_data::updater::UpdateState::ReadyToRestart { .. }
        ) || self.updates.restart.saving
        {
            return;
        }
        if self.files.jobs.is_busy() {
            self.updates.restart.error = Some(
                "Wait for file operations to finish, then click Restart to update again.".into(),
            );
            return;
        }
        // Choose both destinations first. Canceling either leaves the app running.
        let kml = if self.places.items.is_empty() {
            None
        } else {
            let Some(path) = self.choose_kml_save_path() else {
                return;
            };
            match std::path::absolute(path) {
                Ok(path) => Some(path),
                Err(error) => {
                    self.updates.restart.error =
                        Some(format!("Unable to resolve save path: {error}"));
                    return;
                }
            }
        };
        let planet = if self.explorer.has_custom_document() {
            let Some(mut path) = super::explorer::planet_dialog()
                .set_file_name("my-planet.globeplanet")
                .save_file()
            else {
                return;
            };
            if path.extension().is_none() {
                path.set_extension("globeplanet");
            }
            Some(path)
        } else {
            None
        };
        let result = (|| -> Result<(), globecraft_data::Error> {
            if let Some(path) = &kml {
                self.files.jobs.save_kml(path.clone(), &self.places.items)?;
                self.places.kml_session.submitted();
            }
            if let Some(path) = &planet {
                self.files
                    .jobs
                    .save_planet(self.explorer.save_snapshot(path.clone()))?;
            }
            Ok(())
        })();
        if let Err(error) = result {
            self.updates.restart.error = Some(format!("Save before restart failed: {error}"));
            return;
        }
        *self
            .updates
            .restart
            .request
            .planet
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = planet.clone();
        self.updates.restart.kml = kml;
        self.updates.restart.planet = planet;
        self.updates.restart.saving = true;
        self.updates.restart.error = None;
        ctx.request_repaint();
    }
    pub(super) fn poll_update_restart(&mut self, ctx: &egui::Context) {
        if self.updates.restart.saving
            && self.updates.restart.kml.is_none()
            && self.updates.restart.planet.is_none()
            && !self.files.jobs.is_busy()
        {
            self.saved.writer.settings(&self.settings_to_save());
            *self
                .updates
                .restart
                .request
                .settings
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(self.settings.clone());
            if let globecraft_data::updater::UpdateState::ReadyToRestart { version } =
                self.updates.service.state()
            {
                *self
                    .updates
                    .restart
                    .request
                    .installed_version
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(version.clone());
            }
            self.updates
                .restart
                .request
                .requested
                .store(true, Ordering::Release);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restart_requires_matching_save_success_and_stays_open_on_failure() {
        let mut restart = UpdateRestart::new(Arc::new(RestartRequest::default()));
        restart.saving = true;
        restart.kml = Some("chosen.kml".into());
        restart.file_completed(
            FileKind::SaveKml,
            &Ok(FileOutcome::KmlSaved {
                path: "other.kml".into(),
            }),
        );
        assert!(restart.kml.is_some());
        restart.file_completed(
            FileKind::SaveKml,
            &Err(globecraft_data::Error::msg("disk full")),
        );
        assert!(!restart.saving);
        assert!(restart.error.unwrap().contains("disk full"));
        assert!(!restart.request.requested.load(Ordering::Acquire));
    }
}
