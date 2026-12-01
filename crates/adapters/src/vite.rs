use devvisor_core::traits::FrameworkAdapter;
use devvisor_core::types::{HealthSpec, ProcessInfo, ProjectInfo};

use crate::helpers::{any_dependency, cmd_has, has_dependency};

pub struct ViteAdapter;

impl FrameworkAdapter for ViteAdapter {
    fn id(&self) -> &'static str { "vite" }
    fn display_name(&self) -> &'static str { "Vite" }
    fn icon(&self) -> &'static str { "vite" }
    fn default_ports(&self) -> &[u16] { &[5173, 5174, 4173] }

    fn match_score(&self, process: &ProcessInfo, project: &ProjectInfo) -> u8 {
        // Nuxt, Astro and SvelteKit all use Vite internally. Their own adapters
        // score much higher on dependency; lower ours so the tree stays honest.
        if any_dependency(project, &["nuxt", "astro", "@sveltejs/kit", "next"]) {
            return 40;
        }
        if has_dependency(project, "vite") {
            80
        } else if cmd_has(process, "vite") {
            75
        } else {
            0
        }
    }

    fn health(&self, _url: &str) -> Option<HealthSpec> {
        Some(HealthSpec { path: "/".into(), expect_status: 200 })
    }
}
