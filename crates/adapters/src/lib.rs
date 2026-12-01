//! Scored framework adapters. Specificity order: project dependency >
//! framework-specific command line > generic runtime.

pub mod angular;
pub mod astro;
pub mod django;
pub mod fastapi;
pub mod generic;
pub mod helpers;
pub mod next;
pub mod nuxt;
pub mod sveltekit;
pub mod toml_loader;
pub mod vite;

use devvisor_core::registry::Registry;
use devvisor_core::traits::FrameworkAdapter;

pub fn register_all(registry: &mut Registry<dyn FrameworkAdapter>) {
    // The most specific frameworks first; `best_match` uses score, but the
    // registration order breaks ties deterministically.
    registry.register(nuxt::NuxtAdapter);
    registry.register(astro::AstroAdapter);
    registry.register(sveltekit::SvelteKitAdapter);
    registry.register(next::NextAdapter);
    registry.register(angular::AngularAdapter);
    registry.register(fastapi::FastApiAdapter);
    registry.register(django::DjangoAdapter);
    registry.register(vite::ViteAdapter);
    registry.register(generic::GenericAdapter);
}

/// Register built-ins first, then any safe data-only adapters found in
/// app-data. Errors are reported to the caller so startup can show a toast or
/// an activity entry instead of failing. Ties keep built-in priority because
/// registration order is the documented tie-break.
pub fn register_with_user_adapters(
    registry: &mut Registry<dyn FrameworkAdapter>,
    adapter_dir: Option<&std::path::Path>,
) -> Vec<String> {
    register_all(registry);
    let Some(dir) = adapter_dir else { return Vec::new() };
    let (adapters, errors) = toml_loader::load_dir(dir);
    for adapter in adapters {
        registry.register(adapter);
    }
    errors
}

#[cfg(test)]
mod tests {
    use super::*;
    use devvisor_core::scanner::detect_project;
    use devvisor_core::types::ProcessInfo;
    use std::path::{Path, PathBuf};
    use std::time::SystemTime;

    fn fixtures(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures").join(name)
    }

    fn process(cmdline: &[&str], fixture: &str) -> ProcessInfo {
        ProcessInfo {
            pid: 4242,
            ppid: 100,
            pgid: 100,
            cmdline: cmdline.iter().map(|s| s.to_string()).collect(),
            cwd: fixtures(fixture),
            started: SystemTime::now(),
            cpu_pct: 1.0,
            mem_bytes: 1024,
            user: "dev".into(),
        }
    }

    fn best(cmdline: &[&str], fixture: &str) -> String {
        let mut registry = Registry::new();
        register_all(&mut registry);
        let process = process(cmdline, fixture);
        let project = detect_project(&process.cwd);
        registry
            .best_match(&process, &project)
            .map(|adapter| adapter.id().to_string())
            .unwrap_or_else(|| "none".into())
    }

    #[test]
    fn astro_beats_vite() {
        assert_eq!(best(&["node", "astro", "dev"], "astro-app"), "astro");
    }

    #[test]
    fn nuxt_beats_vite() {
        assert_eq!(best(&["node", "nuxi", "dev"], "nuxt-app"), "nuxt");
    }

    #[test]
    fn sveltekit_beats_vite() {
        assert_eq!(best(&["node", "vite", "--host"], "sveltekit-app"), "sveltekit");
    }

    #[test]
    fn next_server_is_next() {
        assert_eq!(best(&["node", "next-server", "(v14.2.0)"], "next-app"), "nextjs");
    }

    #[test]
    fn plain_vite_is_vite() {
        assert_eq!(best(&["node", "vite", "--host"], "vite-app"), "vite");
    }

    #[test]
    fn django_and_fastapi() {
        assert_eq!(best(&["python", "manage.py", "runserver"], "django-app"), "django");
        assert_eq!(best(&["python", "-m", "uvicorn", "main:app"], "fastapi-app"), "fastapi");
    }

    #[test]
    fn unknown_runtime_is_generic() {
        assert_eq!(best(&["node", "server.js"], "vite-app"), "vite");
        assert_eq!(best(&["python", "script.py"], "empty-app"), "generic");
    }
}
