use devvisor_core::traits::FrameworkAdapter;
use devvisor_core::types::{ProcessInfo, ProjectInfo};

use crate::helpers::{cmd_has, has_dependency};

pub struct DjangoAdapter;

impl FrameworkAdapter for DjangoAdapter {
    fn id(&self) -> &'static str { "django" }
    fn display_name(&self) -> &'static str { "Django" }
    fn icon(&self) -> &'static str { "django" }
    fn default_ports(&self) -> &[u16] { &[8000, 8001] }

    fn match_score(&self, process: &ProcessInfo, project: &ProjectInfo) -> u8 {
        if cmd_has(process, "manage.py runserver") || cmd_has(process, "django-admin") {
            92
        } else if has_dependency(project, "django") {
            85
        } else {
            0
        }
    }
}
