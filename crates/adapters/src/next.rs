use devvisor_core::traits::FrameworkAdapter;
use devvisor_core::types::{HealthSpec, ProcessInfo, ProjectInfo};

use crate::helpers::{cmd_has, has_dependency};

pub struct NextAdapter;

impl FrameworkAdapter for NextAdapter {
    fn id(&self) -> &'static str { "nextjs" }
    fn display_name(&self) -> &'static str { "Next.js" }
    fn icon(&self) -> &'static str { "nextjs" }
    fn default_ports(&self) -> &[u16] { &[3000, 3001, 3002, 3003, 3004, 3005] }

    fn match_score(&self, process: &ProcessInfo, project: &ProjectInfo) -> u8 {
        if has_dependency(project, "next") {
            95
        } else if cmd_has(process, "next dev") || cmd_has(process, "next-server") || cmd_has(process, "next start") {
            88
        } else {
            0
        }
    }

    fn health(&self, _url: &str) -> Option<HealthSpec> {
        Some(HealthSpec { path: "/".into(), expect_status: 200 })
    }
}
