use devvisor_core::traits::FrameworkAdapter;
use devvisor_core::types::{ProcessInfo, ProjectInfo};

use crate::helpers::{cmd_has, has_dependency};

pub struct FastApiAdapter;

impl FrameworkAdapter for FastApiAdapter {
    fn id(&self) -> &'static str { "fastapi" }
    fn display_name(&self) -> &'static str { "FastAPI / uvicorn" }
    fn icon(&self) -> &'static str { "fastapi" }
    fn default_ports(&self) -> &[u16] { &[8000, 8001] }

    fn match_score(&self, process: &ProcessInfo, project: &ProjectInfo) -> u8 {
        if cmd_has(process, "uvicorn") {
            90
        } else if has_dependency(project, "fastapi") {
            85
        } else {
            0
        }
    }
}
