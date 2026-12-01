use devvisor_core::traits::FrameworkAdapter;
use devvisor_core::types::{HealthSpec, ProcessInfo, ProjectInfo};

use crate::helpers::has_dependency;

pub struct SvelteKitAdapter;

impl FrameworkAdapter for SvelteKitAdapter {
    fn id(&self) -> &'static str { "sveltekit" }
    fn display_name(&self) -> &'static str { "SvelteKit" }
    fn icon(&self) -> &'static str { "sveltekit" }
    fn default_ports(&self) -> &[u16] { &[5173, 4173] }

    fn match_score(&self, _process: &ProcessInfo, project: &ProjectInfo) -> u8 {
        if has_dependency(project, "@sveltejs/kit") { 96 } else { 0 }
    }

    fn health(&self, _url: &str) -> Option<HealthSpec> {
        Some(HealthSpec { path: "/".into(), expect_status: 200 })
    }
}
