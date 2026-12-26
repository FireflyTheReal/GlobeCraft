use std::path::{Path, PathBuf};
/// The cache folder's name beside [`data_base`] until caches moved to the system's cache
/// location (see [`migrate_cache`]).
const OLD_CACHE_FOLDER: &str = "globecraft_tiles";
/// The same folder before the project was renamed from EarthCraft.
const LEGACY_DATA_FOLDER: &str = "earthcraft_tiles";

/// An environment variable naming a folder; unset and empty are the same.
fn env_dir(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// The settings folder a run named (`GLOBECRAFT_CONFIG_DIR`) or isolated (a cache
/// folder named without a config folder, or a test's own folder); None for the user's.
fn named_config_dir() -> Option<PathBuf> {
    let var = env_dir;
    if let Some(dir) = var("GLOBECRAFT_CONFIG_DIR") {
        return Some(dir);
    }
    ((var("XDG_CACHE_HOME").is_some() && var("XDG_CONFIG_HOME").is_none())
        || ISOLATED.get().is_some())
    .then(cache_dir)
}

/// Where the old cache folders were made.
fn data_base() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(std::env::temp_dir)
}

/// The app's own folder on Android and iPadOS, which only the host app knows (its
/// sandbox). Set once at start-up, before anything reads or writes the cache.
static APP_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Keeps caches and settings in `dir` (the mobile apps' sandbox folder). Returns false
/// if a folder was set already: the first one stays.
pub fn use_app_dir(dir: PathBuf) -> bool {
    APP_DIR.set(dir).is_ok()
}

/// A folder of this process's own for the cache and the settings, once a test asked
/// for one ([`isolate_unless_named`]).
static ISOLATED: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// For tests that start the app: unless the run names its folders (`XDG_CACHE_HOME`,
/// `GLOBECRAFT_CONFIG_DIR`, as the screenshot probes do), the cache and the settings go
/// to a temporary folder of this process, so `cargo test` never writes the developer's
/// own `settings.json` or cache.
pub fn isolate_unless_named() {
    if env_dir("XDG_CACHE_HOME").is_none() && env_dir("GLOBECRAFT_CONFIG_DIR").is_none() {
        ISOLATED.get_or_init(|| {
            let temp = std::env::temp_dir();
            remove_ended_test_folders(&temp);
            temp.join(format!("{ISOLATED_PREFIX}{}", std::process::id()))
        });
    }
}

/// The isolated folders' names: this, then the process id.
const ISOLATED_PREFIX: &str = "globecraft-test-";
/// Where a process's liveness cannot be asked (not Linux), an isolated folder untouched
/// this long is taken to be left by a test run that has ended (seconds: a day).
const ENDED_TEST_FOLDER_SECS: u64 = 24 * 3_600;

/// Removes the isolated folders of test processes that have ended: nothing removes a
/// folder when its process exits, and each held about 40 MB of tiles.
fn remove_ended_test_folders(temp: &std::path::Path) {
    let Ok(entries) = std::fs::read_dir(temp) else {
        return;
    };
    let own = std::process::id();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(pid) = name
            .to_str()
            .and_then(|name| name.strip_prefix(ISOLATED_PREFIX))
            .and_then(|pid| pid.parse::<u32>().ok())
        else {
            continue;
        };
        if pid != own && test_run_ended(pid, &entry.path()) {
            // Best effort: another run may be sweeping it at the same time.
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

fn test_run_ended(pid: u32, folder: &std::path::Path) -> bool {
    if cfg!(target_os = "linux") {
        return !std::path::Path::new("/proc").join(pid.to_string()).exists();
    }
    std::fs::metadata(folder)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|modified| modified.elapsed().ok())
        .is_some_and(|age| age.as_secs() > ENDED_TEST_FOLDER_SECS)
}

/// Downloads and anything else GlobeCraft can fetch again: `~/Library/Caches/GlobeCraft`
/// on macOS, `%LOCALAPPDATA%\GlobeCraft` on Windows, `~/.cache/globecraft` elsewhere.
/// `XDG_CACHE_HOME` names the parent on every system, so a run can be isolated. The
/// mobile apps name their own folder ([`use_app_dir`]).
pub(crate) fn cache_dir() -> PathBuf {
    if let Some(dir) = APP_DIR.get() {
        return dir.join("cache");
    }
    if let Some(base) = env_dir("XDG_CACHE_HOME").or_else(|| ISOLATED.get().cloned()) {
        return base.join("globecraft");
    }
    let base = if cfg!(windows) {
        env_dir("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        env_dir("HOME").map(|home| home.join("Library").join("Caches"))
    } else {
        env_dir("HOME").map(|home| home.join(".cache"))
    };
    let folder = if cfg!(any(windows, target_os = "macos")) {
        "GlobeCraft"
    } else {
        "globecraft"
    };
    base.unwrap_or_else(std::env::temp_dir).join(folder)
}

fn old_cache_dir() -> PathBuf {
    data_base().join(OLD_CACHE_FOLDER)
}

/// Moves the cache folder of earlier versions (`globecraft_tiles`) to [`cache_dir`] by
/// renaming it, once. Returns whether it moved. Call first at startup, before anything
/// writes to the cache.
pub fn migrate_cache() -> std::io::Result<bool> {
    migrate_cache_in(&old_cache_dir(), &cache_dir())
}

fn migrate_cache_in(old: &Path, new: &Path) -> std::io::Result<bool> {
    if old == new || !old.is_dir() || new.exists() {
        return Ok(false);
    }
    if let Some(parent) = new.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::rename(old, new)?;
    Ok(true)
}

/// The files that hold the user's choices rather than downloads. They live in
/// [`config_dir`], which cache cleaners leave alone.
const CONFIG_FILES: [&str; 5] = [
    "settings.json",
    "lang.txt",
    "open-kml.json",
    "service-keys.json",
    "assistant-keys.json",
];

/// Folder for settings, the language choice, the open-KML list and the key files:
/// `~/Library/Application Support/GlobeCraft` on macOS, `%APPDATA%\GlobeCraft` on
/// Windows, `$XDG_CONFIG_HOME/globecraft` (or `~/.config/globecraft`) elsewhere.
/// `GLOBECRAFT_CONFIG_DIR` names another. A cache folder named with `XDG_CACHE_HOME`
/// and no `XDG_CONFIG_HOME` keeps the configuration beside the cache, so a run isolated
/// that way (as the screenshot tests are) cannot write the user's real settings.
pub(crate) fn config_dir() -> PathBuf {
    if let Some(dir) = APP_DIR.get() {
        return dir.join("config");
    }
    if let Some(dir) = named_config_dir() {
        return dir;
    }
    let var = env_dir;
    let base = if cfg!(windows) {
        var("APPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|home| home.join("Library").join("Application Support"))
    } else {
        var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|home| home.join(".config")))
    };
    let folder = if cfg!(any(windows, target_os = "macos")) {
        "GlobeCraft"
    } else {
        "globecraft"
    };
    base.map_or_else(cache_dir, |base| base.join(folder))
}

/// The file that guards the GPU renderer's start (`globecraft_render::backend`): left
/// behind by a start that crashed, so the next one keeps to the CPU.
pub fn gpu_start_marker() -> PathBuf {
    config_dir().join("gpu-start")
}

/// Moves settings and keys written by versions that kept them with the caches into
/// [`config_dir`]. A file already there wins. Returns how many moved. Call once at
/// startup, after [`migrate_legacy_data`] and before anything reads settings.
pub fn migrate_config() -> std::io::Result<usize> {
    // The old cache folder too, in case moving it failed.
    Ok(migrate_config_in(&cache_dir(), &config_dir())?
        + migrate_config_in(&old_cache_dir(), &config_dir())?)
}

fn migrate_config_in(cache: &Path, config: &Path) -> std::io::Result<usize> {
    if cache == config {
        return Ok(0);
    }
    let mut moved = 0;
    for name in CONFIG_FILES {
        let (from, to) = (cache.join(name), config.join(name));
        if !from.is_file() || to.exists() {
            continue;
        }
        std::fs::create_dir_all(config)?;
        // A rename keeps a key file's private mode; across volumes, copy (which keeps
        // the permission bits) and then remove the old one.
        if std::fs::rename(&from, &to).is_err() {
            std::fs::copy(&from, &to)?;
            std::fs::remove_file(&from)?;
        }
        moved += 1;
    }
    Ok(moved)
}

/// Copies settings, placemarks, keys and caches from an EarthCraft installation the first
/// time GlobeCraft starts. The old folder is left untouched. Returns whether anything
/// was copied. Call once at startup, before anything reads settings.
pub fn migrate_legacy_data() -> std::io::Result<bool> {
    migrate_folder(&data_base().join(LEGACY_DATA_FOLDER), &cache_dir())
}

/// Deletes what the removed border pipeline (before 2026-10-25) downloaded: the whole
/// `geo` folder (national municipal files, geoBoundaries, Natural Earth detail levels,
/// Overpass answers and the old copy of the Wayback release list; often hundreds of MB)
/// and the empty `overture` folder. Nothing stores files there any more: do not reuse
/// these names. Returns the bytes freed. Cheap when there is nothing to remove (one
/// failed directory read); run it off the UI thread.
pub fn remove_retired_caches() -> u64 {
    remove_retired_in(&cache_dir())
}

fn remove_retired_in(root: &Path) -> u64 {
    let geo = root.join("geo");
    let freed = std::fs::read_dir(&geo)
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|entry| entry.metadata().ok())
                .filter(std::fs::Metadata::is_file)
                .map(|meta| meta.len())
                .sum()
        })
        .unwrap_or(0);
    let removed = std::fs::remove_dir_all(&geo).is_ok();
    // The other worlds' tiles from before their maps were better (26 Dec 2026).
    let _ = std::fs::remove_dir_all(root.join("worlds"));
    // Only removed when empty.
    let _ = std::fs::remove_dir(root.join("overture"));
    if removed { freed } else { 0 }
}

fn migrate_folder(legacy: &Path, target: &Path) -> std::io::Result<bool> {
    if target.exists() || !legacy.is_dir() {
        return Ok(false);
    }
    // Copy next to the target and rename, so an interrupted copy is never mistaken
    // for a finished migration.
    let partial = target.with_extension("migrating");
    if partial.exists() {
        std::fs::remove_dir_all(&partial)?;
    }
    copy_tree(legacy, &partial)?;
    std::fs::rename(&partial, target)?;
    Ok(true)
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let destination = to.join(entry.file_name());
        if kind.is_dir() {
            copy_tree(&entry.path(), &destination)?;
        } else if kind.is_file() {
            std::fs::copy(entry.path(), destination)?;
        }
    }
    Ok(())
}

/// Writes `bytes` to `path` so that a crash, power loss or full disk leaves either the old
/// file or the new one, never a short one: a temporary file beside it is written, flushed
/// to disk and renamed over the target. `private` makes the file readable by the user only
/// (Unix).
pub(crate) fn write_atomic(path: &Path, bytes: &[u8], private: bool) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    // A name of its own per write: two writes of one file sharing a temporary file
    // could interleave into broken content (audit 2026-12-01).
    static WRITES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let mut temp_name = path.file_name().unwrap_or_default().to_owned();
    temp_name.push(format!(
        ".{}-{}.tmp",
        std::process::id(),
        WRITES.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let temp = path.with_file_name(temp_name);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    if private {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    #[cfg(not(unix))]
    let _ = private;
    let result = (|| -> std::io::Result<()> {
        let mut file = options.open(&temp)?;
        // A temporary file left by an earlier attempt keeps its old mode on open.
        #[cfg(unix)]
        if private {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        }
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

pub(crate) fn user_home() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
}
/// Default output folder: `~/<parent>/GlobeCraft` (e.g. Pictures/GlobeCraft).
pub(crate) fn default_out_dir(parent: &str) -> String {
    // A run with settings of its own (tests, probes, a test copy of the app) keeps its
    // places and pictures beside them: a test app's Save wrote the user's own
    // `~/Documents/GlobeCraft/placemarks.kml` (2026-12-02).
    match named_config_dir() {
        Some(dir) => dir.join(parent).to_string_lossy().into_owned(),
        None => user_default_out_dir(parent),
    }
}

/// The user's own folder for files of a kind (`Documents`, `Pictures`): its GlobeCraft
/// folder, or the home folder's when there is none of that kind.
pub(crate) fn user_default_out_dir(parent: &str) -> String {
    let home = user_home();
    let base = if home.join(parent).is_dir() {
        home.join(parent)
    } else {
        home
    };
    base.join("GlobeCraft").to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_of_ended_test_runs_are_removed_and_live_ones_kept() {
        let temp = std::env::temp_dir().join(format!("globecraft-sweep-{}", std::process::id()));
        // No process has this id (Linux's pid_max is at most 2^22).
        let ended = temp.join(format!("{ISOLATED_PREFIX}{}", u32::MAX - 1));
        let own = temp.join(format!("{ISOLATED_PREFIX}{}", std::process::id()));
        let other = temp.join("globecraft-test-notes");
        for folder in [&ended, &own, &other] {
            std::fs::create_dir_all(folder.join("tiles")).unwrap();
        }
        remove_ended_test_folders(&temp);
        assert_eq!(!ended.exists(), cfg!(target_os = "linux"));
        assert!(own.exists() && other.exists());
        std::fs::remove_dir_all(&temp).unwrap();
    }

    #[test]
    fn an_isolated_run_keeps_its_places_and_pictures_beside_its_settings() {
        isolate_unless_named();
        let places = PathBuf::from(default_out_dir("Documents"));
        assert!(places.starts_with(config_dir()), "{}", places.display());
        assert_ne!(places, user_home().join("Documents").join("GlobeCraft"));
    }

    #[test]
    fn legacy_data_is_copied_once_and_left_in_place() {
        let root = std::env::temp_dir().join(format!("globecraft-migrate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let legacy = root.join(LEGACY_DATA_FOLDER);
        let target = root.join(OLD_CACHE_FOLDER);
        std::fs::create_dir_all(legacy.join("geo")).unwrap();
        std::fs::write(legacy.join("settings.json"), b"{}").unwrap();
        std::fs::write(legacy.join("geo/a.json"), b"[]").unwrap();
        assert!(migrate_folder(&legacy, &target).unwrap());
        assert_eq!(std::fs::read(target.join("geo/a.json")).unwrap(), b"[]");
        assert!(legacy.join("settings.json").exists());
        // Later starts keep GlobeCraft's own data.
        std::fs::write(target.join("settings.json"), b"{\"new\":1}").unwrap();
        assert!(!migrate_folder(&legacy, &target).unwrap());
        assert_eq!(
            std::fs::read(target.join("settings.json")).unwrap(),
            b"{\"new\":1}"
        );
        // Nothing to migrate on a fresh machine.
        assert!(!migrate_folder(&root.join("missing"), &root.join("other")).unwrap());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_old_cache_folder_is_renamed_once() {
        let root = std::env::temp_dir().join(format!("globecraft-cache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (old, new) = (root.join(OLD_CACHE_FOLDER), root.join("Caches/GlobeCraft"));
        std::fs::create_dir_all(old.join("esri_sat")).unwrap();
        std::fs::write(old.join("esri_sat/1.tile"), b"tile").unwrap();
        assert!(migrate_cache_in(&old, &new).unwrap());
        assert_eq!(std::fs::read(new.join("esri_sat/1.tile")).unwrap(), b"tile");
        assert!(!old.exists());
        // A later old folder never replaces the new one.
        std::fs::create_dir_all(&old).unwrap();
        assert!(!migrate_cache_in(&old, &new).unwrap());
        assert!(!migrate_cache_in(&root.join("missing"), &root.join("other")).unwrap());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn configuration_moves_out_of_the_cache_once_and_never_overwrites() {
        let root = std::env::temp_dir().join(format!("globecraft-config-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (cache, config) = (root.join("cache"), root.join("config"));
        std::fs::create_dir_all(&cache).unwrap();
        std::fs::write(cache.join("settings.json"), b"old settings").unwrap();
        std::fs::write(cache.join("service-keys.json"), b"{}").unwrap();
        std::fs::write(cache.join("map_data_roads.sqlite"), b"cache").unwrap();
        assert_eq!(migrate_config_in(&cache, &config).unwrap(), 2);
        assert_eq!(
            std::fs::read(config.join("settings.json")).unwrap(),
            b"old settings"
        );
        assert!(!cache.join("settings.json").exists());
        assert!(cache.join("map_data_roads.sqlite").exists(), "caches stay");
        // A later file in the cache (an older version ran) does not replace the moved one.
        std::fs::write(cache.join("settings.json"), b"stale").unwrap();
        assert_eq!(migrate_config_in(&cache, &config).unwrap(), 0);
        assert_eq!(
            std::fs::read(config.join("settings.json")).unwrap(),
            b"old settings"
        );
        assert_eq!(migrate_config_in(&cache, &cache).unwrap(), 0);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn atomic_writes_replace_the_whole_file_and_leave_no_temporary_file() {
        let root = std::env::temp_dir().join(format!("globecraft-atomic-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let path = root.join("nested").join("settings.json");
        write_atomic(&path, b"{\"first\":1, \"long\":\"value\"}", false).unwrap();
        write_atomic(&path, b"{}", true).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"{}");
        let leftovers = |dir: &Path| {
            std::fs::read_dir(dir)
                .unwrap()
                .filter(|entry| {
                    entry
                        .as_ref()
                        .unwrap()
                        .file_name()
                        .to_string_lossy()
                        .ends_with(".tmp")
                })
                .count()
        };
        assert_eq!(leftovers(&root.join("nested")), 0);
        // Writes of one file at once (keys saved per typed letter) each land whole.
        let texts: Vec<String> = (0..8)
            .map(|n| format!("{{\"key\":\"{}\"}}", "k".repeat(n * 50)))
            .collect();
        std::thread::scope(|scope| {
            for text in &texts {
                let path = &path;
                scope.spawn(move || write_atomic(path, text.as_bytes(), true).unwrap());
            }
        });
        let last = String::from_utf8(std::fs::read(&path).unwrap()).unwrap();
        assert!(texts.contains(&last), "{last}");
        assert_eq!(leftovers(&root.join("nested")), 0);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        // A destination that cannot be replaced fails and cleans up after itself.
        std::fs::create_dir_all(root.join("dir")).unwrap();
        assert!(write_atomic(&root.join("dir"), b"x", false).is_err());
        assert_eq!(leftovers(&root), 0);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn retired_downloads_go_and_other_data_stays() {
        let root = std::env::temp_dir().join(format!("globecraft-retired-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("geo")).unwrap();
        std::fs::create_dir_all(root.join("overture")).unwrap();
        std::fs::write(root.join("geo").join("wayback_config"), b"list").unwrap();
        std::fs::write(root.join("geo").join("old_municipal_file"), b"0123456789").unwrap();
        std::fs::write(root.join("settings.json"), b"{}").unwrap();
        assert_eq!(remove_retired_in(&root), 14);
        assert!(!root.join("geo").exists());
        assert!(!root.join("overture").exists());
        assert!(root.join("settings.json").exists());
        assert_eq!(remove_retired_in(&root), 0);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
