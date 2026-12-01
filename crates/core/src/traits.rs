use std::path::PathBuf;

use crate::error::Result;
use crate::types::{
    ActionResult, ActionSpec, CleanupOptions, CleanupPlan, Connection, DiskUsage, ExecContext,
    HealthSpec, Inventory, Item, LifecycleSpec, ProcessInfo, ProjectInfo, Socket, StopPolicy,
    SystemMetrics, VolumeInfo,
};

/// One implementation per operating system. The **only** place allowed to know
/// about `lsof`, `ps`, `netstat`, PowerShell, `/proc` or socket paths.
pub trait Platform: Send + Sync {
    fn id(&self) -> &'static str;
    fn listen_sockets(&self) -> Result<Vec<Socket>>;
    /// Established TCP connections with their remote endpoints. Used to link a
    /// host dev server to containers publishing the same host port. The
    /// default keeps platforms that have not implemented this (Linux/Windows)
    /// unchanged.
    fn outbound_connections(&self) -> Result<Vec<Connection>> {
        Ok(Vec::new())
    }
    fn process(&self, pid: u32) -> Result<ProcessInfo>;
    fn descendants(&self, pid: u32) -> Vec<u32>;
    fn terminate_tree(&self, pid: u32, policy: &StopPolicy) -> Result<()>;
    /// Filesystem socket or named pipe for the Docker Engine. TCP hosts are
    /// resolved from `DOCKER_HOST` by the Docker integration itself.
    fn docker_endpoint(&self) -> Option<PathBuf>;

    /// Lowest PID we are willing to signal. Unix reserves the low range for
    /// system processes; Windows allocates differently and must override this
    /// or legitimate dev servers would be rejected.
    fn min_pid(&self) -> u32 {
        1000
    }

    /// Machine-wide RAM and primary-volume storage. The default keeps
    /// platforms that have not implemented this (Linux/Windows) unchanged.
    fn system_metrics(&self) -> Result<SystemMetrics> {
        Ok(SystemMetrics::default())
    }
}

/// One implementation per framework. No OS knowledge: only normalized values.
pub trait FrameworkAdapter: Send + Sync {
    fn id(&self) -> &'static str;
    fn display_name(&self) -> &'static str;
    fn icon(&self) -> &'static str;
    /// Ports are hints only, never identity.
    fn default_ports(&self) -> &[u16];
    fn match_score(&self, process: &ProcessInfo, project: &ProjectInfo) -> u8;

    fn health(&self, _url: &str) -> Option<HealthSpec> {
        None
    }
    fn lifecycle(&self) -> Option<LifecycleSpec> {
        None
    }
    fn stop_policy(&self) -> StopPolicy {
        StopPolicy::default()
    }
}

/// One implementation per feature module. No framework knowledge.
pub trait Integration: Send + Sync {
    fn id(&self) -> &'static str;
    /// Cheap availability check performed before calling `inventory`.
    fn available(&self) -> bool {
        true
    }
    /// Human-readable reason when `available()` is false.
    fn status_message(&self) -> Option<String> {
        None
    }
    fn inventory(&self) -> Result<Vec<Item>>;
    fn actions(&self, item: &Item) -> Vec<ActionSpec>;
    fn execute(&self, item: &Item, action: &str, ctx: &ExecContext) -> Result<ActionResult>;

    /// Optional disk summary for modules that report one (Docker does).
    fn disk_usage(&self) -> Result<DiskUsage> {
        Ok(DiskUsage::default())
    }

    /// On-demand estimate of what a cleanup would remove. Unlike `disk_usage`
    /// this may hit several endpoints, so the UI calls it explicitly and the
    /// 2-second poller never does.
    fn cleanup_plan(&self, _options: &CleanupOptions) -> Result<CleanupPlan> {
        Ok(CleanupPlan::default())
    }

    /// Read-only volume inventory for the pre-prune manifest. Integrations
    /// without volumes keep the empty default.
    fn inspect_volumes(&self) -> Result<Vec<VolumeInfo>> {
        Ok(Vec::new())
    }
}

/// Implemented by the app to let integrations report state changes.
pub trait InventorySink: Send + Sync {
    fn on_inventory(&self, inventory: &Inventory);
}
