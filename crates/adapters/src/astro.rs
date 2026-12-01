use devvisor_core::traits::FrameworkAdapter;
use devvisor_core::types::{HealthSpec, LifecycleSpec, ProcessInfo, ProjectInfo, StopPolicy};

use crate::helpers::{cmd_has, has_dependency};

pub struct AstroAdapter;

impl FrameworkAdapter for AstroAdapter {
    fn id(&self) -> &'static str { "astro" }
    fn display_name(&self) -> &'static str { "Astro" }
    fn icon(&self) -> &'static str { "astro" }
    fn default_ports(&self) -> &[u16] { &[4321, 4322] }

    fn match_score(&self, process: &ProcessInfo, project: &ProjectInfo) -> u8 {
        if has_dependency(project, "astro") {
            97
        } else if cmd_has(process, "astro dev") || cmd_has(process, "astro") {
            90
        } else {
            0
        }
    }

    fn health(&self, _url: &str) -> Option<HealthSpec> {
        Some(HealthSpec { path: "/_astro/status".into(), expect_status: 200 })
    }

    fn lifecycle(&self) -> Option<LifecycleSpec> {
        Some(LifecycleSpec {
            status: Some(vec!["astro".into(), "dev".into(), "status".into()]),
            logs: Some(vec!["astro".into(), "dev".into(), "logs".into()]),
            stop: Some(vec!["astro".into(), "dev".into(), "stop".into()]),
            restart: None,
        })
    }

    fn stop_policy(&self) -> StopPolicy {
        StopPolicy { grace_secs: 5, kill_after_grace: true, stop_parent: true }
    }
}
