//! Google Earth Pro's own places on this computer: `myplaces.kml`, where it keeps
//! everything saved in its My Places. It is only ever read; GlobeCraft works on a copy.
use std::path::{Path, PathBuf};

/// The files it keeps them in, the one used first.
const FILES: [&str; 2] = ["myplaces.kml", "myplaces.backup.kml"];
/// The folders it keeps them in, under the user's own folder: Windows, macOS, Linux
/// (<https://support.google.com/earth/answer/166438>).
const FOLDERS: [&str; 3] = [
    "AppData/LocalLow/Google/GoogleEarth",
    "Library/Application Support/Google Earth",
    ".googleearth",
];
/// What the copy is called; further ones are numbered.
const COPY: &str = "My Places from Google Earth";
const MAX_COPIES: u32 = 1_000;

/// The user's own folder.
fn home() -> Option<PathBuf> {
    let variable = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(variable).map(PathBuf::from)
}

/// Google Earth's places on this computer, when it has any.
pub fn my_places() -> Option<PathBuf> {
    my_places_under(&home()?)
}

fn my_places_under(home: &Path) -> Option<PathBuf> {
    let holds_some = |path: &PathBuf| std::fs::metadata(path).is_ok_and(|file| file.len() > 0);
    FOLDERS
        .iter()
        .flat_map(|folder| FILES.map(|file| home.join(folder).join(file)))
        .find(holds_some)
}

/// Copies `places` into `folder` under a name not taken yet: opened from there, saving
/// never writes into Google Earth's own file.
pub fn copy_into(places: &Path, folder: &Path) -> Result<PathBuf, crate::Error> {
    std::fs::create_dir_all(folder)?;
    let mut from = std::fs::File::open(places)?;
    for number in 1..=MAX_COPIES {
        let name = match number {
            1 => format!("{COPY}.kml"),
            _ => format!("{COPY} {number}.kml"),
        };
        let to = folder.join(name);
        match std::fs::File::create_new(&to) {
            Ok(mut file) => {
                std::io::copy(&mut from, &mut file)?;
                return Ok(to);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.into()),
        }
    }
    Err(crate::Error::msg("too many copies of these places"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_places_are_found_and_copied_beside_earlier_copies() {
        let home = std::env::temp_dir().join(format!("gc-earth-{}", std::process::id()));
        let folder = home.join(FOLDERS[1]);
        std::fs::create_dir_all(&folder).unwrap();
        assert_eq!(my_places_under(&home), None);
        // An empty file (it crashed while saving) gives way to the backup.
        std::fs::write(folder.join(FILES[0]), "").unwrap();
        std::fs::write(folder.join(FILES[1]), "<kml/>").unwrap();
        let found = my_places_under(&home).unwrap();
        assert!(found.ends_with(FILES[1]));
        let copies = home.join("Documents");
        let first = copy_into(&found, &copies).unwrap();
        let second = copy_into(&found, &copies).unwrap();
        assert!(first.ends_with("My Places from Google Earth.kml"));
        assert!(second.ends_with("My Places from Google Earth 2.kml"));
        assert_eq!(std::fs::read_to_string(second).unwrap(), "<kml/>");
        std::fs::remove_dir_all(home).unwrap();
    }
}
