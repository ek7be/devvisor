//! Versioned settings bundles and named profiles.
//!
//! A bundle is just the settings envelope as text. Import never applies a file
//! directly: it validates the version, decodes and sanitises it, and returns a
//! preview so the UI can show what would change and ask for confirmation. A
//! profile is a named bundle under app-data `profiles/`.

use std::path::{Path, PathBuf};

use devvisor_core::settings::{Settings, SETTINGS_VERSION};
use serde::Serialize;
use serde_json::Value;

/// What the UI shows before applying an imported bundle or profile.
#[derive(Debug, Clone, Serialize)]
pub struct ImportPreview {
    pub version: u32,
    pub changed_sections: Vec<String>,
    pub settings: Settings,
}

const SECTIONS: &[&str] = &[
    "general",
    "cleanup",
    "auto_cleanup",
    "ui",
    "wellness",
    "menu_bar",
    "monitoring",
    "integrations",
    "custom_actions",
    "ux",
    "projects",
];

/// Read the version without interpreting any other field. A missing version is
/// treated as the legacy version 0; a newer one is refused outright so a
/// downgrade can never half-apply a future schema.
fn validate(text: &str) -> Result<Value, String> {
    let value: Value = serde_json::from_str(text)
        .map_err(|_| "That file is not valid JSON. Nothing was imported.".to_string())?;
    if !value.is_object() {
        return Err("That file is not a Devvisor settings object.".to_string());
    }
    let version = value.get("version").and_then(Value::as_u64).unwrap_or(0);
    if version > SETTINGS_VERSION as u64 {
        return Err(format!(
            "That file was written by a newer Devvisor (version {version}). Nothing was imported."
        ));
    }
    Ok(value)
}

pub fn export_bundle(settings: &Settings) -> String {
    settings.encode()
}

/// Decode, sanitise and describe an imported bundle. No filesystem or state
/// change happens here — the caller applies `preview.settings` on approval.
pub fn import_bundle(text: &str, current: &Settings) -> Result<ImportPreview, String> {
    let value = validate(text)?;
    let settings = Settings::decode(text).sanitized();
    let before = serde_json::to_value(current).unwrap_or(Value::Null);
    let after = serde_json::to_value(&settings).unwrap_or(Value::Null);
    let changed_sections = SECTIONS
        .iter()
        .filter(|name| before.get(**name) != after.get(**name))
        .map(|name| (*name).to_string())
        .collect();
    let version = value
        .get("version")
        .and_then(Value::as_u64)
        .unwrap_or(SETTINGS_VERSION as u64) as u32;
    Ok(ImportPreview {
        version,
        changed_sections,
        settings,
    })
}

pub fn profile_dir(dir: &Path) -> PathBuf {
    dir.join("profiles")
}

/// Profile names are single file stems: no separators, no dot segments, no
/// whitespace. This makes traversal and overwriting other app-data impossible.
pub fn valid_profile_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
}

fn profile_file(dir: &Path, name: &str) -> Result<PathBuf, String> {
    if !valid_profile_name(name) {
        return Err("Profile names may only use letters, numbers, '-' and '_' (max 64).".to_string());
    }
    Ok(profile_dir(dir).join(format!("{name}.json")))
}

pub fn list_profiles(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(profile_dir(dir)) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| {
            let stem = entry.path().file_stem()?.to_str()?.to_string();
            valid_profile_name(&stem).then_some(stem)
        })
        .collect();
    names.sort();
    names.dedup();
    names
}

pub fn save_profile(dir: &Path, name: &str, settings: &Settings) -> Result<(), String> {
    let target = profile_file(dir, name)?;
    std::fs::create_dir_all(target.parent().unwrap_or(dir))
        .map_err(|error| format!("Could not create the profiles folder: {error}"))?;
    let temporary = target.with_extension("json.tmp");
    std::fs::write(&temporary, export_bundle(settings))
        .map_err(|error| format!("Could not write profile: {error}"))?;
    std::fs::rename(&temporary, &target)
        .map_err(|error| format!("Could not save profile: {error}"))
}

pub fn load_profile(dir: &Path, name: &str, current: &Settings) -> Result<ImportPreview, String> {
    let target = profile_file(dir, name)?;
    let text = std::fs::read_to_string(&target)
        .map_err(|_| format!("Profile '{name}' was not found."))?;
    import_bundle(&text, current)
}

#[cfg(test)]
mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("devvisor-profiles-{name}-{unique}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn import_round_trips_an_envelope() {
        let mut settings = Settings::default();
        settings.general.scan_interval_ms = 3_000;
        settings.ux.onboarding_seen = true;
        settings
            .projects
            .insert("/work/app".into(), devvisor_core::settings::ProjectMeta {
                pinned: true,
                label: "App".into(),
                color: "teal".into(),
                note: "primary".into(),
            });
        let preview = import_bundle(&export_bundle(&settings), &Settings::default()).unwrap();
        assert_eq!(preview.settings.general.scan_interval_ms, 3_000);
        assert!(preview.settings.ux.onboarding_seen);
        assert!(preview.settings.projects["/work/app"].pinned);
        assert!(preview.changed_sections.contains(&"general".to_string()));
        assert!(preview.changed_sections.contains(&"projects".to_string()));
    }

    #[test]
    fn malformed_and_future_files_are_refused() {
        assert!(import_bundle("not json", &Settings::default()).is_err());
        assert!(import_bundle("[]", &Settings::default()).is_err());
        let error = import_bundle(r#"{"version":99}"#, &Settings::default()).unwrap_err();
        assert!(error.contains("newer Devvisor"));
    }

    #[test]
    fn profiles_are_isolated_and_sanitised_on_load() {
        let dir = temp_dir("isolation");
        let mut work = Settings::default();
        work.general.scan_interval_ms = 3_000;
        let mut personal = Settings::default();
        personal.general.scan_interval_ms = 9_000;
        save_profile(&dir, "work", &work).unwrap();
        save_profile(&dir, "personal", &personal).unwrap();
        assert_eq!(list_profiles(&dir), vec!["personal", "work"]);

        let loaded = load_profile(&dir, "work", &personal).unwrap();
        assert_eq!(loaded.settings.general.scan_interval_ms, 3_000);
        assert_eq!(personal.general.scan_interval_ms, 9_000);

        std::fs::write(
            profile_dir(&dir).join("old.json"),
            r#"{"version":1,"general":{"scan_interval_ms":1000000}}"#,
        )
        .unwrap();
        let sanitized = load_profile(&dir, "old", &personal).unwrap();
        assert_eq!(sanitized.settings.general.scan_interval_ms, 60_000);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn profile_names_cannot_escape_the_folder() {
        for name in ["", "../settings", "a/b", "a b", ".hidden", &"x".repeat(65)] {
            assert!(!valid_profile_name(name));
        }
        assert!(valid_profile_name("work_2026-11"));
    }
}
