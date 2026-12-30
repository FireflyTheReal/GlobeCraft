//! Keys for services that need one (roadmap adapter D): TomTom traffic, and later
//! others. A key comes from the environment
//! (`GLOBECRAFT_<SERVICE>_KEY`) or from Settings -> Keys, which saves it in
//! `service-keys.json` beside the caches (readable by the user only), never in
//! `settings.json`. Addresses name a key as `{key:<service>}`; it is filled in only
//! when a request is made, so a saved layer never holds the key itself.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, RwLock};

/// A service that needs a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyedService {
    /// In `{key:<id>}`, the environment variable and the keys file.
    pub id: &'static str,
    /// Display name and what the key is for: translation keys.
    pub name_key: &'static str,
    pub help_key: &'static str,
    /// Where a key is had (free for all of these): a sign-up page, or an address to
    /// ask by email.
    pub signup_url: &'static str,
    /// The only hosts an address may name for the key to be filled in: a key is sent
    /// to its own service and nowhere else.
    pub hosts: &'static [&'static str],
}

pub const TOMTOM: &str = "tomtom";
pub const MAPILLARY: &str = "mapillary";
pub const WINDY: &str = "windy";
pub const WSDOT: &str = "wsdot";
pub const OHGO: &str = "ohgo";
pub const TRIPCHECK: &str = "tripcheck";
pub const NSW: &str = "nsw";
pub const QLD: &str = "qldtraffic";
pub const KOREA_ITS: &str = "korea_its";
pub const TRAFIKVERKET: &str = "trafikverket";
pub const FAA: &str = "faa_weathercams";
pub const VEGVESEN: &str = "vegvesen_datex";
pub const OTTAWA: &str = "ottawa_opendata";
pub const NPS: &str = "nps";
pub const ONTHESNOW: &str = "onthesnow_partner";
pub const OPENAQ: &str = "openaq";
pub const EUMETSAT: &str = "eumetsat";

pub static SERVICES: &[KeyedService] = &[
    KeyedService {
        id: TOMTOM,
        name_key: "keys-tomtom",
        help_key: "keys-tomtom-help",
        signup_url: "https://developer.tomtom.com/",
        hosts: &["api.tomtom.com"],
    },
    KeyedService {
        id: MAPILLARY,
        name_key: "keys-mapillary",
        help_key: "keys-mapillary-help",
        signup_url: "https://www.mapillary.com/dashboard/developers",
        hosts: &["tiles.mapillary.com", "graph.mapillary.com"],
    },
    KeyedService {
        id: WINDY,
        name_key: "keys-windy",
        help_key: "keys-windy-help",
        signup_url: "https://api.windy.com/keys",
        // Sent in the `x-windy-api-key` header of its webcam API only.
        hosts: &["api.windy.com"],
    },
    KeyedService {
        id: WSDOT,
        name_key: "keys-wsdot",
        help_key: "keys-wsdot-help",
        signup_url: "https://wsdot.wa.gov/traffic/api/",
        // Its access code goes in the `AccessCode` query of its camera list only.
        hosts: &["wsdot.wa.gov"],
    },
    KeyedService {
        id: OHGO,
        name_key: "keys-ohgo",
        help_key: "keys-ohgo-help",
        signup_url: "https://publicapi.ohgo.com/docs/registration",
        // Sent in the `Authorization: APIKEY` header of its camera list only.
        hosts: &["publicapi.ohgo.com"],
    },
    KeyedService {
        id: TRIPCHECK,
        name_key: "keys-tripcheck",
        help_key: "keys-tripcheck-help",
        signup_url: "https://apiportal.odot.state.or.us/",
        // Sent in the `Ocp-Apim-Subscription-Key` header of its camera list only.
        hosts: &["api.odot.state.or.us"],
    },
    KeyedService {
        id: NSW,
        name_key: "keys-nsw",
        help_key: "keys-nsw-help",
        signup_url: "https://opendata.transport.nsw.gov.au/",
        // Sent in the `Authorization: apikey` header of its camera list only.
        hosts: &["api.transport.nsw.gov.au"],
    },
    KeyedService {
        id: QLD,
        name_key: "keys-qldtraffic",
        help_key: "keys-qldtraffic-help",
        signup_url: "https://qldtraffic.qld.gov.au/more/Developers-and-Data.html",
        // Goes in the `apikey` query of its camera lists only.
        hosts: &["api.qldtraffic.qld.gov.au"],
    },
    KeyedService {
        id: KOREA_ITS,
        name_key: "keys-korea-its",
        help_key: "keys-korea-its-help",
        signup_url: "https://www.its.go.kr/opendata/",
        // Goes in the `apiKey` query of its camera list only.
        hosts: &["openapi.its.go.kr:9443"],
    },
    KeyedService {
        id: "ibi_ontario",
        name_key: "keys-ibi-ontario",
        help_key: "keys-ibi-help",
        signup_url: "https://511on.ca/developers/doc",
        // Goes in the `key` query of its camera list only.
        hosts: &["511on.ca"],
    },
    KeyedService {
        id: "ibi_alberta",
        name_key: "keys-ibi-alberta",
        help_key: "keys-ibi-help",
        signup_url: "https://511.alberta.ca/developers/doc",
        // Goes in the `key` query of its camera list only.
        hosts: &["511.alberta.ca"],
    },
    KeyedService {
        id: "ibi_yukon",
        name_key: "keys-ibi-yukon",
        help_key: "keys-ibi-help",
        signup_url: "https://511yukon.ca/developers/doc",
        // Goes in the `key` query of its camera list only.
        hosts: &["511yukon.ca"],
    },
    KeyedService {
        id: "ibi_newbrunswick",
        name_key: "keys-ibi-newbrunswick",
        help_key: "keys-ibi-help",
        signup_url: "https://511.gnb.ca/developers/doc",
        // Goes in the `key` query of its camera list only.
        hosts: &["511.gnb.ca"],
    },
    KeyedService {
        id: "ibi_newfoundland",
        name_key: "keys-ibi-newfoundland",
        help_key: "keys-ibi-help",
        signup_url: "https://511nl.ca/developers/doc",
        // Goes in the `key` query of its camera list only.
        hosts: &["511nl.ca"],
    },
    KeyedService {
        id: "ibi_georgia",
        name_key: "keys-ibi-georgia",
        help_key: "keys-ibi-help",
        signup_url: "https://511ga.org/developers/doc",
        // Goes in the `key` query of its camera list only.
        hosts: &["511ga.org"],
    },
    KeyedService {
        id: "ibi_arizona",
        name_key: "keys-ibi-arizona",
        help_key: "keys-ibi-help",
        signup_url: "https://az511.gov/developers/doc",
        // Goes in the `key` query of its camera list only.
        hosts: &["az511.gov"],
    },
    KeyedService {
        id: "ibi_nevada",
        name_key: "keys-ibi-nevada",
        help_key: "keys-ibi-help",
        signup_url: "https://www.nvroads.com/developers/doc",
        // Goes in the `key` query of its camera list only.
        hosts: &["www.nvroads.com"],
    },
    KeyedService {
        id: "ibi_utah",
        name_key: "keys-ibi-utah",
        help_key: "keys-ibi-help",
        signup_url: "https://udottraffic.utah.gov/developers/doc",
        // Goes in the `key` query of its camera list only.
        hosts: &["udottraffic.utah.gov"],
    },
    KeyedService {
        id: "ibi_wisconsin",
        name_key: "keys-ibi-wisconsin",
        help_key: "keys-ibi-help",
        signup_url: "https://511wi.gov/developers/doc",
        // Goes in the `key` query of its camera list only.
        hosts: &["511wi.gov"],
    },
    KeyedService {
        id: "ibi_idaho",
        name_key: "keys-ibi-idaho",
        help_key: "keys-ibi-help",
        signup_url: "https://511.idaho.gov/developers/doc",
        // Goes in the `key` query of its camera list only.
        hosts: &["511.idaho.gov"],
    },
    KeyedService {
        id: "ibi_louisiana",
        name_key: "keys-ibi-louisiana",
        help_key: "keys-ibi-help",
        signup_url: "https://511la.org/developers/doc",
        // Goes in the `key` query of its camera list only.
        hosts: &["511la.org"],
    },
    KeyedService {
        id: "ibi_pennsylvania",
        name_key: "keys-ibi-pennsylvania",
        help_key: "keys-ibi-help",
        signup_url: "https://511pa.com/developers/doc",
        // Goes in the `key` query of its camera list only.
        hosts: &["511pa.com"],
    },
    KeyedService {
        id: "ibi_florida",
        name_key: "keys-ibi-florida",
        help_key: "keys-ibi-help",
        signup_url: "https://fl511.com/developers/doc",
        // Goes in the `key` query of its camera list only.
        hosts: &["fl511.com"],
    },
    KeyedService {
        id: "ibi_connecticut",
        name_key: "keys-ibi-connecticut",
        help_key: "keys-ibi-help",
        signup_url: "https://ctroads.org/developers/doc",
        // Goes in the `key` query of its camera list only.
        hosts: &["ctroads.org"],
    },
    KeyedService {
        id: "ibi_newengland",
        name_key: "keys-ibi-newengland",
        help_key: "keys-ibi-help",
        signup_url: "https://newengland511.org/developers/doc",
        // Goes in the `key` query of its camera list only.
        hosts: &["newengland511.org"],
    },
    KeyedService {
        id: "ibi_alaska",
        name_key: "keys-ibi-alaska",
        help_key: "keys-ibi-alaska-help",
        signup_url: "https://511.alaska.gov/developers/doc",
        // Goes in the `key` query of its camera list only.
        hosts: &["511.alaska.gov"],
    },
    KeyedService {
        id: TRAFIKVERKET,
        name_key: "keys-trafikverket",
        help_key: "keys-trafikverket-help",
        signup_url: "https://data.trafikverket.se/oauth2/Account/register",
        // Goes in the body of its camera query only.
        hosts: &["api.trafikinfo.trafikverket.se"],
    },
    KeyedService {
        id: "ibi_manitoba",
        name_key: "keys-ibi-manitoba",
        help_key: "keys-ibi-help",
        signup_url: "https://www.manitoba511.ca/developers/doc",
        // Goes in the `key` query of its camera list only.
        hosts: &["www.manitoba511.ca"],
    },
    KeyedService {
        id: "ibi_saskatchewan",
        name_key: "keys-ibi-saskatchewan",
        help_key: "keys-ibi-help",
        signup_url: "https://hotline.gov.sk.ca/developers/doc",
        // Goes in the `key` query of its camera list only.
        hosts: &["hotline.gov.sk.ca"],
    },
    KeyedService {
        id: FAA,
        name_key: "keys-faa",
        help_key: "keys-faa-help",
        signup_url: "mailto:9-AJO-WCAM-ProgramOffice@faa.gov",
        // Sent as `Authorization: Bearer` to its camera list only.
        hosts: &["weathercams.faa.gov"],
    },
    KeyedService {
        id: VEGVESEN,
        name_key: "keys-vegvesen",
        help_key: "keys-vegvesen-help",
        signup_url: "mailto:datex@vegvesen.no",
        // "user:password", sent as HTTP Basic to its camera list only.
        hosts: &["datex-server-get-v3-1.atlas.vegvesen.no"],
    },
    KeyedService {
        id: "ibi_novascotia",
        name_key: "keys-ibi-novascotia",
        help_key: "keys-ibi-help",
        signup_url: "https://511.novascotia.ca/developers/doc",
        // Goes in the `key` query of its camera list only.
        hosts: &["511.novascotia.ca"],
    },
    KeyedService {
        id: "ibi_southafrica",
        name_key: "keys-ibi-southafrica",
        help_key: "keys-ibi-help",
        signup_url: "https://www.i-traffic.co.za/developers/doc",
        // Goes in the `key` query of its camera list only.
        hosts: &["www.i-traffic.co.za"],
    },
    KeyedService {
        id: "ibi_northcarolina",
        name_key: "keys-ibi-northcarolina",
        help_key: "keys-ibi-help",
        signup_url: "https://www.drivenc.gov/developers/doc",
        // Goes in the `key` query of its camera list only.
        hosts: &["www.drivenc.gov"],
    },
    KeyedService {
        id: OTTAWA,
        name_key: "keys-ottawa",
        help_key: "keys-ottawa-help",
        signup_url: "https://traffic.ottawa.ca/en/traffic-map-data-lists-and-resources/certificate-request-form",
        // The certificate goes in the `certificate` query of a camera's picture only.
        hosts: &["traffic.ottawa.ca"],
    },
    KeyedService {
        id: NPS,
        name_key: "keys-nps",
        help_key: "keys-nps-help",
        signup_url: "https://www.nps.gov/subjects/developer/get-started.htm",
        // Sent in the `X-Api-Key` header of its webcam list only.
        hosts: &["developer.nps.gov"],
    },
    KeyedService {
        id: ONTHESNOW,
        name_key: "keys-onthesnow",
        help_key: "keys-onthesnow-help",
        signup_url: "https://www.mountainnews.com/#contact",
        // Sent in the `x-api-key` header to its Partner API only.
        hosts: &["partner-api.onthesnow.com"],
    },
    KeyedService {
        id: OPENAQ,
        name_key: "keys-openaq",
        help_key: "keys-openaq-help",
        signup_url: "https://explore.openaq.org/register",
        // Sent in the `X-API-Key` header of its v3 API only.
        hosts: &["api.openaq.org"],
    },
    KeyedService {
        id: EUMETSAT,
        name_key: "keys-eumetsat",
        help_key: "keys-eumetsat-help",
        signup_url: "https://api.eumetsat.int/api-key/",
        // Traded for a token at its token address; the token reads the Data Store.
        hosts: &["api.eumetsat.int"],
    },
];

fn keys_file() -> PathBuf {
    crate::paths::config_dir().join("service-keys.json")
}

/// The keys typed in Settings (the file's, then this session's edits).
static SAVED: LazyLock<RwLock<BTreeMap<String, String>>> =
    LazyLock::new(|| RwLock::new(read_private(&keys_file())));

fn environment_name(id: &str) -> String {
    format!("GLOBECRAFT_{}_KEY", id.to_ascii_uppercase())
}

/// GlobeCraft's own keys, built into release downloads from the repository's secrets
/// (never in the source). Mapillary's terms (§ 11.1) register an app, not each user. A
/// built-in key can be read out of the program, so only keys meant for that go here.
const BUILT_IN: &[(&str, Option<&str>)] = &[(MAPILLARY, option_env!("MAPILLARY_APP_TOKEN"))];

/// The key for a service: the user's own, else GlobeCraft's. `None` when there is
/// neither.
pub fn get(id: &str) -> Option<String> {
    own(id).or_else(|| built_in(id).map(str::to_owned))
}

/// The user's own key for a service: from the environment, else the one saved.
pub fn own(id: &str) -> Option<String> {
    std::env::var(environment_name(id))
        .ok()
        .or_else(|| SAVED.read().ok()?.get(id).cloned())
        .map(|key| key.trim().to_owned())
        .filter(|key| !key.is_empty())
}

/// GlobeCraft's own key for a service, in the builds that have one.
pub fn built_in(id: &str) -> Option<&'static str> {
    BUILT_IN
        .iter()
        .find(|(service, _)| *service == id)
        .and_then(|(_, key)| *key)
        .map(str::trim)
        .filter(|key| !key.is_empty())
}

/// The service `id`, if it takes a key.
pub fn service(id: &str) -> Option<&'static KeyedService> {
    SERVICES.iter().find(|service| service.id == id)
}

/// Whether the environment sets the key (then Settings cannot change it).
pub fn from_environment(id: &str) -> bool {
    std::env::var(environment_name(id)).is_ok_and(|key| !key.trim().is_empty())
}

/// Sets a service's key for this session; [`save`] writes it. An empty key removes
/// it.
pub fn set(id: &str, key: &str) {
    let Ok(mut saved) = SAVED.write() else {
        return;
    };
    let key = key.trim();
    if key.is_empty() {
        saved.remove(id);
    } else {
        saved.insert(id.to_owned(), key.to_owned());
    }
}

/// Writes the keys as they are now (only the user may read them); none removes the
/// file. Runs on the caller's thread: call it from a background task. Saves started
/// one per typed letter run one at a time and each writes the newest keys, so a
/// slower, older save can no longer leave a shortened key (audit 2026-12-01).
pub fn save() -> Result<(), crate::Error> {
    let _writing = WRITING
        .lock()
        .map_err(|_| crate::Error::msg("key writer poisoned"))?;
    let keys = SAVED.read().map(|saved| saved.clone()).unwrap_or_default();
    write_private_locked(&keys_file(), &keys)
}

/// One write of private keys at a time (service and assistant keys, the keychain
/// switch): parallel writes shared one temporary file and could leave broken JSON.
static WRITING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// `text` with every `{key:<service>}` replaced by that service's key; an error
/// naming the service when a key is missing, unknown, or the address is not on one
/// of the service's own hosts (a key is never sent anywhere else).
pub fn fill(text: &str) -> Result<String, crate::Error> {
    if !text.contains("{key:") {
        return Ok(text.to_owned());
    }
    // Read as the HTTP client reads it (`\` ends the host like `/`).
    let host = globecraft_core::web_address::host(text);
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{key:") {
        out.push_str(&rest[..start]);
        let after = &rest[start + "{key:".len()..];
        let end = after
            .find('}')
            .ok_or_else(|| crate::Error::msg("unclosed {key:…} in the address"))?;
        let id = &after[..end];
        let service = service(id)
            .ok_or_else(|| crate::Error::msg(format!("no service named {id} takes a key")))?;
        // Over https only: on plain http anyone on the network reads the key (audit
        // 2026-12-01).
        let secure = text
            .get(..8)
            .is_some_and(|scheme| scheme.eq_ignore_ascii_case("https://"));
        if !secure
            || !host
                .as_deref()
                .is_some_and(|host| service.hosts.contains(&host))
        {
            return Err(crate::Error::msg(format!(
                "a {id} key is only sent to {} over https; this address is another",
                service.hosts.join(", ")
            )));
        }
        let key = get(id).ok_or(crate::Error::MissingKey {
            service: service.id,
        })?;
        out.push_str(&key);
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

/// `text` with every key that [`fill`] could have put in it replaced by `{key:<id>}`,
/// for error messages and logs about a filled address.
pub fn redact(text: &str) -> String {
    let mut out = text.to_owned();
    for service in SERVICES {
        if let Some(key) = get(service.id) {
            out = out.replace(&key, &format!("{{key:{}}}", service.id));
        }
    }
    out
}

/// An error from a request to a filled address, with any key taken out of its text
/// (HTTP errors name the address they failed for). Errors without a key keep their type.
pub(crate) fn redact_error(error: crate::Error) -> crate::Error {
    let text = error.to_string();
    let clean = redact(&text);
    if clean == text {
        error
    } else {
        crate::Error::msg(clean)
    }
}

/// A JSON map of strings from a file, empty when it is missing or unreadable.
pub(crate) fn read_private(path: &Path) -> BTreeMap<String, String> {
    if crate::secret_store::enabled() {
        match crate::secret_store::read(&account(path)) {
            Ok(Some(text)) => return serde_json::from_str(&text).unwrap_or_default(),
            Ok(None) => {}
            Err(error) => crate::log_line!("Reading keys from the keychain failed: {error}"),
        }
    }
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// The keychain entry that holds the keys of `path` (its file stem).
fn account(path: &Path) -> String {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// Where keys are read from and written to: the system keychain when `on`, else the
/// key files. Call at startup, before anything reads a key.
pub fn keep_in_keychain(on: bool) {
    crate::secret_store::set_enabled(on);
}

/// Turns keeping keys in the system keychain on or off (Settings › Keys) and moves the
/// saved service and assistant keys there or back to their files. Runs on the
/// caller's thread: call it from a background task.
pub fn move_to_keychain(on: bool) -> Result<(), crate::Error> {
    let _writing = WRITING
        .lock()
        .map_err(|_| crate::Error::msg("key writer poisoned"))?;
    let files = [keys_file(), crate::settings::assistant::keys_path()];
    let maps: Vec<_> = files.iter().map(|path| read_private(path)).collect();
    let was = crate::secret_store::enabled();
    crate::secret_store::set_enabled(on);
    for (path, map) in files.iter().zip(&maps) {
        write_private_locked(path, map)?;
    }
    if was && !crate::secret_store::enabled() {
        for path in &files {
            crate::secret_store::write(&account(path), None)?;
        }
    }
    Ok(())
}

/// Writes a JSON map of strings readable by the user only; an empty map removes the
/// file.
pub(crate) fn write_private(
    path: &Path,
    keys: &BTreeMap<String, String>,
) -> Result<(), crate::Error> {
    let _writing = WRITING
        .lock()
        .map_err(|_| crate::Error::msg("key writer poisoned"))?;
    write_private_locked(path, keys)
}

/// [`write_private`] with [`WRITING`] already held.
fn write_private_locked(path: &Path, keys: &BTreeMap<String, String>) -> Result<(), crate::Error> {
    if crate::secret_store::enabled() {
        let text = (!keys.is_empty())
            .then(|| serde_json::to_string(keys))
            .transpose()?;
        match crate::secret_store::write(&account(path), text.as_deref()) {
            // In the keychain now: no copy stays on disk.
            Ok(()) => {
                return match std::fs::remove_file(path) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
                    _ => Ok(()),
                };
            }
            Err(error) => crate::log_line!("Saving keys to the keychain failed: {error}"),
        }
    }
    if keys.is_empty() {
        return match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        };
    }
    let bytes = serde_json::to_vec(keys)?;
    Ok(crate::paths::write_atomic(path, &bytes, true)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_fill_addresses_only_on_their_own_hosts_and_missing_ones_are_named() {
        set(TOMTOM, "  abc123 ");
        // Not filled in from the environment in this test.
        if !from_environment(TOMTOM) {
            assert_eq!(
                fill("https://api.tomtom.com/x/{key:tomtom}/y?a=1").unwrap(),
                "https://api.tomtom.com/x/abc123/y?a=1"
            );
            assert_eq!(
                redact("failed: https://api.tomtom.com/x/abc123/y"),
                "failed: https://api.tomtom.com/x/{key:tomtom}/y"
            );
        }
        assert_eq!(
            fill("https://x.example/plain").unwrap(),
            "https://x.example/plain"
        );
        // Another host never receives the key, however the address is spelled.
        for address in [
            "https://evil.example/{key:tomtom}",
            "https://api.tomtom.com.evil.example/{key:tomtom}",
            "https://api.tomtom.com@evil.example/{key:tomtom}",
            // The HTTP client reads `\` as `/`: this goes to evil.example.
            "https://evil.example\\@api.tomtom.com/{key:tomtom}",
            "file:///tmp/{key:tomtom}",
            "http://api.tomtom.com/{key:tomtom}",
            "{key:tomtom}",
        ] {
            let error = fill(address).unwrap_err().to_string();
            assert!(error.contains("only sent to"), "{address}: {error}");
        }
        assert!(fill("https://x.example/{key:nobody}").is_err());
        assert!(fill("https://api.tomtom.com/{key:tomtom").is_err());
        set(TOMTOM, "");
        assert!(!SAVED.read().unwrap().contains_key(TOMTOM));
        if !from_environment(TOMTOM) {
            let missing = fill("https://api.tomtom.com/{key:tomtom}")
                .unwrap_err()
                .to_string();
            assert!(missing.contains("Settings"), "{missing}");
        }
    }

    #[test]
    fn the_keys_file_is_private_and_removed_when_empty() {
        let path = std::env::temp_dir()
            .join(format!("globecraft-keys-{}", std::process::id()))
            .join("service-keys.json");
        let mut keys = BTreeMap::new();
        keys.insert("firms".to_owned(), "k".to_owned());
        write_private(&path, &keys).unwrap();
        assert_eq!(read_private(&path), keys);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        write_private(&path, &BTreeMap::new()).unwrap();
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
