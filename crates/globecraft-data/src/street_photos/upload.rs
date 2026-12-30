//! Sending one's own photos to Panoramax, the free street photos of the OpenStreetMap
//! community: through its documented interface, to the instance of OpenStreetMap France,
//! with an account of one's own. It takes photos of any country under CC BY-SA 4.0, and
//! blurs faces and number plates before it shows them.
use super::own::{self, OwnPhoto};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

/// Where photos go, and under which licence it publishes them.
pub const INSTANCE: &str = "https://panoramax.openstreetmap.fr";
pub const LICENCE: &str = "CC BY-SA 4.0";
/// The key file keeps the account's token under this name.
const TOKEN: &str = "panoramax-account";
const MAX_ANSWER_BYTES: u64 = 2 * 1024 * 1024;
/// A photo has this long to go up: phones send 20 MB over a slow line.
const SEND_WITHIN: std::time::Duration = std::time::Duration::from_secs(600);
/// Between the parts of a form; no JPEG holds it.
const BOUNDARY: &str = "----GlobeCraftPhoto7f3a91c2e8d04b56";

/// How an account stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Account {
    /// None is connected.
    None,
    /// The user is to allow it on this page.
    Asked(String),
    /// Connected, under this name.
    Connected(String),
}

/// How far the sending is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Progress {
    pub done: usize,
    pub all: usize,
    pub finished: bool,
    /// Photos the service did not take, with its reason.
    pub refused: Vec<(String, String)>,
    /// What stopped it.
    pub error: Option<String>,
}

/// What is known of the account and the sending: shared with the jobs in the background.
#[derive(Default)]
struct State {
    account: Option<Account>,
    asking: bool,
    error: Option<String>,
    progress: Option<Progress>,
}

/// Sends photos, and connects the account they go to.
#[derive(Clone, Default)]
pub struct Uploader {
    state: Arc<Mutex<State>>,
}

fn client() -> Result<reqwest::Client, crate::Error> {
    crate::http::client(crate::http::Policy::StreetPhotos)
}

/// An answer's JSON; the service's own words where it refuses.
async fn answer(request: reqwest::RequestBuilder) -> Result<Value, crate::Error> {
    let response = request.send().await?;
    let status = response.status();
    let bytes = crate::http::read_limited(response, MAX_ANSWER_BYTES).await?;
    let told = crate::http::parse_json(bytes).await.unwrap_or(Value::Null);
    if status.is_success() {
        return Ok(told);
    }
    let words = told.get("message").and_then(Value::as_str);
    Err(crate::Error::msg(match words {
        Some(words) => format!("Panoramax: {words} ({status})"),
        None => format!("Panoramax: {status}"),
    }))
}

/// Asks for a token that no account has yet, and the page where the user takes it on.
async fn new_token(base: &str) -> Result<(String, String), crate::Error> {
    let address = format!("{base}/api/auth/tokens/generate?description=GlobeCraft");
    let told = answer(client()?.post(address)).await?;
    let token = told.get("jwt_token").and_then(Value::as_str);
    let links = told.get("links").and_then(Value::as_array);
    let claim = (links.into_iter().flatten())
        // Its description calls the field `ref`, its examples `rel`.
        .find(|link| {
            ["rel", "ref"]
                .iter()
                .any(|field| link.get(field).and_then(Value::as_str) == Some("claim"))
        })
        .and_then(|link| link.get("href")?.as_str())
        // The user is sent to the service's own page and to no other.
        .filter(|page| page.starts_with(&format!("{base}/")));
    match token.zip(claim) {
        Some((token, claim)) => Ok((token.to_owned(), claim.to_owned())),
        None => Err(crate::Error::msg("Panoramax gave no token")),
    }
}

/// The name of the account `token` belongs to; `None` while no account took it on.
async fn account_name(base: &str, token: &str) -> Result<Option<String>, crate::Error> {
    let request = client()?
        .get(format!("{base}/api/users/me"))
        .bearer_auth(token);
    let response = request.send().await?;
    if matches!(response.status().as_u16(), 401 | 403) {
        return Ok(None);
    }
    let bytes = crate::http::read_limited(response.error_for_status()?, MAX_ANSWER_BYTES).await?;
    let told = crate::http::parse_json(bytes).await?;
    let name = told.get("name").and_then(Value::as_str).unwrap_or("?");
    Ok(Some(name.to_owned()))
}

/// A form with a photo's file and what it does not say itself.
fn form(photo: &OwnPhoto, file: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(file.len() + 1_024);
    let mut field = |name: &str, value: &str| {
        out.extend_from_slice(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
    };
    field("isBlurred", "false");
    if photo.placed {
        field("override_latitude", &format!("{:.7}", photo.lat));
        field("override_longitude", &format!("{:.7}", photo.lon));
    }
    let name: String = (photo.title().chars())
        .map(|c| {
            if c.is_ascii_alphanumeric() || ".-_ ".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    out.extend_from_slice(
        format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: image/jpeg\r\n\r\n"
        )
        .as_bytes(),
    );
    out.extend_from_slice(file);
    out.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    out
}

/// Sends `photos` as one set called `title`; `tell` hears of each.
async fn send(
    base: &str,
    token: &str,
    title: &str,
    photos: &[OwnPhoto],
    mut tell: impl FnMut(&OwnPhoto, Result<Option<String>, String>),
) -> Result<(), crate::Error> {
    let client = client()?;
    let set = answer(
        client
            .post(format!("{base}/api/upload_sets"))
            .bearer_auth(token)
            .json(&json!({"title": title, "estimated_nb_files": photos.len()})),
    )
    .await?;
    let set = (set.get("id").and_then(Value::as_str))
        .filter(|id| super::valid_id(id))
        .ok_or_else(|| crate::Error::msg("Panoramax opened no set"))?
        .to_owned();
    let mut taken = 0;
    for photo in photos {
        let path = photo.path.clone();
        let file = tokio::task::spawn_blocking(move || std::fs::read(path)).await?;
        let body = match file {
            Ok(file) => form(photo, &file),
            Err(error) => {
                tell(photo, Err(error.to_string()));
                continue;
            }
        };
        let request = client
            .post(format!("{base}/api/upload_sets/{set}/files"))
            .bearer_auth(token)
            .timeout(SEND_WITHIN)
            .header(
                reqwest::header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(body);
        match answer(request).await {
            Ok(told) => {
                let refused = told.get("rejected").filter(|why| !why.is_null());
                if let Some(why) = refused {
                    let why = why.get("message").or_else(|| why.get("reason"));
                    let why = why.and_then(Value::as_str).unwrap_or("refused");
                    tell(photo, Err(why.to_owned()));
                    continue;
                }
                taken += 1;
                let id = told.get("picture_id").and_then(Value::as_str);
                let id = id.filter(|id| super::valid_id(id));
                let page = id.map(|id| format!("{base}/?focus=pic&pic={id}"));
                tell(photo, Ok(page));
            }
            Err(error) => tell(photo, Err(error.to_string())),
        }
    }
    if taken > 0 {
        // It goes on by itself once all announced files are there; some may not be.
        answer(
            client
                .post(format!("{base}/api/upload_sets/{set}/complete"))
                .bearer_auth(token),
        )
        .await?;
    }
    Ok(())
}

impl Uploader {
    fn with<T: Default>(&self, work: impl FnOnce(&mut State) -> T) -> T {
        (self.state.lock()).map_or_else(|_| T::default(), |mut state| work(&mut state))
    }

    /// The account as far as it is known now; `None` until it was asked about.
    pub fn account(&self) -> Option<Account> {
        self.with(|state| state.account.clone())
    }

    /// Something is being asked of the service about the account.
    pub fn asking(&self) -> bool {
        self.with(|state| state.asking)
    }

    /// What went wrong last with the account.
    pub fn error(&self) -> Option<String> {
        self.with(|state| state.error.clone())
    }

    /// How far the sending is; `None` when nothing was sent.
    pub fn progress(&self) -> Option<Progress> {
        self.with(|state| state.progress.clone())
    }

    fn ask(
        &self,
        runtime: &crate::runtime::ServiceRuntime,
        repaint: impl Fn() + Send + 'static,
        asked: impl Future<Output = Result<Account, crate::Error>> + Send + 'static,
    ) {
        if self.with(|state| std::mem::replace(&mut state.asking, true)) {
            return;
        }
        let this = self.clone();
        runtime.spawn(async move {
            let result = asked.await;
            this.with(|state| {
                state.asking = false;
                match result {
                    Ok(account) => {
                        // A page to allow it on stays open until it is allowed.
                        let waits = matches!(
                            (&account, &state.account),
                            (Account::None, Some(Account::Asked(_)))
                        );
                        if !waits {
                            state.account = Some(account);
                        }
                        state.error = None;
                    }
                    Err(error) => state.error = Some(error.to_string()),
                }
            });
            repaint();
        });
    }

    /// Looks which account is connected.
    pub fn look(
        &self,
        runtime: &crate::runtime::ServiceRuntime,
        repaint: impl Fn() + Send + 'static,
    ) {
        self.ask(runtime, repaint, async {
            let Some(token) = crate::keys::own(TOKEN) else {
                return Ok(Account::None);
            };
            let name = account_name(INSTANCE, &token).await?;
            Ok(name.map_or(Account::None, Account::Connected))
        });
    }

    /// Asks for a page where the user connects an account.
    pub fn connect(
        &self,
        runtime: &crate::runtime::ServiceRuntime,
        repaint: impl Fn() + Send + 'static,
    ) {
        self.ask(runtime, repaint, async {
            let (token, page) = new_token(INSTANCE).await?;
            crate::keys::set(TOKEN, &token);
            crate::keys::save()?;
            Ok(Account::Asked(page))
        });
    }

    /// Forgets the account on this computer.
    pub fn disconnect(&self) -> Result<(), crate::Error> {
        crate::keys::set(TOKEN, "");
        self.with(|state| {
            state.account = Some(Account::None);
            state.error = None;
        });
        crate::keys::save()
    }

    /// Sends `photos` as one set called `title`; whether it began. Only after the user has
    /// said yes to publishing them.
    pub fn send(
        &self,
        runtime: &crate::runtime::ServiceRuntime,
        title: String,
        photos: Vec<OwnPhoto>,
        repaint: impl Fn() + Send + Sync + 'static,
    ) -> bool {
        let Some(token) = crate::keys::own(TOKEN) else {
            return false;
        };
        let all = photos.len();
        let begun = self.with(|state| {
            let busy = (state.progress.as_ref()).is_some_and(|progress| !progress.finished);
            if busy || all == 0 {
                return false;
            }
            state.progress = Some(Progress {
                all,
                ..Progress::default()
            });
            true
        });
        if !begun {
            return false;
        }
        let this = self.clone();
        runtime.spawn(async move {
            let told = |photo: &OwnPhoto, result: Result<Option<String>, String>| {
                this.with(|state| {
                    let progress = state.progress.get_or_insert_default();
                    match result {
                        Ok(page) => {
                            progress.done += 1;
                            let page = page.unwrap_or_else(|| INSTANCE.to_owned());
                            if let Err(error) = own::sent(&photo.id, &page) {
                                crate::log_line!("The list of own photos was not saved: {error}");
                            }
                        }
                        Err(why) => progress.refused.push((photo.title(), why)),
                    }
                });
                repaint();
            };
            let result = send(INSTANCE, &token, &title, &photos, told).await;
            this.with(|state| {
                let progress = state.progress.get_or_insert_default();
                progress.finished = true;
                progress.error = result.err().map(|error| error.to_string());
            });
            repaint();
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// A pretend service: answers each request with what `answer` says to its first line,
    /// and hands back all it was sent.
    fn service(
        answers: Vec<(u16, &'static str)>,
    ) -> (String, std::thread::JoinHandle<Vec<Vec<u8>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let own_base = base.clone();
        let thread = std::thread::spawn(move || {
            let mut heard = Vec::new();
            for (status, body) in answers {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = Vec::new();
                let mut buffer = [0u8; 65536];
                loop {
                    let count = stream.read(&mut buffer).unwrap();
                    request.extend_from_slice(&buffer[..count]);
                    let Some(end) = request.windows(4).position(|w| w == b"\r\n\r\n") else {
                        continue;
                    };
                    let head = String::from_utf8_lossy(&request[..end]).to_lowercase();
                    let length = head
                        .lines()
                        .find_map(|line| line.strip_prefix("content-length: "))
                        .map_or(0, |length| length.trim().parse::<usize>().unwrap());
                    if request.len() >= end + 4 + length {
                        break;
                    }
                }
                heard.push(request);
                let body = body.replace("BASE", &own_base);
                write!(
                    stream,
                    "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            }
            heard
        });
        (base, thread)
    }

    fn photo(path: std::path::PathBuf, placed: bool) -> OwnPhoto {
        OwnPhoto {
            id: "own-1".into(),
            path,
            lat: 50.25,
            lon: 11.5,
            heading_deg: None,
            panorama: true,
            taken_ms: None,
            placed,
            sent: None,
        }
    }

    #[tokio::test]
    async fn an_account_is_connected_on_the_services_own_page() {
        let (base, thread) = service(vec![
            (
                200,
                r#"{"jwt_token":"abc","links":[{"rel":"claim","href":"BASE/api/auth/tokens/1/claim"}]}"#,
            ),
            (403, "{}"),
            (200, r#"{"name":"Ada"}"#),
            (
                200,
                r#"{"jwt_token":"abc","links":[{"rel":"claim","href":"https://elsewhere.example/claim"}]}"#,
            ),
        ]);
        let (token, page) = new_token(&base).await.unwrap();
        assert_eq!(token, "abc");
        assert_eq!(page, format!("{base}/api/auth/tokens/1/claim"));
        assert_eq!(account_name(&base, &token).await.unwrap(), None);
        assert_eq!(
            account_name(&base, &token).await.unwrap().as_deref(),
            Some("Ada")
        );
        assert!(new_token(&base).await.is_err(), "another page than its own");
        let heard = thread.join().unwrap();
        let asked = String::from_utf8_lossy(&heard[1]).to_lowercase();
        assert!(asked.contains("authorization: bearer abc"));
    }

    #[tokio::test]
    async fn photos_go_up_with_their_place_and_refusals_are_told() {
        let dir = std::env::temp_dir().join(format!("gc-upload-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Signs that a form must not hold, but Windows takes in a name.
        let file = dir.join("Straße #1;.jpg");
        std::fs::write(&file, b"\xFF\xD8picture").unwrap();
        let (base, thread) = service(vec![
            (200, r#"{"id":"set-1"}"#),
            (202, r#"{"picture_id":"pic-1","rejected":null}"#),
            (
                202,
                r#"{"picture_id":null,"rejected":{"reason":"file_duplicate","message":"sent before"}}"#,
            ),
            (200, "{}"),
        ]);
        let photos = [photo(file.clone(), true), photo(file, false)];
        let mut told = Vec::new();
        send(&base, "abc", "A walk", &photos, |_, result| {
            told.push(result)
        })
        .await
        .unwrap();
        assert_eq!(told[0], Ok(Some(format!("{base}/?focus=pic&pic=pic-1"))));
        assert_eq!(told[1], Err("sent before".to_owned()));
        let heard: Vec<String> = (thread.join().unwrap().iter())
            .map(|request| String::from_utf8_lossy(request).into_owned())
            .collect();
        assert!(heard[0].starts_with("POST /api/upload_sets ") && heard[0].contains("A walk"));
        assert!(heard[1].starts_with("POST /api/upload_sets/set-1/files "));
        assert!(heard[1].contains("override_latitude") && heard[1].contains("50.2500000"));
        assert!(heard[1].contains("filename=\"Stra_e _1_.jpg\"") && heard[1].contains("picture"));
        // One that knows its place keeps it.
        assert!(!heard[2].contains("override_latitude"));
        assert!(heard[3].starts_with("POST /api/upload_sets/set-1/complete "));
        std::fs::remove_dir_all(dir).ok();
    }
}
