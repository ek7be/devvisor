use devvisor_core::traits::FrameworkAdapter;
use devvisor_core::types::{HealthSpec, ProcessInfo, ProjectInfo};

use crate::helpers::{cmd_has, has_dependency};

pub struct AngularAdapter;

impl FrameworkAdapter for AngularAdapter {
    fn id(&self) -> &'static str { "angular" }
    fn display_name(&self) -> &'static str { "Angular CLI" }
    fn icon(&self) -> &'static str { "angular" }
    fn default_ports(&self) -> &[u16] { &[4200, 4201] }

    fn match_score(&self, process: &ProcessInfo, project: &ProjectInfo) -> u8 {
        if has_dependency(project, "@angular/cli") {
            95
        } else if cmd_has(process, "ng serve") {
            88
        } else {
            0
        }
    }

    fn health(&self, _url: &str) -> Option<HealthSpec> {
        Some(HealthSpec { path: "/".into(), expect_status: 200 })
    }
}
