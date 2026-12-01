use devvisor_core::traits::FrameworkAdapter;
use devvisor_core::types::{ProcessInfo, ProjectInfo};

/// Last-resort adapter: a listening dev runtime with no known framework.
pub struct GenericAdapter;

impl FrameworkAdapter for GenericAdapter {
    fn id(&self) -> &'static str { "generic" }
    fn display_name(&self) -> &'static str { "Unknown dev server" }
    fn icon(&self) -> &'static str { "generic" }
    fn default_ports(&self) -> &[u16] { &[] }

    fn match_score(&self, process: &ProcessInfo, project: &ProjectInfo) -> u8 {
        // No project marker means this is a system/service listener (browser
        // helpers, daemons), not a dev server. Don't show it as a generic row.
        if project.root == std::path::Path::new("/") || project.root.as_os_str().is_empty() {
            return 0;
        }
        match process.executable() {
            "node" | "bun" | "deno" | "python" | "python3" | "ruby" | "go"
            | "php" | "java" | "pnpm" | "npm" | "yarn" => 10,
            // Compiled binaries (Go/Rust) are identified by cwd markers and
            // still match generically; system daemons are filtered by PID.
            _ => 5,
        }
    }
}
