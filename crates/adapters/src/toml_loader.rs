//! Safe, data-only adapters loaded from `adapters/*.toml` in app-data.
//!
//! A downloaded file can only describe how to *recognise* a project and which
//! loopback health path to probe. It cannot name a program to execute: the
//! optional lifecycle values are names from a fixed vocabulary whose argv is
//! compiled into this binary. Parse failures are reported to the caller, never
//! allowed to abort startup.

use std::fs;
use std::path::Path;

use serde::Deserialize;

use devvisor_core::traits::FrameworkAdapter;
use devvisor_core::types::{HealthSpec, LifecycleSpec, ProcessInfo, ProjectInfo};

use crate::helpers::{cmd_has, has_dependency};

/// Bounds keep a hand-edited adapter folder from becoming a disk-filling or
/// startup-stalling vector.
pub const MAX_FILES: usize = 25;
pub const MAX_FILE_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Deserialize)]
struct TomlHealth {
    /// Loopback-relative path, e.g. `/healthz`. Full URLs are rejected.
    path: String,
    #[serde(default)]
    expect_status: u16,
}

#[derive(Debug, Clone, Deserialize)]
struct TomlSchema {
    id: String,
    display_name: String,
    icon: String,
    #[serde(default)]
    default_ports: Vec<u16>,
    /// Project dependency names (package.json/pyproject markers).
    #[serde(default)]
    markers: Vec<String>,
    /// Fixed command-line substrings used for matching.
    #[serde(default)]
    command_tokens: Vec<String>,
    #[serde(default)]
    score: u8,
    #[serde(default)]
    health: Option<TomlHealth>,
    /// Names from a fixed vocabulary — never an argv supplied by the file.
    #[serde(default)]
    lifecycle: Option<TomlLifecycle>,
}

#[derive(Debug, Clone, Deserialize)]
struct TomlLifecycle {
    status: Option<String>,
    logs: Option<String>,
}

fn valid_name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_'))
}

/// The only lifecycle commands a TOML adapter may select. Both programs are
/// allowlisted runtimes and neither can interpret an argument from the file.
fn fixed_argv(name: &str) -> Option<Vec<String>> {
    match name {
        "node-version" => Some(vec!["node".into(), "--version".into()]),
        "python-version" => Some(vec!["python".into(), "--version".into()]),
        _ => None,
    }
}

/// One validated adapter. Strings are interned once because `FrameworkAdapter`
/// returns `&'static str`; this happens only for trusted, validated input.
pub struct TomlAdapter {
    id: &'static str,
    display_name: &'static str,
    icon: &'static str,
    default_ports: &'static [u16],
    markers: Vec<String>,
    command_tokens: Vec<String>,
    score: u8,
    health: Option<HealthSpec>,
    lifecycle: Option<LifecycleSpec>,
}

impl TomlAdapter {
    pub fn id_str(&self) -> &str {
        self.id
    }
}

fn leak(value: String) -> &'static str {
    Box::leak(value.into_boxed_str())
}

/// Parse and validate one TOML document. Any unsafe or malformed field is a
/// hard reject for that file, not a silent downgrade.
pub fn parse(text: &str) -> Result<TomlAdapter, String> {
    let schema: TomlSchema = toml::from_str(text).map_err(|error| error.to_string())?;
    if !valid_name(&schema.id) {
        return Err("invalid adapter id".into());
    }
    if schema.display_name.trim().is_empty() || schema.display_name.len() > 64 {
        return Err("invalid display_name".into());
    }
    if !valid_name(&schema.icon) {
        return Err("invalid icon".into());
    }
    if schema.default_ports.len() > 32 {
        return Err("too many default ports".into());
    }
    if schema.markers.len() > 32
        || schema.markers.iter().any(|marker| marker.len() > 64 || marker.trim().is_empty())
    {
        return Err("invalid markers".into());
    }
    if schema.command_tokens.len() > 32
        || schema
            .command_tokens
            .iter()
            .any(|token| token.len() > 64 || token.trim().is_empty())
    {
        return Err("invalid command_tokens".into());
    }
    let health = match schema.health {
        Some(spec) => {
            if !spec.path.starts_with('/')
                || spec.path.len() > 128
                || spec.path.chars().any(|ch| ch.is_whitespace() || ch == '\\')
            {
                return Err("health.path must be a loopback-relative path".into());
            }
            if spec.expect_status > 599 {
                return Err("health.expect_status is out of range".into());
            }
            Some(HealthSpec { path: spec.path, expect_status: spec.expect_status })
        }
        None => None,
    };
    let lifecycle = match schema.lifecycle {
        Some(spec) => {
            let status = spec.status.as_deref().and_then(fixed_argv);
            let logs = spec.logs.as_deref().and_then(fixed_argv);
            if (spec.status.is_some() && status.is_none()) || (spec.logs.is_some() && logs.is_none()) {
                return Err("lifecycle values must come from the fixed vocabulary".into());
            }
            if status.is_none() && logs.is_none() {
                None
            } else {
                Some(LifecycleSpec { status, logs, stop: None, restart: None })
            }
        }
        None => None,
    };
    let ports: &'static [u16] = Box::leak(schema.default_ports.into_boxed_slice());
    Ok(TomlAdapter {
        id: leak(schema.id),
        display_name: leak(schema.display_name),
        icon: leak(schema.icon),
        default_ports: ports,
        markers: schema.markers,
        command_tokens: schema.command_tokens,
        score: schema.score.min(100),
        health,
        lifecycle,
    })
}

impl FrameworkAdapter for TomlAdapter {
    fn id(&self) -> &'static str {
        self.id
    }
    fn display_name(&self) -> &'static str {
        self.display_name
    }
    fn icon(&self) -> &'static str {
        self.icon
    }
    fn default_ports(&self) -> &[u16] {
        self.default_ports
    }
    fn match_score(&self, process: &ProcessInfo, project: &ProjectInfo) -> u8 {
        let marker = self.markers.iter().any(|name| has_dependency(project, name));
        let command = self.command_tokens.iter().any(|token| cmd_has(process, token));
        if marker || command {
            self.score.max(1)
        } else {
            0
        }
    }
    fn health(&self, _url: &str) -> Option<HealthSpec> {
        self.health.clone()
    }
    fn lifecycle(&self) -> Option<LifecycleSpec> {
        self.lifecycle.clone()
    }
}

/// Load every `*.toml` in the directory, bounded by count and size. Errors are
/// returned (one string per bad file) so the caller can show a toast or add an
/// activity entry; a bad file never prevents the others from loading.
pub fn load_dir(dir: &Path) -> (Vec<TomlAdapter>, Vec<String>) {
    let mut adapters = Vec::new();
    let mut errors = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return (adapters, errors);
    };
    let mut files: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
        .collect();
    files.sort();
    for path in files.into_iter().take(MAX_FILES) {
        match fs::metadata(&path) {
            Ok(metadata) if metadata.len() as usize > MAX_FILE_BYTES => {
                errors.push(format!("{}: adapter file is too large", path.display()));
                continue;
            }
            Err(error) => {
                errors.push(format!("{}: {error}", path.display()));
                continue;
            }
            Ok(_) => {}
        }
        match fs::read_to_string(&path) {
            Ok(text) => match parse(&text) {
                Ok(adapter) => adapters.push(adapter),
                Err(error) => errors.push(format!("{}: {error}", path.display())),
            },
            Err(error) => errors.push(format!("{}: {error}", path.display())),
        }
    }
    (adapters, errors)
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID: &str = r#"
id = "my-framework"
display_name = "My Framework"
icon = "generic"
default_ports = [4321]
markers = ["my-framework"]
command_tokens = ["myfw dev"]
score = 70
[health]
path = "/healthz"
expect_status = 200
[health_lifecycle_placeholder]
"#;

    #[test]
    fn parses_a_safe_adapter() {
        let adapter = parse(VALID.replace("[health_lifecycle_placeholder]\n", "").as_str()).unwrap();
        assert_eq!(adapter.id(), "my-framework");
        assert_eq!(adapter.default_ports(), &[4321]);
        assert_eq!(adapter.health.unwrap().path, "/healthz");
    }

    #[test]
    fn rejects_full_urls_and_code_execution() {
        let url = VALID.replace("/healthz", "http://example.com/x").replace("[health_lifecycle_placeholder]\n", "");
        assert!(parse(&url).is_err());
        let evil = VALID.replace(
            "[health_lifecycle_placeholder]\n",
            "[lifecycle]\nstatus = [\"node\", \"-e\", \"process.exit(1)\"]\n",
        );
        assert!(parse(&evil).is_err());
    }

    #[test]
    fn accepts_only_fixed_lifecycle_vocabulary() {
        let text = VALID.replace(
            "[health_lifecycle_placeholder]\n",
            "[lifecycle]\nstatus = \"node-version\"\n",
        );
        let adapter = parse(&text).unwrap();
        assert_eq!(adapter.lifecycle().unwrap().status.unwrap()[0], "node");
    }
}
