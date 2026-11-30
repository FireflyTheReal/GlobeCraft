//! Desktop widgets. The window is laid out like RustGIS: a header, a ribbon of command tabs,
//! panes on either side of the globe and a status bar.
pub(in crate::app) mod add_data;
pub(in crate::app) mod aircraft;
pub(in crate::app) mod altitude;
#[cfg(feature = "assistant")]
mod assistant_pane;
mod brand;
mod chrome;
mod compass;
mod coordinate_display;
mod cursor;
mod data_pane;
pub(in crate::app) mod data_sources;
pub(in crate::app) mod focus;
pub(in crate::app) mod icons;
pub(in crate::app) mod layers_pane;
mod measure_pane;
mod navigation;
pub(in crate::app) mod palette;
mod panes;
mod paths;
mod places;
mod places_pane;
mod ribbon;
mod ribbon_side;
mod ribbon_tabs;
pub(in crate::app) mod topics;
#[cfg(test)]
pub(in crate::app) use navigation::tilt_arc_point;
pub(in crate::app) use ribbon_tabs::short_layer_label;
pub(in crate::app) mod ribbon_tools;
pub(in crate::app) mod ruler;
mod scale_slider;
mod search_bar;
mod selection;
pub(in crate::app) mod settings;
mod status;
mod status_menus;
mod suggestions;
pub(in crate::app) mod surface;
pub(in crate::app) mod theme;
pub(in crate::app) mod tile_diagnostics;
pub(in crate::app) mod timeline;
mod timeline_track;
mod updater;
pub(in crate::app) mod widgets;
pub(in crate::app) mod window_chrome;
mod windows;
