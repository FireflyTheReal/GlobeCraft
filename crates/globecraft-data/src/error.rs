//! Preserve typed causes until the application formats a user-facing status.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("{}", json_in_words(.0))]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Image(#[from] image::ImageError),
    /// Its address without the query: several services carry the user's key there.
    #[error(transparent)]
    Http(reqwest::Error),
    #[error(transparent)]
    Png(#[from] png::EncodingError),
    #[error(transparent)]
    Xml(#[from] quick_xml::Error),
    #[error(transparent)]
    Coordinates(#[from] globecraft_core::coordinates::CoordinateError),
    #[error(transparent)]
    Kml(#[from] ::kml::Error),
    #[error(transparent)]
    Zip(#[from] zip::result::ZipError),
    #[error(transparent)]
    PrefixIndex(#[from] fst::Error),
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
    #[error(transparent)]
    SqliteWorker(#[from] tokio_rusqlite::Error),
    #[error(transparent)]
    Task(#[from] tokio::task::JoinError),
    /// A response longer than the caller accepts; nothing of it is used.
    #[error("the response exceeds {limit} bytes")]
    TooLarge { limit: u64 },
    /// Work offline is on: no request was made.
    #[error("GlobeCraft is set to work offline")]
    Offline,
    /// A layer needs a key for this service and none was typed.
    #[error("this layer needs a {service} key: add it in Settings → Keys")]
    MissingKey { service: &'static str },
    /// A file or service in a version or encoding GlobeCraft does not read.
    #[error("{0}")]
    Unsupported(String),
    /// Anything else, described in words; nothing reacts to these by type.
    #[error("{0}")]
    Message(String),
}
/// A service that is down often answers with nothing, which serde calls "EOF while
/// parsing a value at line 1 column 0".
fn json_in_words(error: &serde_json::Error) -> String {
    if error.is_eof() && error.line() <= 1 && error.column() == 0 {
        "the service sent an empty answer; it may be down".to_owned()
    } else {
        error.to_string()
    }
}
impl From<reqwest::Error> for Error {
    fn from(mut error: reqwest::Error) -> Self {
        if let Some(address) = error.url_mut() {
            address.set_query(None);
        }
        Self::Http(error)
    }
}
impl Error {
    /// An [`Error::Message`]. There is deliberately no `From<String>`, so `?` cannot
    /// turn a plain string into an error by accident.
    pub fn msg(text: impl Into<String>) -> Self {
        Self::Message(text.into())
    }
    /// The server has nothing at that address (404).
    pub fn is_not_found(&self) -> bool {
        matches!(self, Self::Http(error) if error.status() == Some(reqwest::StatusCode::NOT_FOUND))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::error::Error as _;
    #[test]
    fn io_errors_keep_their_source_and_display() {
        let io = std::io::Error::new(std::io::ErrorKind::NotFound, "missing tile");
        let error = Error::from(io);
        assert_eq!(error.to_string(), "missing tile");
        assert!(matches!(error, Error::Io(_)));
        // Transparent errors delegate their display to the original cause.
        assert!(error.source().is_none());
    }
    #[test]
    fn an_empty_answer_is_told_in_words() {
        let error = |text: &str| Error::from(serde_json::from_str::<u8>(text).unwrap_err());
        assert!(error("").to_string().contains("empty answer"));
        assert!(error("{").to_string().contains("line 1"));
    }
    #[tokio::test]
    async fn http_errors_leave_out_the_query_with_its_key() {
        // Nothing listens on port 9 of the local machine: the request fails at once.
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let failed = client
            .get("http://127.0.0.1:9/list?key=SECRET")
            .send()
            .await
            .unwrap_err();
        let shown = Error::from(failed).to_string();
        assert!(shown.contains("127.0.0.1:9/list"), "{shown}");
        assert!(!shown.contains("SECRET"), "{shown}");
    }
}
