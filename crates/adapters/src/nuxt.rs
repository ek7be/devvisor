use devvisor_core::traits::FrameworkAdapter;
use devvisor_core::types::{HealthSpec, ProcessInfo, ProjectInfo};

use crate::helpers::{cmd_has, has_dependency};

pub struct NuxtAdapter;

impl FrameworkAdapter for NuxtAdapter {
    fn id(&self) -> &'static str { "nuxt" }
    fn display_name(&self) -> &'static str { "Nuxt" }
    fn icon(&self) -> &'static str { "nuxt" }
    fn default_ports(&self) -> &[u16] { &[3000, 3001] }

    fn match_score(&self, process: &ProcessInfo, project: &ProjectInfo) -> u8 {
        if has_dependency(project, "nuxt") {
            97
        } else if cmd_has(process, "nuxi") || cmd_has(process, "nuxt dev") || cmd_has(process, "nuxt build") {
            90
        } else {
            0
        }
    }

    fn health(&self, _url: &str) -> Option<HealthSpec> {
        Some(HealthSpec { path: "/".into(), expect_status: 200 })
    }
}
