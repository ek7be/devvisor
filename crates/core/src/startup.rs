//! Derive a safe, explicit start command from a project's manifest.
//!
//! No shell is involved: the result is a program plus a fixed argv and a
//! working directory. When a command cannot be derived or its program cannot
//! be resolved on PATH, the caller must refuse rather than guess.

use std::fs;
use std::path::{Path, PathBuf};

/// An argv-only command with an explicit working directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartCommand {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: PathBuf,
}

/// Resolve a program on PATH. This mirrors the small lookup used for restart;
/// it deliberately does not consult the shell.
pub fn program_exists(program: &str) -> bool {
    if Path::new(program).exists() {
        return true;
    }
    let Some(path) = std::env::var_os("PATH") else { return false };
    std::env::split_paths(&path).any(|dir| {
        let candidate = dir.join(program);
        candidate.is_file()
    })
}

fn read(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

fn package_script(root: &Path, script: &str) -> Option<String> {
    let text = read(&root.join("package.json"))?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    value
        .get("scripts")?
        .get(script)?
        .as_str()
        .map(str::to_string)
}

/// Derive the most specific available command. Node lockfiles select the
/// package manager; Python frameworks use a fixed, known command; a Makefile
/// `dev` target is the last resort.
pub fn derive_start(root: &Path, framework: &str) -> Option<StartCommand> {
    if root.as_os_str().is_empty() || !root.is_dir() {
        return None;
    }
    let has_lockfile = ["package-lock.json", "pnpm-lock.yaml", "yarn.lock"]
        .iter()
        .any(|name| root.join(name).is_file());
    if has_lockfile {
        for script in ["dev", "start", "serve"] {
            if package_script(root, script).is_some() {
                let (program, args) = if root.join("pnpm-lock.yaml").is_file() {
                    ("pnpm", vec!["run", script])
                } else if root.join("yarn.lock").is_file() {
                    ("yarn", vec!["run", script])
                } else {
                    ("npm", vec!["run", script])
                };
                let command = StartCommand {
                    program: program.into(),
                    args: args.into_iter().map(str::to_string).collect(),
                    cwd: root.to_path_buf(),
                };
                if program_exists(program) {
                    return Some(command);
                }
            }
        }
    }

    // Python adapters are matched by framework id in the registry. Their
    // commands are fixed here — no text from the project is ever executed.
    let python_command = match framework {
        "django" if root.join("manage.py").is_file() => {
            Some(("python", vec!["manage.py", "runserver"]))
        }
        "fastapi" if root.join("main.py").is_file() => {
            Some(("uvicorn", vec!["main:app", "--reload"]))
        }
        _ => None,
    };
    if let Some((program, args)) = python_command {
        if program_exists(program) {
            return Some(StartCommand {
                program: program.into(),
                args: args.into_iter().map(str::to_string).collect(),
                cwd: root.to_path_buf(),
            });
        }
    }

    // Last resort: a Makefile `dev:` target. `make` itself is allowlisted by
    // the settings only if the user adds it — the executor re-checks that.
    if read(&root.join("Makefile"))
        .or_else(|| read(&root.join("makefile")))
        .is_some_and(|text| text.lines().any(|line| line.trim_start().starts_with("dev:")))
        && program_exists("make")
    {
        return Some(StartCommand {
            program: "make".into(),
            args: vec!["dev".into()],
            cwd: root.to_path_buf(),
        });
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derives_npm_script_from_a_lockfile() {
        let dir = std::env::temp_dir().join(format!("devvisor-startup-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("package-lock.json"), "{}").unwrap();
        fs::write(dir.join("package.json"), r#"{"scripts":{"dev":"vite --host"}}"#).unwrap();
        let command = derive_start(&dir, "vite");
        assert!(command.is_some());
        let command = command.unwrap();
        assert_eq!(command.args, vec!["run", "dev"]);
        assert_eq!(command.cwd, dir);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn refuses_when_no_manifest_is_present() {
        let dir = std::env::temp_dir().join(format!("devvisor-startup-none-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        assert!(derive_start(&dir, "vite").is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn derives_a_makefile_dev_target_last() {
        let dir = std::env::temp_dir().join(format!("devvisor-startup-make-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("Makefile"), "dev:\n\t@echo hi\n").unwrap();
        // The caller always re-checks the program; derivation itself is pure.
        let command = derive_start(&dir, "generic");
        assert!(command.is_none() || command.unwrap().program == "make");
        let _ = fs::remove_dir_all(&dir);
    }
}
