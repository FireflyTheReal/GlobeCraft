//! Finds the OpenXR runtime of the headset's maker and opens it, as Khronos' loader does
//! ("OpenXR Loader Design", runtime discovery): the loader itself would be one more
//! library to build and ship.
use crate::Trouble;
use openxr::sys;
use std::path::{Path, PathBuf};

/// The runtime and its library, which stays loaded: a runtime may keep threads of its own.
pub(crate) fn open() -> Result<openxr::Entry, Trouble> {
    let manifest = manifest().ok_or(Trouble::NoRuntime)?;
    let named =
        |error: &dyn std::fmt::Display| Trouble::Other(format!("{}: {error}", manifest.display()));
    let text = std::fs::read_to_string(&manifest).map_err(|error| named(&error))?;
    let (library, negotiate) = named_library(&manifest, &text).map_err(|error| named(&error))?;
    // SAFETY: the library is the one the user's system names as its OpenXR runtime, which
    // every program that shows something in a headset loads.
    let library = unsafe { libloading::Library::new(&library) }.map_err(|error| named(&error))?;
    let library = Box::leak(Box::new(library));
    // SAFETY: the loader's interface gives a function of this name this signature.
    let negotiate: libloading::Symbol<'_, sys::pfn::NegotiateLoaderRuntimeInterface> =
        unsafe { library.get(negotiate.as_bytes()) }.map_err(|error| named(&error))?;
    let asked = sys::NegotiateLoaderInfo {
        struct_type: sys::NegotiateLoaderInfo::TYPE,
        struct_version: sys::NegotiateLoaderInfo::VERSION,
        struct_size: size_of::<sys::NegotiateLoaderInfo>(),
        min_interface_version: 1,
        max_interface_version: 1,
        min_api_version: openxr::Version::new(1, 0, 0),
        max_api_version: openxr::Version::new(1, 0x3ff, 0xfff),
    };
    let mut told = sys::NegotiateRuntimeRequest {
        struct_type: sys::NegotiateRuntimeRequest::TYPE,
        struct_version: sys::NegotiateRuntimeRequest::VERSION,
        struct_size: size_of::<sys::NegotiateRuntimeRequest>(),
        runtime_interface_version: 0,
        runtime_api_version: openxr::Version::new(0, 0, 0),
        get_instance_proc_addr: None,
    };
    // SAFETY: both structures are as the interface asks for them and live through the call.
    let result = unsafe { negotiate(&asked, &mut told) };
    if result != sys::Result::SUCCESS {
        return Err(named(&format!("the runtime refused ({result:?})")));
    }
    let find = (told.get_instance_proc_addr).ok_or_else(|| named(&"the runtime has no way in"))?;
    // SAFETY: it is the runtime's own `xrGetInstanceProcAddr`, and its library stays.
    unsafe { openxr::Entry::from_get_instance_proc_addr(find, &()) }.map_err(|error| named(&error))
}

/// The runtime's library, as its manifest names it, and its negotiating function.
fn named_library(manifest: &Path, text: &str) -> Result<(PathBuf, String), String> {
    let json: serde_json::Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let runtime = &json["runtime"];
    let path = runtime["library_path"]
        .as_str()
        .ok_or("no library is named")?;
    let library = Path::new(path);
    // A bare name is looked for by the system; another path begins at the manifest, where
    // that really is.
    let library = if library.is_absolute() || library.components().count() < 2 {
        library.to_owned()
    } else {
        let real = std::fs::canonicalize(manifest).unwrap_or_else(|_| manifest.to_owned());
        real.parent().unwrap_or(Path::new("")).join(library)
    };
    let function = "xrNegotiateLoaderRuntimeInterface";
    let function = runtime["functions"][function].as_str().unwrap_or(function);
    Ok((library, function.to_owned()))
}

/// The manifest of the runtime the system uses.
fn manifest() -> Option<PathBuf> {
    if let Some(told) = std::env::var_os("XR_RUNTIME_JSON").filter(|told| !told.is_empty()) {
        return Some(told.into());
    }
    active()
}

#[cfg(windows)]
fn active() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    /// Longer than any path Windows has (UTF-16 units).
    const PATH_UNITS: usize = 32_768;
    let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
    let (key, value) = (wide(r"SOFTWARE\Khronos\OpenXR\1"), wide("ActiveRuntime"));
    let mut path = vec![0_u16; PATH_UNITS];
    let mut bytes = (path.len() * size_of::<u16>()) as u32;
    // SAFETY: both names end with a zero, and `bytes` is the size of `path`.
    let result = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            path.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    let end = path.iter().position(|&unit| unit == 0)?;
    (result == ERROR_SUCCESS && end > 0).then(|| std::ffi::OsString::from_wide(&path[..end]).into())
}

#[cfg(not(windows))]
fn active() -> Option<PathBuf> {
    let var = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
    let home = var("HOME").map(PathBuf::from);
    let mut folders: Vec<PathBuf> = Vec::new();
    folders.extend(
        (var("XDG_CONFIG_HOME").map(PathBuf::from))
            .or_else(|| home.as_ref().map(|home| home.join(".config"))),
    );
    let listed = |name: &str, usual: &str| {
        let list = var(name).unwrap_or_else(|| usual.to_owned());
        list.split(':').map(PathBuf::from).collect::<Vec<_>>()
    };
    folders.extend(listed("XDG_CONFIG_DIRS", "/etc/xdg"));
    folders.push("/etc".into());
    folders.extend(
        (var("XDG_DATA_HOME").map(PathBuf::from))
            .or_else(|| home.as_ref().map(|home| home.join(".local/share"))),
    );
    folders.extend(listed("XDG_DATA_DIRS", "/usr/local/share:/usr/share"));
    first_in(&folders)
}

#[cfg(not(windows))]
fn first_in(folders: &[PathBuf]) -> Option<PathBuf> {
    let own = format!("active_runtime.{}.json", std::env::consts::ARCH);
    folders
        .iter()
        .flat_map(|folder| {
            [&own, "active_runtime.json"].map(|name| folder.join("openxr/1").join(name))
        })
        .find(|path| path.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_library_is_looked_for_from_its_manifest() {
        let read = |path: &str| {
            let text = serde_json::json!({"runtime": {"library_path": path}}).to_string();
            named_library(Path::new("/nowhere/openxr/1/a.json"), &text)
        };
        let function = "xrNegotiateLoaderRuntimeInterface".to_owned();
        assert_eq!(
            read("libopenxr_monado.so").unwrap(),
            ("libopenxr_monado.so".into(), function.clone())
        );
        let beside = Path::new("/nowhere/openxr/1/../../lib/x.so").to_owned();
        assert_eq!(read("../../lib/x.so").unwrap(), (beside, function));
        assert!(named_library(Path::new("a.json"), "{}").is_err());
        assert!(named_library(Path::new("a.json"), "runtime").is_err());
        let own = r#"{"runtime": {"library_path": "x.dll",
            "functions": {"xrNegotiateLoaderRuntimeInterface": "other"}}}"#;
        assert_eq!(named_library(Path::new("a.json"), own).unwrap().1, "other");
    }

    #[cfg(not(windows))]
    #[test]
    fn the_first_folder_with_a_runtime_counts() {
        let root = std::env::temp_dir().join(format!("gc-openxr-{}", std::process::id()));
        let folders = ["a", "b", "c"].map(|name| root.join(name));
        for folder in &folders[1..] {
            let folder = folder.join("openxr/1");
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("active_runtime.json"), "{}").unwrap();
        }
        let found = first_in(&folders);
        assert_eq!(first_in(&folders[..1]), None);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(found, Some(folders[1].join("openxr/1/active_runtime.json")));
    }
}
