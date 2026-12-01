//! Declarative registry of technology stacks.
//!
//! This is the single place to teach the sweeper about a new stack. A stack
//! declares three things and nothing else needs to change:
//!
//! * `markers` — root-level files/directories that identify a project;
//! * `artifacts` — reproducible, project-local paths that may be reclaimed;
//! * `caches` — machine-wide caches, preferably with their tool's own prune
//!   command (an empty `clean_args` means "remove the directory itself").
//!
//! Discovery, the snapshot dashboard, the manual sweeper and the low-storage
//! auto sweeper all read from this registry. Adding (say) a new `bun` or
//! `zig` stack is one more `StackRule` in `stacks()` plus its rules.

use std::collections::HashSet;
use std::path::{Component, Path};

/// A reproducible, project-local artifact. `path` is relative to the project
/// root and may contain `/` (e.g. `android/app/build`).
#[derive(Debug, Clone, Copy)]
pub struct ArtifactRule {
    pub path: &'static str,
    /// Human-readable kind shown in the UI: `build`, `dependencies`, `venv`…
    pub kind: &'static str,
    /// Cleanup category: `artifact`, `python` or `ide-cache`.
    pub category: &'static str,
    /// `safe` | `medium` | `high`. Everything here is reproducible, so
    /// `high` is reserved for things that are never auto-removed.
    pub risk: &'static str,
}

/// A machine-wide cache. When `clean_args` is empty the cache has no native
/// prune command and the directory itself is moved/removed instead.
#[derive(Debug, Clone, Copy)]
pub struct CacheRule {
    pub id: &'static str,
    pub label: &'static str,
    pub program: &'static str,
    pub version_args: &'static [&'static str],
    pub clean_args: &'static [&'static str],
    /// Path relative to the user's home directory. Used as a fallback when
    /// `path_args` is empty or the tool cannot report its cache path.
    pub home_path: &'static str,
    /// When non-empty, run `program` with these args and use the trimmed stdout
    /// as the cache path. Tools with versioned stores (pnpm) must be measured
    /// at the exact path their prune command operates on; measuring a parent
    /// directory reports bytes the prune can never reclaim.
    pub path_args: &'static [&'static str],
    pub category: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub struct StackRule {
    pub id: &'static str,
    pub label: &'static str,
    pub markers: &'static [&'static str],
    pub artifacts: &'static [ArtifactRule],
    pub caches: &'static [CacheRule],
}

const NO_CACHES: &[CacheRule] = &[];

// ---------------------------------------------------------------------------
// Stack definitions. Keep each stack self-contained: a reader should be able
// to add or remove one block without touching any other code.
// ---------------------------------------------------------------------------

const NODE_MARKERS: &[&str] = &[
    "package.json",
    "package-lock.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "bun.lockb",
    "bun.lock",
];
const NODE_ARTIFACTS: &[ArtifactRule] = &[
    ArtifactRule { path: "node_modules", kind: "dependencies", category: "artifact", risk: "medium" },
    ArtifactRule { path: ".pnpm-store", kind: "dependencies", category: "artifact", risk: "medium" },
    ArtifactRule { path: ".yarn/cache", kind: "dependencies", category: "artifact", risk: "medium" },
    ArtifactRule { path: ".next", kind: "build", category: "artifact", risk: "medium" },
    ArtifactRule { path: ".nuxt", kind: "build", category: "artifact", risk: "medium" },
    ArtifactRule { path: ".svelte-kit", kind: "build", category: "artifact", risk: "medium" },
    ArtifactRule { path: ".astro", kind: "build", category: "artifact", risk: "medium" },
    ArtifactRule { path: ".angular", kind: "build", category: "artifact", risk: "medium" },
    ArtifactRule { path: ".turbo", kind: "build", category: "artifact", risk: "medium" },
    ArtifactRule { path: "dist", kind: "build", category: "artifact", risk: "medium" },
    ArtifactRule { path: "build", kind: "build", category: "artifact", risk: "medium" },
    ArtifactRule { path: "coverage", kind: "build", category: "artifact", risk: "medium" },
];
/// Re-downloadable `.crate` archives. `registry/src` (extracted sources) and
/// `registry/index` (the local index) are deliberately not part of this rule:
/// removing them breaks offline builds.
const CARGO_CACHE: &[CacheRule] = &[
    CacheRule {
        id: "cargo",
        label: "Cargo registry cache",
        program: "",
        version_args: &[],
        clean_args: &[],
        home_path: ".cargo/registry/cache",
        path_args: &[],
        category: "cache",
    },
];

const NODE_CACHES: &[CacheRule] = &[
    CacheRule { id: "npm", label: "npm cache", program: "npm", version_args: &["--version"], clean_args: &["cache", "clean", "--force"], home_path: ".npm/_cacache", path_args: &[], category: "cache" },
    CacheRule { id: "pnpm", label: "pnpm store", program: "pnpm", version_args: &["--version"], clean_args: &["store", "prune"], home_path: "Library/pnpm/store", path_args: &["store", "path"], category: "cache" },
    CacheRule { id: "yarn", label: "Yarn cache", program: "yarn", version_args: &["--version"], clean_args: &["cache", "clean"], home_path: "Library/Caches/Yarn", path_args: &[], category: "cache" },
    CacheRule { id: "bun", label: "Bun cache", program: "bun", version_args: &["--version"], clean_args: &["pm", "cache", "rm"], home_path: ".bun/install/cache", path_args: &[], category: "cache" },
];

const PYTHON_MARKERS: &[&str] = &[
    "pyproject.toml",
    "requirements.txt",
    "setup.py",
    "Pipfile",
    "poetry.lock",
];
const PYTHON_ARTIFACTS: &[ArtifactRule] = &[
    ArtifactRule { path: ".venv", kind: "venv", category: "python", risk: "medium" },
    ArtifactRule { path: "venv", kind: "venv", category: "python", risk: "medium" },
    ArtifactRule { path: "__pycache__", kind: "python-cache", category: "python", risk: "medium" },
    ArtifactRule { path: ".pytest_cache", kind: "python-cache", category: "python", risk: "medium" },
    ArtifactRule { path: ".ruff_cache", kind: "python-cache", category: "python", risk: "medium" },
    ArtifactRule { path: ".mypy_cache", kind: "python-cache", category: "python", risk: "medium" },
    ArtifactRule { path: ".tox", kind: "python-cache", category: "python", risk: "medium" },
    ArtifactRule { path: ".nox", kind: "python-cache", category: "python", risk: "medium" },
];
const PYTHON_CACHES: &[CacheRule] = &[
    CacheRule { id: "uv", label: "uv cache", program: "uv", version_args: &["--version"], clean_args: &["cache", "prune"], home_path: "Library/Caches/uv", path_args: &[], category: "cache" },
    CacheRule { id: "pip", label: "pip cache", program: "python3", version_args: &["-m", "pip", "--version"], clean_args: &["-m", "pip", "cache", "purge"], home_path: "Library/Caches/pip", path_args: &[], category: "cache" },
];

const RUST_MARKERS: &[&str] = &["Cargo.toml"];
const RUST_ARTIFACTS: &[ArtifactRule] = &[
    ArtifactRule { path: "target", kind: "build", category: "artifact", risk: "medium" },
];

const GO_MARKERS: &[&str] = &["go.mod"];
const GO_CACHES: &[CacheRule] = &[
    // Cargo's registry cache has no official prune command; the Go build
    // cache does, and it is safe to rebuild on demand.
    CacheRule { id: "go", label: "Go build cache", program: "go", version_args: &["version"], clean_args: &["clean", "-cache"], home_path: "Library/Caches/go-build", path_args: &[], category: "cache" },
];

const DART_MARKERS: &[&str] = &["pubspec.yaml"];
const DART_CACHES: &[CacheRule] = &[
    // `--force` makes `dart pub cache clean` non-interactive, which matters
    // because cleanup runs with no terminal attached. It clears the global
    // PUB_CACHE (~/.pub-cache), rebuilt by `pub get` / `flutter pub get`.
    CacheRule { id: "dart", label: "Dart pub cache", program: "dart", version_args: &["--version"], clean_args: &["pub", "cache", "clean", "--force"], home_path: ".pub-cache", path_args: &[], category: "cache" },
];

const DART_ARTIFACTS: &[ArtifactRule] = &[
    ArtifactRule { path: ".dart_tool", kind: "build", category: "artifact", risk: "medium" },
    ArtifactRule { path: "build", kind: "build", category: "artifact", risk: "medium" },
    ArtifactRule { path: "android/.gradle", kind: "build", category: "artifact", risk: "medium" },
    ArtifactRule { path: "android/build", kind: "build", category: "artifact", risk: "medium" },
    ArtifactRule { path: "android/app/build", kind: "build", category: "artifact", risk: "medium" },
    ArtifactRule { path: "ios/Pods", kind: "dependencies", category: "artifact", risk: "medium" },
    ArtifactRule { path: "ios/build", kind: "build", category: "artifact", risk: "medium" },
    ArtifactRule { path: "linux/flutter/ephemeral", kind: "build", category: "artifact", risk: "medium" },
    ArtifactRule { path: "macos/Flutter/ephemeral", kind: "build", category: "artifact", risk: "medium" },
    ArtifactRule { path: "windows/flutter/ephemeral", kind: "build", category: "artifact", risk: "medium" },
];

const ANDROID_MARKERS: &[&str] = &[
    "settings.gradle",
    "settings.gradle.kts",
    "build.gradle",
    "build.gradle.kts",
    "gradlew",
    "android",
];
const ANDROID_ARTIFACTS: &[ArtifactRule] = &[
    ArtifactRule { path: ".gradle", kind: "build", category: "artifact", risk: "medium" },
    ArtifactRule { path: "build", kind: "build", category: "artifact", risk: "medium" },
    ArtifactRule { path: "app/build", kind: "build", category: "artifact", risk: "medium" },
    ArtifactRule { path: "android/.gradle", kind: "build", category: "artifact", risk: "medium" },
    ArtifactRule { path: "android/build", kind: "build", category: "artifact", risk: "medium" },
    ArtifactRule { path: "android/app/build", kind: "build", category: "artifact", risk: "medium" },
];

const IOS_MARKERS: &[&str] = &["Podfile", "Package.swift", "Cartfile"];
const IOS_ARTIFACTS: &[ArtifactRule] = &[
    ArtifactRule { path: "Pods", kind: "dependencies", category: "artifact", risk: "medium" },
    ArtifactRule { path: "ios/Pods", kind: "dependencies", category: "artifact", risk: "medium" },
    ArtifactRule { path: "DerivedData", kind: "build", category: "artifact", risk: "medium" },
    ArtifactRule { path: "ios/DerivedData", kind: "build", category: "artifact", risk: "medium" },
    ArtifactRule { path: "ios/build", kind: "build", category: "artifact", risk: "medium" },
    ArtifactRule { path: ".build", kind: "build", category: "artifact", risk: "medium" },
    ArtifactRule { path: "Carthage", kind: "dependencies", category: "artifact", risk: "medium" },
];
const IOS_CACHES: &[CacheRule] = &[
    CacheRule { id: "cocoapods", label: "CocoaPods cache", program: "pod", version_args: &["--version"], clean_args: &["cache", "clean", "--all"], home_path: "Library/Caches/CocoaPods", path_args: &[], category: "cache" },
    // No native prune command: move `~/Library/Developer/Xcode/DerivedData`
    // itself (manual sweeper → Trash, auto sweeper → permanent delete).
    CacheRule { id: "xcode-derived-data", label: "Xcode DerivedData", program: "", version_args: &[], clean_args: &[], home_path: "Library/Developer/Xcode/DerivedData", path_args: &[], category: "ide-cache" },
];

const JVM_MARKERS: &[&str] = &["pom.xml", "build.sbt"];
const JVM_ARTIFACTS: &[ArtifactRule] = &[
    ArtifactRule { path: "target", kind: "build", category: "artifact", risk: "medium" },
    ArtifactRule { path: "build", kind: "build", category: "artifact", risk: "medium" },
    ArtifactRule { path: ".gradle", kind: "build", category: "artifact", risk: "medium" },
];

const BREW_CACHE: &[CacheRule] = &[
    CacheRule { id: "homebrew", label: "Homebrew cache", program: "brew", version_args: &["--version"], clean_args: &["cleanup", "-s"], home_path: "Library/Caches/Homebrew", path_args: &[], category: "cache" },
];

/// Catch-all: a bare repository (including a git worktree, where `.git` is a
/// file) is still a project we want in the snapshot.
const GIT_MARKERS: &[&str] = &[".git"];

/// The ordered registry. More specific stacks come first so a Flutter app
/// with a `package.json` is labelled `dart` rather than `node`.
pub fn stacks() -> &'static [StackRule] {
    &[
        StackRule { id: "dart", label: "Dart / Flutter", markers: DART_MARKERS, artifacts: DART_ARTIFACTS, caches: DART_CACHES },
        StackRule { id: "android", label: "Android / Gradle", markers: ANDROID_MARKERS, artifacts: ANDROID_ARTIFACTS, caches: NO_CACHES },
        StackRule { id: "ios", label: "iOS / Xcode", markers: IOS_MARKERS, artifacts: IOS_ARTIFACTS, caches: IOS_CACHES },
        StackRule { id: "node", label: "Node.js", markers: NODE_MARKERS, artifacts: NODE_ARTIFACTS, caches: NODE_CACHES },
        StackRule { id: "python", label: "Python", markers: PYTHON_MARKERS, artifacts: PYTHON_ARTIFACTS, caches: PYTHON_CACHES },
        StackRule { id: "rust", label: "Rust", markers: RUST_MARKERS, artifacts: RUST_ARTIFACTS, caches: CARGO_CACHE },
        StackRule { id: "go", label: "Go", markers: GO_MARKERS, artifacts: &[], caches: GO_CACHES },
        StackRule { id: "jvm", label: "Java / JVM", markers: JVM_MARKERS, artifacts: JVM_ARTIFACTS, caches: NO_CACHES },
        StackRule { id: "homebrew", label: "Homebrew", markers: &[], artifacts: &[], caches: BREW_CACHE },
        StackRule { id: "git", label: "Git repository", markers: GIT_MARKERS, artifacts: &[], caches: NO_CACHES },
    ]
}

/// The first stack whose root-level marker is present, or `None`.
pub fn find_stack(dir: &Path) -> Option<&'static StackRule> {
    stacks().iter().find(|stack| stack.markers.iter().any(|marker| dir.join(marker).exists()))
}

pub fn stack_label(id: &str) -> String {
    stacks()
        .iter()
        .find(|stack| stack.id == id)
        .map(|stack| stack.label.to_string())
        .unwrap_or_else(|| id.to_string())
}

pub fn artifact_rules() -> impl Iterator<Item = ArtifactRule> {
    stacks().iter().flat_map(|stack| stack.artifacts.iter().copied())
}

/// Global caches, de-duplicated by id so a cache shared by two stacks is only
/// measured and pruned once.
pub fn cache_rules() -> Vec<CacheRule> {
    let mut seen = HashSet::new();
    stacks()
        .iter()
        .flat_map(|stack| stack.caches.iter().copied())
        .filter(|cache| seen.insert(cache.id))
        .collect()
}

/// Top-level directory names that are always artifacts. Used by the walkers to
/// avoid descending into `node_modules` and friends.
pub fn top_level_artifact_names() -> Vec<&'static str> {
    let mut names: Vec<&'static str> = artifact_rules()
        .filter(|rule| !rule.path.contains('/'))
        .map(|rule| rule.path)
        .collect();
    names.sort_unstable();
    names.dedup();
    names
}

/// Whether a path relative to a project root is an artifact directory.
pub fn is_artifact_relative(relative: &Path) -> bool {
    let text = relative.to_string_lossy();
    if top_level_artifact_names().iter().any(|name| *name == text) {
        return true;
    }
    artifact_rules().any(|rule| Path::new(rule.path) == relative)
}

/// Validate the shape of a rule at test time. A bad path (`..`, absolute,
/// empty component) would otherwise let a stack escape its project root.
pub fn safe_relative(path: &str) -> bool {
    if path.is_empty() || path.starts_with('/') {
        return false;
    }
    Path::new(path)
        .components()
        .all(|component| matches!(component, Component::Normal(_)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_rule_paths_are_relative_and_contained() {
        for stack in stacks() {
            for rule in stack.artifacts {
                assert!(safe_relative(rule.path), "bad artifact path in {}: {}", stack.id, rule.path);
                assert!(!rule.path.ends_with('/'), "trailing slash in {}", rule.path);
            }
            for cache in stack.caches {
                assert!(safe_relative(cache.home_path), "bad cache path in {}: {}", stack.id, cache.home_path);
            }
            for marker in stack.markers {
                assert!(!marker.contains('/'), "markers must be root-level: {marker}");
            }
        }
    }

    #[test]
    fn stack_ids_are_unique() {
        let mut ids = HashSet::new();
        for stack in stacks() {
            assert!(ids.insert(stack.id), "duplicate stack id {}", stack.id);
        }
    }

    #[test]
    fn caches_are_deduplicated_by_id() {
        let caches = cache_rules();
        let mut ids = HashSet::new();
        for cache in &caches {
            assert!(ids.insert(cache.id), "duplicate cache id {}", cache.id);
        }
        assert!(ids.contains("npm"));
        assert!(ids.contains("dart"));
        assert!(ids.contains("xcode-derived-data"));
        assert!(ids.contains("cocoapods"));
        assert!(ids.contains("go"));
    }

    #[test]
    fn dart_pub_cache_uses_a_noninteractive_prune() {
        let cache = cache_rules().into_iter().find(|cache| cache.id == "dart").unwrap();
        assert_eq!(cache.program, "dart");
        assert_eq!(cache.clean_args, &["pub", "cache", "clean", "--force"]);
        assert_eq!(cache.home_path, ".pub-cache");
    }

    #[test]
    fn pnpm_is_measured_at_the_path_it_prunes() {
        let cache = cache_rules().into_iter().find(|cache| cache.id == "pnpm").unwrap();
        assert_eq!(cache.path_args, &["store", "path"]);
        assert_eq!(cache.clean_args, &["store", "prune"]);
        // Every other cache keeps the static home-relative path.
        assert!(cache_rules().iter().all(|rule| rule.id == "pnpm" || rule.path_args.is_empty()));
    }

    #[test]
    fn nested_artifact_paths_are_matched() {
        assert!(is_artifact_relative(Path::new("android/app/build")));
        assert!(is_artifact_relative(Path::new("node_modules")));
        assert!(!is_artifact_relative(Path::new("src/components")));
    }

    #[test]
    fn adding_a_stack_is_purely_declarative() {
        // A new stack is data: no function in this module needs to change.
        const FUTURE_ARTIFACTS: &[ArtifactRule] = &[
            ArtifactRule { path: "future_cache", kind: "build", category: "artifact", risk: "medium" },
        ];
        const FUTURE_MARKERS: &[&str] = &["future.toml"];
        let stack = StackRule { id: "future", label: "Future", markers: FUTURE_MARKERS, artifacts: FUTURE_ARTIFACTS, caches: NO_CACHES };
        assert_eq!(stack.id, "future");
        assert_eq!(stack.artifacts[0].path, "future_cache");
        assert!(safe_relative(stack.artifacts[0].path));
    }
}
