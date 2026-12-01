//! One-shot scanner probe: `cargo run -p devvisor-app --example scan`.
//! Prints the exact inventory the Tauri commands return.

use std::sync::{Arc, RwLock};

use devvisor_core::registry::Registry;
use devvisor_core::scanner::Scanner;
use devvisor_core::settings::Settings;
use devvisor_core::traits::{FrameworkAdapter, Integration, Platform};

// One platform per target OS, aliased so the rest of the probe is OS-agnostic.
#[cfg(target_os = "macos")]
use devvisor_platform_macos::MacosPlatform as PlatformImpl;
#[cfg(target_os = "linux")]
use devvisor_platform_linux::LinuxPlatform as PlatformImpl;
#[cfg(target_os = "windows")]
use devvisor_platform_windows::WindowsPlatform as PlatformImpl;

fn main() {
    let platform = Arc::new(PlatformImpl);
    let mut adapters: Registry<dyn FrameworkAdapter> = Registry::new();
    devvisor_adapters::register_all(&mut adapters);
    let mut integrations: Registry<dyn Integration> = Registry::new();
    let docker = devvisor_docker::ContainerEngineIntegration::docker(platform.docker_endpoint());
    let podman = devvisor_docker::ContainerEngineIntegration::podman();
    let docker_endpoint = docker.endpoint().to_string();
    integrations.register(docker);
    if podman.endpoint() != docker_endpoint {
        integrations.register(podman);
    }

    let scanner = Scanner::new(
        platform,
        Arc::new(adapters),
        Arc::new(integrations),
        Arc::new(RwLock::new(Settings::default())),
    );
    println!("{}", serde_json::to_string_pretty(&scanner.scan()).unwrap());
}

