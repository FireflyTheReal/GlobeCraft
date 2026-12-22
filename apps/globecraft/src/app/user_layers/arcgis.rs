//! Adding an ArcGIS service as a layer: it is asked first how it is drawn, and becomes
//! a layer when it has answered.
use crate::app::App;
use globecraft_core::commands::params::AddData;
use globecraft_data::user_data::{UserLayer, arcgis_map, service_address};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

/// The services asked and not yet layers, by address.
#[derive(Default)]
pub(in crate::app) struct Adding(Vec<(String, Answer)>);

type Answer = Arc<Mutex<Option<Result<UserLayer, String>>>>;

impl Adding {
    /// Whether the service at `address` is being asked.
    pub(in crate::app) fn asks(&self, address: &str) -> bool {
        self.0.iter().any(|(asked, _)| asked == address)
    }
}

impl App {
    /// `data.add` with an ArcGIS service's address.
    pub(super) fn add_arcgis_layer(&mut self, p: &AddData) -> Result<Value, String> {
        let service = p
            .url
            .as_deref()
            .and_then(service_address)
            .ok_or("url must be the https:// address of an ArcGIS MapServer or ImageServer")?;
        if self.user_layers.arcgis.asks(&service) {
            return Ok(json!({"adding": service}));
        }
        let (name, credit) = (p.name.clone(), p.attribution.clone());
        let answer = Answer::default();
        self.user_layers
            .arcgis
            .0
            .push((service.clone(), answer.clone()));
        let (address, ctx) = (service.clone(), self.ctx.clone());
        self.runtime.spawn(async move {
            let layer = arcgis_map(address)
                .await
                .map_err(|error| error.to_string())
                .map(|map| UserLayer {
                    id: 0,
                    name: name.unwrap_or(map.name),
                    source: map.source,
                    visible: true,
                    opacity: 1.0,
                    attribution: credit
                        .filter(|credit| !credit.trim().is_empty())
                        .unwrap_or(map.credit),
                    color: "#ffb000".into(),
                    preset: None,
                });
            if let Ok(mut answer) = answer.lock() {
                *answer = Some(layer);
            }
            ctx.request_repaint();
        });
        Ok(json!({"adding": service}))
    }

    /// Makes layers of the services that have answered.
    pub(in crate::app) fn receive_arcgis_layers(&mut self) {
        let mut answered = Vec::new();
        self.user_layers.arcgis.0.retain(|(_, answer)| {
            let done = answer.lock().ok().and_then(|mut answer| answer.take());
            let waiting = done.is_none();
            answered.extend(done);
            waiting
        });
        for answer in answered {
            self.status = match answer {
                Ok(layer) => {
                    let name = layer.name.clone();
                    self.add_user_layer(layer);
                    self.lang
                        .format("add-data-added-status", &[("name", name.into())])
                }
                Err(error) => self
                    .lang
                    .format("add-data-test-failed", &[("error", error.into())]),
            };
        }
    }
}
