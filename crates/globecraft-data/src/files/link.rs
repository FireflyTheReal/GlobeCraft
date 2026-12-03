//! Network links (E6): what a link points to, read from the web, a file or a KMZ's
//! entry and parsed as places.
use globecraft_core::{language::Lang, placemark::Places};

/// Bytes read for one load of a link at most (download, file or archive entry).
const MAX_LINK_BYTES: u64 = 64 * 1024 * 1024;

/// What a link loaded, or why it could not be loaded.
pub type LinkedPlaces = Result<Places, crate::Error>;

/// The places at `href`: downloaded (the user-data rules: https or the user's own
/// servers, no redirects into local addresses) or read, then parsed on the file
/// service's CPU workers.
pub(super) async fn load(href: &str, lg: Lang) -> LinkedPlaces {
    let bytes = if super::overlay::is_web(href) {
        let client = crate::http::client(crate::http::Policy::UserData)?;
        crate::http::body(client.get(href), MAX_LINK_BYTES).await?
    } else {
        let href = href.to_owned();
        crate::cpu::run(crate::cpu::Service::Files, move || {
            super::overlay::read_local(&href, MAX_LINK_BYTES)
        })
        .await?
    };
    let href = href.to_owned();
    crate::cpu::run(crate::cpu::Service::Files, move || {
        crate::kml::parse_linked(bytes, &href, lg)
    })
    .await
}
