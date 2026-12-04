//! VA-API in bundles (AppImage): the host's libva when it is new enough.
//!
//! A VA-API driver exports only `__vaDriverInit_1_<minor>` for the libva it
//! was built with, and libva tries its own minor version and older ones. So
//! the bundled libva (built for old hosts) cannot load the drivers of a
//! newer host; the host's own libva can. Loading the host's libva before
//! libmpv makes FFmpeg use it: the dynamic linker reuses a library that is
//! already loaded under the same name.

use std::path::{Path, PathBuf};

/// The libva version the AppImage bundles, as in its file name
/// (`libva.so.2.2200.0` is 2.22.0). Keep in step with LIBVA_VERSION in
/// scripts/build-appimage.sh (the script checks it).
pub(super) const BUNDLED_LIBVA: u32 = 2200;

/// Where distributions put libva (as the VA-API driver directories).
const HOST_LIB_DIRS: &[&str] = &["/usr/lib/x86_64-linux-gnu", "/usr/lib64", "/usr/lib"];

/// The libva libraries, the main one first.
const LIBVA_NAMES: &[&str] = &[
    "libva.so.2",
    "libva-drm.so.2",
    "libva-x11.so.2",
    "libva-wayland.so.2",
];

/// The version in a libva file name: `libva.so.2.2300.0` → 2300.
fn version_of(file_name: &str) -> Option<u32> {
    file_name
        .strip_prefix("libva.so.2.")?
        .split('.')
        .next()?
        .parse()
        .ok()
}

/// The host's libva directory and version, from the `libva.so.2` link.
fn host_libva(dirs: &[&str]) -> Option<(PathBuf, u32)> {
    dirs.iter().find_map(|dir| {
        let dir = Path::new(dir);
        let target = std::fs::read_link(dir.join("libva.so.2")).ok()?;
        let version = version_of(target.file_name()?.to_str()?)?;
        Some((dir.to_path_buf(), version))
    })
}

/// Use the host's libva instead of the bundled one: only when there is a
/// bundled one and the host's is at least as new (older ones may lack
/// functions FFmpeg was built to use).
fn use_host(bundled: bool, host: Option<u32>) -> bool {
    bundled && host.is_some_and(|v| v >= BUNDLED_LIBVA)
}

/// `2300` → "2.23": the number is minor × 100 + micro of libva 2.
fn version_text(v: u32) -> String {
    format!("2.{}", v / 100)
}

/// Loads the host's libva when it fits better than the bundled one in
/// `bundle_dirs`; returns a line for the debug log, if there is a choice.
pub(super) fn prefer_host(bundle_dirs: &[PathBuf]) -> Option<String> {
    let bundled = bundle_dirs.iter().any(|d| d.join("libva.so.2").exists());
    if !bundled {
        return None;
    }
    let host = host_libva(HOST_LIB_DIRS);
    if !use_host(bundled, host.as_ref().map(|(_, v)| *v)) {
        let found = host.map_or("none".to_string(), |(_, v)| version_text(v));
        return Some(format!(
            "VA-API: bundled libva {} (host: {found})",
            version_text(BUNDLED_LIBVA)
        ));
    }
    let (dir, version) = host?;
    for name in LIBVA_NAMES {
        let path = dir.join(name);
        if !path.exists() {
            continue; // the bundled one serves
        }
        use libloading::os::unix::{Library, RTLD_GLOBAL, RTLD_NOW};
        // SAFETY: loading a system library runs its initialization code;
        // libva is trusted like libmpv.
        match unsafe { Library::open(Some(&path), RTLD_NOW | RTLD_GLOBAL) } {
            // Kept loaded for the whole run, so FFmpeg finds it.
            Ok(lib) => std::mem::forget(lib),
            Err(e) => return Some(format!("VA-API: host {name} failed to load: {e}")),
        }
    }
    Some(format!(
        "VA-API: host libva {} from {} (bundled {})",
        version_text(version),
        dir.display(),
        version_text(BUNDLED_LIBVA)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_read_from_file_names() {
        assert_eq!(version_of("libva.so.2.2300.0"), Some(2300));
        assert_eq!(version_of("libva.so.2.1400.0"), Some(1400));
        assert_eq!(version_of("libva-drm.so.2.2300.0"), None);
        assert_eq!(version_of("libva.so.2"), None);
        assert_eq!(version_text(2300), "2.23");
        assert_eq!(version_text(1400), "2.14");
        assert_eq!(version_text(BUNDLED_LIBVA), "2.22");
    }

    #[test]
    fn the_hosts_libva_is_used_only_if_new_enough_and_bundled() {
        assert!(
            use_host(true, Some(2300)),
            "newer host: its drivers need it"
        );
        assert!(use_host(true, Some(BUNDLED_LIBVA)));
        assert!(!use_host(true, Some(1400)), "older host: the bundled one");
        assert!(!use_host(true, None));
        assert!(!use_host(false, Some(2300)), "not a bundle: nothing to do");
    }

    #[test]
    fn the_host_libva_is_found_by_its_link() {
        let dir = std::env::temp_dir().join(format!("openzap-libva-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("libva.so.2.2300.0"), b"").unwrap();
        std::os::unix::fs::symlink("libva.so.2.2300.0", dir.join("libva.so.2")).unwrap();
        let d = dir.to_str().unwrap();
        assert_eq!(host_libva(&["/nonexistent", d]), Some((dir.clone(), 2300)));
        // No bundled libva: nothing is loaded or reported.
        assert_eq!(prefer_host(&[PathBuf::from("/nonexistent")]), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
