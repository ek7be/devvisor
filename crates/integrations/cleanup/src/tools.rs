//! Machine-wide caches. Every cache rule comes from the declarative stack
//! registry, so a new tool only needs a `CacheRule` entry there.
//!
//! When a tool exposes a native prune command we use it — we never `rm -rf` a
//! cache the package manager can clean itself. Caches without one (currently
//! Xcode DerivedData) are represented by an empty `clean_args` and are
//! removed as a directory instead.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use devvisor_core::types::CleanupConfig;

use crate::discovery::dir_size;
use crate::stacks;

pub struct ToolCache {
    pub id: &'static str,
    pub label: &'static str,
    pub program: &'static str,
    pub version_args: &'static [&'static str],
    pub clean_args: &'static [&'static str],
    pub cache_path: PathBuf,
    pub size_bytes: u64,
    pub available: bool,
    pub category: &'static str,
    /// True when the tool itself reported `cache_path` (via `path_args`).
    /// Used to decide whether we can safely identify inactive stores.
    pub path_resolved: bool,
}

/// A pnpm store belonging to a major version other than the one the `pnpm` on
/// PATH uses. Such a store is never pruned by the tool's own command, so its
/// bytes would otherwise be reported as reclaimable and never freed.
#[derive(Debug, Clone)]
pub struct VersionedStore {
    pub version: u32,
    pub path: PathBuf,
    pub size_bytes: u64,
}

fn home() -> PathBuf {
    std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_default()
}

/// Cache locations differ per OS. The registry stores macOS-relative paths as
/// the reference; here they are mapped to the conventional XDG/AppData
/// locations. `None` means the tool has no cache on this platform, so the rule
/// is skipped rather than offering an empty target.
#[cfg(target_os = "macos")]
fn home_path_for(cache: &stacks::CacheRule) -> Option<&'static str> {
    Some(cache.home_path)
}

#[cfg(target_os = "linux")]
fn home_path_for(cache: &stacks::CacheRule) -> Option<&'static str> {
    Some(match cache.id {
        "pnpm" => ".local/share/pnpm/store",
        "yarn" => ".cache/yarn",
        "uv" => ".cache/uv",
        "pip" => ".cache/pip",
        "go" => ".cache/go-build",
        "cocoapods" => ".cache/CocoaPods",
        "homebrew" => ".cache/Homebrew",
        "xcode-derived-data" => return None,
        _ => cache.home_path,
    })
}

#[cfg(target_os = "windows")]
fn home_path_for(cache: &stacks::CacheRule) -> Option<&'static str> {
    Some(match cache.id {
        "pnpm" => "AppData/Local/pnpm/store",
        "yarn" => "AppData/Local/Yarn/Cache",
        "uv" => "AppData/Local/uv/cache",
        "pip" => "AppData/Local/pip/Cache",
        "go" => "AppData/Local/go-build",
        "cocoapods" | "xcode-derived-data" | "homebrew" => return None,
        _ => cache.home_path,
    })
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
fn home_path_for(cache: &stacks::CacheRule) -> Option<&'static str> {
    Some(cache.home_path)
}

fn canonical_or_self(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn tool_available(program: &str, args: &[&str]) -> bool {
    let Ok(output) = Command::new(program).args(args).output() else {
        return false;
    };
    output.status.success()
}

/// Ask the tool where its cache actually lives. Some tools keep several
/// versioned stores and only prune the active one; measuring a parent
/// directory reports bytes the prune command never touches.
fn resolve_cache_path(program: &str, args: &[&str]) -> Option<PathBuf> {
    let output = Command::new(program).args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let path = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim());
    // A path outside the home directory would fail revalidation anyway, so
    // treat an unexpected answer as "unresolved" and use the static fallback.
    if path.is_absolute() && path.starts_with(home()) && path.is_dir() {
        Some(path)
    } else {
        None
    }
}

fn cache_enabled(config: &CleanupConfig, cache: &stacks::CacheRule) -> bool {
    if cache.category == "ide-cache" {
        // Honour the historical `ide-cache:xcode` switch as well as the
        // registry id, so older settings files keep their meaning.
        return config.is_enabled("ide-cache:xcode")
            && config.is_enabled(&format!("ide-cache:{}", cache.id));
    }
    config.is_enabled(&format!("cache:{}", cache.id))
}

/// `availability` is a session cache: checking several `--version`
/// subprocesses on every preview is needlessly slow.
pub fn tool_caches(
    config: &CleanupConfig,
    availability: &mut HashMap<String, bool>,
) -> Vec<ToolCache> {
    stacks::cache_rules()
        .into_iter()
        .filter(|cache| cache_enabled(config, cache) && home_path_for(cache).is_some())
        .map(|cache| {
            let has_native_prune = !cache.clean_args.is_empty();
            let detected = if has_native_prune {
                match availability.get(cache.id) {
                    Some(value) => *value,
                    None => {
                        let value = tool_available(cache.program, cache.version_args);
                        availability.insert(cache.id.to_string(), value);
                        value
                    }
                }
            } else {
                true
            };
            let fallback = home().join(home_path_for(&cache).unwrap_or(cache.home_path));
            let (cache_path, path_resolved) = if detected && !cache.path_args.is_empty() {
                match resolve_cache_path(cache.program, cache.path_args) {
                    Some(path) => (path, true),
                    None => (fallback, false),
                }
            } else {
                (fallback, false)
            };
            let size_bytes = dir_size(&cache_path);
            let available = if has_native_prune {
                detected
            } else {
                cache_path.is_dir() && size_bytes > 0
            };
            ToolCache {
                id: cache.id,
                label: cache.label,
                program: cache.program,
                version_args: cache.version_args,
                clean_args: cache.clean_args,
                cache_path,
                size_bytes,
                available,
                category: cache.category,
                path_resolved,
            }
        })
        .collect()
}

/// Root that holds pnpm's per-major-version stores (`v10`, `v11`, …).
pub fn pnpm_store_root() -> PathBuf {
    let rule = stacks::cache_rules()
        .into_iter()
        .find(|cache| cache.id == "pnpm")
        .expect("pnpm cache rule is registered");
    home().join(home_path_for(&rule).unwrap_or(rule.home_path))
}

fn parse_store_version(name: &str) -> Option<u32> {
    let digits = name.strip_prefix('v')?;
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// Find every `vN` directory under `store_root` except the active store.
/// Directories are validated by name and real path (symlinks are skipped), so
/// this can only discover paths inside the store root.
pub fn pnpm_version_stores(store_root: &Path, active_store: Option<&Path>) -> Vec<VersionedStore> {
    let active = active_store.map(canonical_or_self);
    let mut stores = Vec::new();
    let Ok(entries) = std::fs::read_dir(store_root) else {
        return stores;
    };
    for entry in entries.flatten() {
        if !entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(version) = parse_store_version(&name) else {
            continue;
        };
        let path = entry.path();
        if active.as_ref().is_some_and(|active| canonical_or_self(&path) == *active) {
            continue;
        }
        let size_bytes = dir_size(&path);
        if size_bytes == 0 {
            continue;
        }
        stores.push(VersionedStore { version, path, size_bytes });
    }
    stores.sort_by(|left, right| right.version.cmp(&left.version));
    stores
}

/// Kept as a small convenience for callers that only need Xcode DerivedData.
pub fn derived_data(config: &CleanupConfig) -> Option<PathBuf> {
    let rule = stacks::cache_rules()
        .into_iter()
        .find(|cache| cache.id == "xcode-derived-data")?;
    if !cache_enabled(config, &rule) {
        return None;
    }
    let path = home().join(home_path_for(&rule)?);
    path.is_dir().then_some(path)
}

pub fn is_under_home(path: &Path) -> bool {
    path.starts_with(home())
}

#[cfg(test)]
mod tests {
    use super::*;
    use devvisor_core::types::{CleanupAction, CleanupTarget};
    use devvisor_core::util::now_unix;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_root(tag: &str) -> PathBuf {
        let seed = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        std::env::temp_dir().join(format!("devvisor-stores-{tag}-{seed}"))
    }

    #[test]
    fn derived_data_rule_is_declarative() {
        let rule = stacks::cache_rules().into_iter().find(|c| c.id == "xcode-derived-data").unwrap();
        assert_eq!(rule.category, "ide-cache");
        assert!(rule.clean_args.is_empty());
        assert_eq!(rule.home_path, "Library/Developer/Xcode/DerivedData");
    }

    #[test]
    fn legacy_xcode_switch_disables_derived_data() {
        let mut config = CleanupConfig::default();
        config.enabled.insert("ide-cache:xcode".into(), false);
        assert!(derived_data(&config).is_none());
    }

    #[test]
    fn only_numbered_version_directories_are_stores() {
        assert_eq!(parse_store_version("v11"), Some(11));
        assert_eq!(parse_store_version("v0"), Some(0));
        assert_eq!(parse_store_version("v"), None);
        assert_eq!(parse_store_version("vx"), None);
        assert_eq!(parse_store_version("11"), None);
        assert_eq!(parse_store_version("v11-tmp"), None);
    }

    #[test]
    fn versioned_stores_skip_the_active_store_and_empty_dirs() {
        let root = temp_root("discover");
        let active = root.join("v10");
        let inactive = root.join("v11");
        fs::create_dir_all(active.join("files")).unwrap();
        fs::create_dir_all(inactive.join("files")).unwrap();
        fs::create_dir_all(root.join("v12")).unwrap(); // empty: skipped
        fs::create_dir_all(root.join("other")).unwrap(); // not a version: skipped
        fs::write(active.join("files/a.bin"), vec![0u8; 128]).unwrap();
        fs::write(inactive.join("files/b.bin"), vec![0u8; 256]).unwrap();

        let stores = pnpm_version_stores(&root, Some(&active));
        assert_eq!(stores.len(), 1, "{stores:?}");
        assert_eq!(stores[0].version, 11);
        assert_eq!(stores[0].size_bytes, 256);

        fs::remove_dir_all(&root).ok();
    }

    fn trash_target(path: PathBuf) -> CleanupTarget {
        CleanupTarget {
            id: "test:cargo".into(),
            source: "cleanup".into(),
            category: "cache".into(),
            label: "Cargo registry cache".into(),
            path: path.clone(),
            size_bytes: 1,
            action: CleanupAction::Trash { path },
            risk: "safe".into(),
            reason: String::new(),
            enabled: true,
            project: None,
        }
    }

    #[test]
    fn cargo_cache_rule_resolves_under_home_and_never_matches_sources() {
        let rule = stacks::cache_rules().into_iter().find(|cache| cache.id == "cargo").unwrap();
        assert_eq!(rule.category, "cache");
        assert!(rule.clean_args.is_empty());
        let cache = home().join(rule.home_path);
        assert!(cache.to_string_lossy().replace('\\', "/").ends_with("/.cargo/registry/cache"));
        let source = home().join(".cargo/registry/src");
        assert!(!source.starts_with(&cache));
        let error = crate::safety::revalidate(&trash_target(source), &CleanupConfig::default(), &[])
            .unwrap_err();
        assert!(error.contains("protected"), "{error}");
        let index = home().join(".cargo/registry/index");
        let error = crate::safety::revalidate(&trash_target(index), &CleanupConfig::default(), &[])
            .unwrap_err();
        assert!(error.contains("protected"), "{error}");
    }

    #[cfg(unix)]
    #[test]
    fn cargo_cache_target_refuses_symlinks() {
        let root = home().join(format!(".devvisor-cargo-test-{}", now_unix()));
        let link = root.join("cache-link");
        fs::create_dir_all(&root).unwrap();
        std::os::unix::fs::symlink(std::env::temp_dir(), &link).unwrap();
        let error =
            crate::safety::revalidate(&trash_target(link), &CleanupConfig::default(), &[]).unwrap_err();
        assert!(error.contains("symlink"), "{error}");
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn cache_paths_follow_the_current_os() {
        let rule = stacks::cache_rules().into_iter().find(|cache| cache.id == "pnpm").unwrap();
        let path = home_path_for(&rule).unwrap();
        #[cfg(target_os = "macos")]
        assert_eq!(path, "Library/pnpm/store");
        #[cfg(target_os = "linux")]
        assert_eq!(path, ".local/share/pnpm/store");
        #[cfg(target_os = "windows")]
        assert_eq!(path, "AppData/Local/pnpm/store");

        #[cfg(not(target_os = "macos"))]
        {
            let xcode = stacks::cache_rules()
                .into_iter()
                .find(|cache| cache.id == "xcode-derived-data")
                .unwrap();
            assert!(home_path_for(&xcode).is_none());
        }
    }
}
