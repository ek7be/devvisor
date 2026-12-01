//! Locate and encode a project's own icon for a dev-server row.
//!
//! The app deliberately makes no network calls for icons: files are read from
//! the detected project directory, validated, cached by path + mtime, and
//! handed to the UI as a data URL. This keeps the privacy promise intact and
//! avoids widening Tauri's asset-protocol scope.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use std::time::SystemTime;

use base64::Engine;

/// Resolved icon path -> (last modified, data URL).
pub type IconCache = RwLock<HashMap<PathBuf, (SystemTime, String)>>;

const MAX_ICON_BYTES: u64 = 512 * 1024;

/// Checked in order. Framework-specific locations come first so an icon the
/// project actually uses (e.g. Next.js `app/icon.png`) beats a generic
/// `public/favicon.ico` left over from a template.
const CANDIDATES: &[&str] = &[
    "app/icon.png",
    "app/icon.svg",
    "app/icon.jpg",
    "app/icon.jpeg",
    "app/icon.webp",
    "app/favicon.ico",
    "src/app/icon.png",
    "src/app/icon.svg",
    "src/app/favicon.ico",
    "public/favicon.ico",
    "public/favicon.png",
    "public/favicon.svg",
    "public/icon.png",
    "public/icon.svg",
    "static/favicon.png",
    "static/favicon.svg",
    "static/favicon.ico",
    "src/favicon.ico",
    "favicon.ico",
    "favicon.png",
    "favicon.svg",
];

pub fn new_cache() -> IconCache {
    RwLock::new(HashMap::new())
}

/// Return the data URL for an icon in `root`, using the cache when the file is
/// unchanged. `None` means the UI should fall back to its brand glyph.
pub fn icon_for_project(root: Option<&Path>, cache: &IconCache) -> Option<String> {
    let (path, modified) = find_icon(root?)?;

    if let Ok(guard) = cache.read() {
        if let Some((cached_mtime, data)) = guard.get(&path) {
            if *cached_mtime == modified {
                return Some(data.clone());
            }
        }
    }

    let data = encode(&path)?;
    if let Ok(mut guard) = cache.write() {
        guard.insert(path, (modified, data.clone()));
    }
    Some(data)
}

/// First candidate that is a regular file, stays inside the project root, and
/// has a supported image extension. Symlinks are canonicalised so a link out
/// of the project cannot be used to read arbitrary files.
fn find_icon(root: &Path) -> Option<(PathBuf, SystemTime)> {
    let root = fs::canonicalize(root).ok()?;
    for candidate in CANDIDATES {
        let path = root.join(candidate);
        let Ok(metadata) = fs::metadata(&path) else { continue };
        if !metadata.is_file() || metadata.len() == 0 || metadata.len() > MAX_ICON_BYTES {
            continue;
        }
        if mime_for(&path).is_none() {
            continue;
        }
        let Ok(resolved) = fs::canonicalize(&path) else { continue };
        if !resolved.starts_with(&root) {
            continue;
        }
        return Some((resolved, metadata.modified().ok()?));
    }
    None
}

fn mime_for(path: &Path) -> Option<&'static str> {
    match path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => Some("image/png"),
        "svg" => Some("image/svg+xml"),
        "ico" => Some("image/x-icon"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        _ => None,
    }
}

fn encode(path: &Path) -> Option<String> {
    let mime = mime_for(path)?;
    let bytes = fs::read(path).ok()?;
    if bytes.is_empty() || bytes.len() as u64 > MAX_ICON_BYTES {
        return None;
    }
    Some(format!(
        "data:{};base64,{}",
        mime,
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    static NEXT_DIR: AtomicU32 = AtomicU32::new(0);

    struct TempProject(PathBuf);

    impl TempProject {
        fn new() -> Self {
            let n = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "devvisor-icons-{}-{}",
                std::process::id(),
                n
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempProject {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn finds_and_encodes_a_nextjs_app_icon() {
        let project = TempProject::new();
        fs::create_dir_all(project.0.join("app")).unwrap();
        fs::write(project.0.join("app/icon.png"), b"\x89PNG\r\n\x1a\n").unwrap();

        let cache = new_cache();
        let icon = icon_for_project(Some(&project.0), &cache).unwrap();
        assert!(icon.starts_with("data:image/png;base64,"));
        assert_eq!(icon, icon_for_project(Some(&project.0), &cache).unwrap());
    }

    #[test]
    fn prefers_framework_icon_over_generic_favicon() {
        let project = TempProject::new();
        fs::create_dir_all(project.0.join("app")).unwrap();
        fs::create_dir_all(project.0.join("public")).unwrap();
        fs::write(project.0.join("app/icon.svg"), "<svg/>").unwrap();
        fs::write(project.0.join("public/favicon.ico"), b"ico").unwrap();

        let icon = icon_for_project(Some(&project.0), &new_cache()).unwrap();
        assert!(icon.starts_with("data:image/svg+xml;base64,"));
    }

    #[test]
    fn no_project_or_no_icon_falls_back() {
        let cache = new_cache();
        let project = TempProject::new();
        assert!(icon_for_project(None, &cache).is_none());
        assert!(icon_for_project(Some(&project.0), &cache).is_none());
    }

    #[test]
    fn ignores_non_image_files() {
        let project = TempProject::new();
        fs::write(project.0.join("favicon.txt"), "not an image").unwrap();
        assert!(icon_for_project(Some(&project.0), &new_cache()).is_none());
    }
}
