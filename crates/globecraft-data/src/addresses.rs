//! Tables with addresses instead of coordinates (CSV): each row's address is looked up at
//! OpenStreetMap's search, one a second as its usage policy asks, and the answers are
//! kept, so that no address is asked for twice.
use crate::search::GeoResult;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Rows looked up of one table: the service is run by volunteers, and is no tool for
/// large lists.
pub const MAX_ROWS: usize = 1_000;
const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;
/// So many failures in a row end the work.
const MAX_FAILURES: usize = 3;
/// The answers are written after so many new ones.
const KEEP_EVERY: usize = 20;

/// Names of the columns an address is in, in the order it is written; the number of a
/// house follows its street without a comma.
const PARTS: [(&[&str], bool); 6] = [
    (
        &[
            "address",
            "adresse",
            "anschrift",
            "dirección",
            "direccion",
            "endereço",
            "endereco",
            "full address",
            "location",
            "standort",
            "住所",
        ],
        false,
    ),
    (
        &[
            "street",
            "straße",
            "strasse",
            "str",
            "rue",
            "calle",
            "rua",
            "addr:street",
        ],
        false,
    ),
    (
        &[
            "housenumber",
            "house number",
            "hausnummer",
            "hausnr",
            "nr",
            "número",
            "numero",
            "addr:housenumber",
        ],
        true,
    ),
    (
        &[
            "postcode",
            "postal code",
            "zip",
            "zip code",
            "plz",
            "postleitzahl",
            "code postal",
            "codigo postal",
            "código postal",
            "cep",
            "addr:postcode",
            "郵便番号",
        ],
        false,
    ),
    (
        &[
            "city",
            "town",
            "ort",
            "stadt",
            "ville",
            "ciudad",
            "cidade",
            "municipio",
            "gemeinde",
            "addr:city",
            "市区町村",
        ],
        false,
    ),
    (
        &[
            "country",
            "land",
            "pays",
            "país",
            "pais",
            "addr:country",
            "国",
        ],
        false,
    ),
];
const NAMES: [&str; 14] = [
    "name",
    "title",
    "label",
    "titel",
    "nom",
    "nombre",
    "nome",
    "bezeichnung",
    "company",
    "firma",
    "名前",
    "名称",
    "kunde",
    "customer",
];

/// A table as read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AddressTable {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    /// Rows past `MAX_ROWS`.
    pub left_out: usize,
}

/// Which columns make the address, in their order, and which one the name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Columns {
    pub address: Vec<usize>,
    pub name: Option<usize>,
}

/// A name as compared: small letters, words parted by one space.
fn plain(name: &str) -> String {
    let words = name.split(|c: char| c.is_whitespace() || c == '_' || c == '-');
    let words: Vec<String> = words
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    words.join(" ")
}

impl AddressTable {
    pub fn read(path: &std::path::Path) -> Result<Self, crate::Error> {
        let mut bytes = Vec::new();
        let file = std::fs::File::open(path)?;
        std::io::Read::read_to_end(
            &mut std::io::Read::take(file, MAX_FILE_BYTES + 1),
            &mut bytes,
        )?;
        if bytes.len() as u64 > MAX_FILE_BYTES {
            return Err(crate::Error::TooLarge {
                limit: MAX_FILE_BYTES,
            });
        }
        Self::of(&crate::kml::text_of(bytes))
    }

    fn of(text: &str) -> Result<Self, crate::Error> {
        let (columns, delimiter, lines) = crate::user_data::csv_table(text)?;
        let mut rows: Vec<Vec<String>> = lines
            .map(|line| crate::user_data::csv_fields(line, delimiter))
            .collect();
        let left_out = rows.len().saturating_sub(MAX_ROWS);
        rows.truncate(MAX_ROWS);
        if rows.is_empty() {
            return Err(crate::Error::msg("the table has no rows"));
        }
        Ok(Self {
            columns,
            rows,
            left_out,
        })
    }

    fn column(&self, names: &[&str]) -> Option<usize> {
        let columns: Vec<String> = self.columns.iter().map(|name| plain(name)).collect();
        (names.iter()).find_map(|name| columns.iter().position(|column| column == name))
    }

    /// Whether it says where its rows are: a layer reads those (`user_data`).
    pub fn has_coordinates(&self) -> bool {
        use crate::user_data::{LATITUDES, LONGITUDES};
        let named = |names: &[&str]| {
            (self.columns.iter()).any(|column| names.contains(&column.to_lowercase().as_str()))
        };
        named(&LATITUDES) && named(&LONGITUDES)
    }

    /// The columns by their names, as far as those tell.
    pub fn guess(&self) -> Columns {
        let address: Vec<usize> = (PARTS.iter())
            .filter_map(|(names, _)| self.column(names))
            .collect();
        Columns {
            address,
            name: self.column(&NAMES),
        }
    }

    /// The columns called so, in the order given.
    pub fn named(&self, names: &str) -> Result<Vec<usize>, String> {
        (names.split(','))
            .map(|name| {
                let name = plain(name);
                (self.columns.iter())
                    .position(|column| plain(column) == name)
                    .ok_or_else(|| format!("no column '{name}'"))
            })
            .collect()
    }

    /// The address of `row`; empty without one.
    pub fn address(&self, row: usize, columns: &Columns) -> String {
        let mut out = String::new();
        for &column in &columns.address {
            let Some(part) = self.rows.get(row).and_then(|row| row.get(column)) else {
                continue;
            };
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            if !out.is_empty() {
                let numbers = PARTS.iter().filter(|(_, number)| *number);
                let follows = numbers.flat_map(|(names, _)| *names);
                let name = plain(&self.columns[column]);
                let number = follows.into_iter().any(|known| *known == name);
                out.push_str(if number { " " } else { ", " });
            }
            out.push_str(part);
        }
        out
    }

    /// What `row` is called: its name, or its address.
    pub fn name(&self, row: usize, columns: &Columns) -> String {
        let named = columns
            .name
            .and_then(|column| self.rows.get(row)?.get(column));
        match named
            .map(|name| name.trim())
            .filter(|name| !name.is_empty())
        {
            Some(name) => name.to_owned(),
            None => self.address(row, columns),
        }
    }

    /// What else `row` says, line by line.
    pub fn details(&self, row: usize, columns: &Columns) -> String {
        let fields = self.rows.get(row).into_iter().flatten().enumerate();
        let lines: Vec<String> = fields
            .filter(|(column, field)| Some(*column) != columns.name && !field.trim().is_empty())
            .filter_map(|(column, field)| Some(format!("{}: {field}", self.columns.get(column)?)))
            .collect();
        lines.join("\n")
    }
}

/// Where an address was found.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub lat: f64,
    pub lon: f64,
}

/// How far a lookup is. A row is `None` until asked, then where it is, if anywhere.
#[derive(Clone, Debug, Default)]
pub struct Progress {
    pub found: Vec<Option<Option<Place>>>,
    pub finished: bool,
    /// What ended it early.
    pub error: Option<String>,
}

impl Progress {
    pub fn asked(&self) -> usize {
        self.found.iter().flatten().count()
    }
}

/// A table being looked up; dropped, it stops.
pub struct Lookup {
    progress: Arc<Mutex<Progress>>,
    stop: Arc<AtomicBool>,
}

impl Drop for Lookup {
    fn drop(&mut self) {
        self.stop();
    }
}

fn locked<T>(state: &Mutex<T>) -> MutexGuard<'_, T> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

type Answers = BTreeMap<String, Place>;

fn answers_file() -> PathBuf {
    crate::paths::cache_dir().join("addresses.json")
}

fn known() -> Answers {
    std::fs::read(answers_file())
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn keep(answers: &Answers) {
    let written = serde_json::to_vec(answers)
        .map_err(crate::Error::from)
        .and_then(|bytes| Ok(crate::paths::write_atomic(&answers_file(), &bytes, false)?));
    if let Err(error) = written {
        crate::log_line!("The addresses found could not be kept: {error}");
    }
}

impl Lookup {
    /// Looks up `addresses` in the background, names in the language `lang`.
    pub fn start(
        runtime: &crate::runtime::ServiceRuntime,
        addresses: Vec<String>,
        lang: String,
        repaint: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let ask = move |address: String| {
            let lang = lang.clone();
            async move { crate::search::geocode(&address, &lang).await }
        };
        let progress = Arc::new(Mutex::new(Progress {
            found: vec![None; addresses.len()],
            ..Default::default()
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let (state, stopped) = (progress.clone(), stop.clone());
        runtime.spawn(async move {
            let mut answers = known();
            run(
                &addresses,
                &mut answers,
                &state,
                &stopped,
                ask,
                &repaint,
                true,
            )
            .await;
            locked(&state).finished = true;
            repaint();
        });
        Self { progress, stop }
    }

    pub fn progress(&self) -> Progress {
        locked(&self.progress).clone()
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Asks for each address in turn, first in `answers`; `ask` waits its turn itself.
async fn run<F: Future<Output = Result<Vec<GeoResult>, crate::Error>>>(
    addresses: &[String],
    answers: &mut Answers,
    progress: &Mutex<Progress>,
    stop: &AtomicBool,
    ask: impl Fn(String) -> F,
    repaint: &(impl Fn() + Send + Sync),
    kept: bool,
) {
    let (mut failures, mut new) = (0, 0);
    // In this table only: an address not found may be on the map tomorrow.
    let mut nowhere = std::collections::BTreeSet::new();
    for (row, address) in addresses.iter().enumerate() {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let key = plain(address);
        let found = if key.is_empty() || nowhere.contains(&key) {
            None
        } else if let Some(place) = answers.get(&key) {
            Some(place.clone())
        } else {
            match ask(address.clone()).await {
                Ok(places) => {
                    failures = 0;
                    let place = places.first().map(|place| Place {
                        lat: place.lat,
                        lon: place.lon,
                    });
                    if let Some(place) = &place {
                        answers.insert(key, place.clone());
                        new += 1;
                        if kept && new % KEEP_EVERY == 0 {
                            keep(answers);
                        }
                    } else {
                        nowhere.insert(key);
                    }
                    place
                }
                Err(error) => {
                    failures += 1;
                    crate::log_line!("An address could not be looked up: {error}");
                    if failures == MAX_FAILURES {
                        locked(progress).error = Some(error.to_string());
                        break;
                    }
                    // Left open: another try finds it.
                    continue;
                }
            }
        };
        locked(progress).found[row] = Some(found);
        repaint();
    }
    if kept && new > 0 {
        keep(answers);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "Firma;Straße;Hausnummer;PLZ;Ort;Umsatz\n\
        \"Café; Süd\";Markt;1;07743;Jena;12\n\
        Ohne;;;;;3\n\
        Büro;Markt;1;07743;Jena;\n\
        Turm;Leutragraben;1;07743;Jena;5\n\
        Fort;Nirgendwo;9;;;\n";

    #[test]
    fn a_german_table_gives_addresses_names_and_the_rest() {
        let table = AddressTable::of(TABLE).unwrap();
        let columns = table.guess();
        assert_eq!(
            (columns.address.clone(), columns.name),
            (vec![1, 2, 3, 4], Some(0))
        );
        assert_eq!(table.address(0, &columns), "Markt 1, 07743, Jena");
        assert_eq!(table.name(0, &columns), "Café; Süd");
        assert_eq!(table.address(1, &columns), "");
        assert!(
            table
                .details(0, &columns)
                .ends_with("Ort: Jena\nUmsatz: 12")
        );
        assert_eq!(table.named("ort, plz").unwrap(), [4, 3]);
        assert!(table.named("Telefon").is_err());
        assert!(AddressTable::of("only a header\n").is_err());
    }

    #[tokio::test]
    async fn each_address_is_asked_for_once_and_failures_end_it() {
        let table = AddressTable::of(TABLE).unwrap();
        let columns = table.guess();
        let addresses: Vec<String> = (0..table.rows.len())
            .map(|row| table.address(row, &columns))
            .collect();
        let asked = Mutex::new(Vec::new());
        let ask = |address: String| {
            asked.lock().unwrap().push(address.clone());
            async move {
                Ok(if address.starts_with("Nirgendwo") {
                    Vec::new()
                } else {
                    vec![GeoResult {
                        name: address,
                        lat: 50.9,
                        lon: 11.6,
                        alt: 1.0,
                    }]
                })
            }
        };
        let progress = Mutex::new(Progress {
            found: vec![None; addresses.len()],
            ..Default::default()
        });
        let stop = AtomicBool::new(false);
        let mut answers = Answers::new();
        run(
            &addresses,
            &mut answers,
            &progress,
            &stop,
            ask,
            &|| {},
            false,
        )
        .await;
        assert_eq!(asked.lock().unwrap().len(), 3);
        let found = progress.lock().unwrap().clone();
        assert_eq!(found.asked(), 5);
        let places: Vec<bool> = found
            .found
            .iter()
            .map(|f| matches!(f, Some(Some(_))))
            .collect();
        assert_eq!(places, [true, false, true, true, false]);
        // Again, but the service is down: what is known is found, the rest stays open.
        let down = |_: String| async { Err(crate::Error::msg("down")) };
        let many: Vec<String> = (0..9)
            .map(|n| format!("Street {n}"))
            .chain(addresses)
            .collect();
        let progress = Mutex::new(Progress {
            found: vec![None; many.len()],
            ..Default::default()
        });
        run(&many, &mut answers, &progress, &stop, down, &|| {}, false).await;
        let ended = progress.lock().unwrap().clone();
        assert_eq!((ended.asked(), ended.error.is_some()), (0, true));
    }
}
