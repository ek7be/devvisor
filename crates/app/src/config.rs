//! Local-only persistence for all settings. There is no account or telemetry:
//! a single versioned JSON file lives in Tauri's app-data directory. An older
//! `cleanup.json` is read as a version-0 file and migrated on first save.

use std::path::{Path, PathBuf};

use devvisor_core::settings::Settings;

pub fn file(dir: &Path) -> PathBuf {
    dir.join("settings.json")
}

fn legacy_file(dir: &Path) -> PathBuf {
    dir.join("cleanup.json")
}

/// Directory for data-only user adapters. Resolved from the same bundle
/// identifier Tauri uses for `app_data_dir()`, so registry setup can load
/// adapters before an `AppHandle` exists. A missing directory is normal.
pub fn user_adapter_dir(identifier: &str) -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|home| home.join("Library").join("Application Support"));
    #[cfg(target_os = "linux")]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local").join("share")));
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    let base: Option<PathBuf> = None;
    base.map(|path| path.join(identifier).join("adapters"))
}

pub fn load(dir: &Path) -> Settings {
    let text = std::fs::read_to_string(file(dir))
        .or_else(|_| std::fs::read_to_string(legacy_file(dir)))
        .unwrap_or_default();
    Settings::decode(&text)
}

/// Write to a sibling temp file first so an interrupted save cannot leave a
/// half-written config behind. The legacy file is intentionally kept as a
/// backup rather than deleted.
pub fn save(dir: &Path, settings: &Settings) -> std::io::Result<()> {
    // The app-data directory does not exist on a fresh dev install, so make
    // sure it is there before writing the temp file (mirrors auto_history).
    std::fs::create_dir_all(dir)?;
    let target = file(dir);
    let temporary = target.with_extension("json.tmp");
    std::fs::write(&temporary, settings.encode())?;
    std::fs::rename(&temporary, &target)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("devvisor-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn migrates_legacy_file_into_the_single_settings_file() {
        let dir = temp_dir("legacy");
        std::fs::write(legacy_file(&dir), r#"{"idle_days":4,"dry_run":false}"#).unwrap();

        let settings = load(&dir);
        assert_eq!(settings.version, devvisor_core::settings::SETTINGS_VERSION);
        assert_eq!(settings.cleanup.idle_days, 4);
        assert!(!settings.cleanup.dry_run);

        save(&dir, &settings).unwrap();
        assert!(file(&dir).exists());
        let reloaded = load(&dir);
        assert_eq!(reloaded.cleanup.idle_days, 4);
        assert_eq!(reloaded.general.scan_interval_ms, 2_000);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_creates_a_missing_directory() {
        // app_data_dir() does not exist on a fresh dev install; save must
        // create it rather than failing with "No such file or directory".
        let dir = std::env::temp_dir().join(format!(
            "devvisor-settings-new-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!dir.exists());

        let mut settings = Settings::default();
        settings.cleanup.dry_run = false;
        save(&dir, &settings).unwrap();

        assert!(file(&dir).exists());
        assert!(!load(&dir).cleanup.dry_run);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn prefers_the_versioned_file_when_both_exist() {
        let dir = temp_dir("versioned");
        std::fs::write(legacy_file(&dir), r#"{"idle_days":9}"#).unwrap();
        let mut settings = Settings::default();
        settings.cleanup.idle_days = 3;
        save(&dir, &settings).unwrap();

        assert_eq!(load(&dir).cleanup.idle_days, 3);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
