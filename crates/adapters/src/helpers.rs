use std::collections::HashSet;
use std::path::Path;

use devvisor_core::types::{ProcessInfo, ProjectInfo};

/// Read top-level dependency names from a project. Used for scored matching;
/// no OS knowledge and no process spawning.
pub fn dependencies(project: &ProjectInfo) -> HashSet<String> {
    let mut deps = HashSet::new();
    if let Some(package_json) = read_if_exists(&project.root.join("package.json")) {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&package_json) {
            for section in ["dependencies", "devDependencies", "peerDependencies"] {
                if let Some(map) = value.get(section).and_then(|v| v.as_object()) {
                    for key in map.keys() {
                        deps.insert(key.to_ascii_lowercase());
                    }
                }
            }
        }
    }

    let mut python_text = String::new();
    for name in ["pyproject.toml", "requirements.txt", "Pipfile"] {
        if let Some(text) = read_if_exists(&project.root.join(name)) {
            python_text.push_str(&text);
            python_text.push('\n');
        }
    }
    for candidate in [
        "django", "fastapi", "flask", "uvicorn", "gunicorn", "starlette",
    ] {
        if contains_word(&python_text, candidate) {
            deps.insert(candidate.into());
        }
    }

    if let Some(cargo) = read_if_exists(&project.root.join("Cargo.toml")) {
        if contains_word(&cargo, "axum") {
            deps.insert("axum".into());
        }
    }
    deps
}

pub fn has_dependency(project: &ProjectInfo, name: &str) -> bool {
    dependencies(project).contains(&name.to_ascii_lowercase())
}

pub fn any_dependency(project: &ProjectInfo, names: &[&str]) -> bool {
    let deps = dependencies(project);
    names.iter().any(|name| deps.contains(*name))
}

pub fn cmd_has(process: &ProcessInfo, needle: &str) -> bool {
    devvisor_core::util::command_matches(process, needle)
}

fn read_if_exists(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

fn contains_word(haystack: &str, needle: &str) -> bool {
    haystack
        .to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-')
        .any(|word| word == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_dependencies_in_package_json() {
        let project = ProjectInfo {
            root: std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/next-app"),
            name: "next-app".into(),
            git_branch: None,
        };
        assert!(has_dependency(&project, "next"));
    }
}
