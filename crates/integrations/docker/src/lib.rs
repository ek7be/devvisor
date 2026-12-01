//! Container-engine Integration implemented against the Docker-compatible
//! Engine API directly. Both Docker and Podman use the same HTTP client; the
//! `Engine` value selects endpoint discovery, ids, icons and wording.

pub mod engine;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use devvisor_core::error::{Error, Result};
use devvisor_core::traits::Integration;
use devvisor_core::types::{
    ActionResult, ActionSpec, CleanupCategory, CleanupOptions, CleanupPlan, DiskUsage, ExecContext,
    Item, ItemField, ItemRelations, StackSignals, VolumeInfo,
};
use devvisor_core::util::{container_is_active, format_bytes, titleize};

use engine::{query_escape, request, Engine};

/// Append a query string to a path, when there is one.
fn with_query(path: &str, query: &str) -> String {
    if query.is_empty() {
        path.to_string()
    } else {
        format!("{path}?{query}")
    }
}

/// Build an encoded Engine `filters=` fragment. Prune endpoints take filters
/// as a JSON object in a single query value.
fn filters_query(until: Option<&str>, dangling: Option<&str>) -> String {
    let mut filters = serde_json::Map::new();
    if let Some(until) = until.filter(|value| !value.is_empty()) {
        filters.insert("until".into(), serde_json::json!([until]));
    }
    if let Some(dangling) = dangling {
        filters.insert("dangling".into(), serde_json::json!([dangling]));
    }
    if filters.is_empty() {
        String::new()
    } else {
        format!("filters={}", query_escape(&serde_json::Value::Object(filters).to_string()))
    }
}

/// `/build/prune` takes its size budget as a sibling query parameter.
fn build_cache_query(options: &CleanupOptions) -> String {
    let mut parts = Vec::new();
    if let Some(keep) = options.keep_storage.as_deref().filter(|value| !value.is_empty()) {
        parts.push(format!("keep-storage={}", query_escape(keep)));
    }
    let filters = filters_query(options.until.as_deref(), None);
    if !filters.is_empty() {
        parts.push(filters);
    }
    parts.join("&")
}

fn parse_duration(text: &str) -> Option<i64> {
    let text = text.trim();
    let split = text.find(|ch: char| !ch.is_ascii_digit()).unwrap_or(text.len());
    let (amount, unit) = text.split_at(split);
    let value: i64 = amount.parse().ok()?;
    let seconds = match unit.trim() {
        "h" | "hour" | "hours" => 3_600,
        "d" | "day" | "days" => 86_400,
        "w" | "week" | "weeks" => 604_800,
        _ => return None,
    };
    Some(value * seconds)
}

/// Treat unknown timestamps as old enough, so objects with missing metadata
/// are not silently kept out of the estimate.
fn is_older_than(created_secs: i64, until: Option<&str>) -> bool {
    let Some(until) = until else { return true };
    let Some(window) = parse_duration(until) else { return true };
    if created_secs <= 0 {
        return true;
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or(created_secs + window + 1);
    now.saturating_sub(created_secs) >= window
}

/// Parse sizes such as `2gb`, `500m` or `1.5gib` into bytes. Docker's unit
/// parser is decimal for `kb`/`mb`/`gb` and binary for the `ib` spellings, so
/// the budget we subtract matches the one the Engine applies.
fn parse_size(text: &str) -> Option<u64> {
    let text = text.trim().to_ascii_lowercase();
    let split = text.find(|ch: char| ch.is_alphabetic()).unwrap_or(text.len());
    let (amount, unit) = text.split_at(split);
    let value: f64 = amount.parse().ok()?;
    let multiplier: u64 = match unit.trim() {
        "" | "b" => 1,
        "k" | "kb" => 1_000,
        "kib" => 1_024,
        "m" | "mb" => 1_000_u64.pow(2),
        "mib" => 1_024_u64.pow(2),
        "g" | "gb" => 1_000_u64.pow(3),
        "gib" => 1_024_u64.pow(3),
        "t" | "tb" => 1_000_u64.pow(4),
        "tib" => 1_024_u64.pow(4),
        _ => return None,
    };
    Some((value * multiplier as f64) as u64)
}

fn age_note(options: &CleanupOptions) -> String {
    match options.until.as_deref() {
        Some(until) => format!("only created before the last {until}"),
        None => "any age".into(),
    }
}

fn as_array<'a>(value: Option<&'a serde_json::Value>) -> &'a [serde_json::Value] {
    value
        .and_then(|value| value.as_array())
        .map(|items| items.as_slice())
        .unwrap_or(&[])
}

fn image_is_dangling(image: &serde_json::Value) -> bool {
    image
        .get("RepoTags")
        .and_then(|value| value.as_array())
        .map(|tags| {
            tags.is_empty()
                || tags.iter().all(|tag| tag.as_str().map_or(true, |text| text.starts_with("<none>:")))
        })
        .unwrap_or(true)
}

fn image_is_unused(image: &serde_json::Value, options: &CleanupOptions) -> bool {
    if image.get("Containers").and_then(|value| value.as_u64()).unwrap_or(1) != 0 {
        return false;
    }
    if !options.all_images && !image_is_dangling(image) {
        return false;
    }
    let created = image.get("Created").and_then(|value| value.as_i64()).unwrap_or(0);
    is_older_than(created, options.until.as_deref())
}

fn container_is_prunable(container: &serde_json::Value, options: &CleanupOptions) -> bool {
    let state = container.get("State").and_then(|value| value.as_str()).unwrap_or("");
    if !matches!(state, "exited" | "dead" | "created") {
        return false;
    }
    let created = container.get("Created").and_then(|value| value.as_i64()).unwrap_or(0);
    is_older_than(created, options.until.as_deref())
}

/// Parse the RFC-3339 `CreatedAt` string without pulling in a date crate.
/// Only the whole-second part matters for the manifest; an unparseable value
/// becomes 0 rather than failing the whole listing.
fn parse_created_at(text: &str) -> u64 {
    if text.len() < 19 || !text.is_ascii() {
        return 0;
    }
    let number = |range: std::ops::Range<usize>| text[range].parse::<i64>().unwrap_or(0);
    let year = number(0..4);
    let month = number(5..7).max(1).min(12) as u32;
    let day = number(8..10).max(1).min(31) as u32;
    let adjusted_year = year - if month <= 2 { 1 } else { 0 };
    let era = if adjusted_year >= 0 { adjusted_year } else { adjusted_year - 399 } / 400;
    let year_of_era = adjusted_year - era * 400;
    let shifted_month = month as i64 + if month > 2 { -3 } else { 9 };
    let day_of_year = (153 * shifted_month + 2) / 5 + day as i64 - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146097 + day_of_era - 719468;
    let seconds = days * 86_400 + number(11..13) * 3600 + number(14..16) * 60 + number(17..19);
    seconds.max(0) as u64
}

fn volume_size(volume: &serde_json::Value) -> u64 {
    volume
        .get("UsageData")
        .and_then(|usage| usage.get("Size"))
        .and_then(|value| value.as_u64())
        .unwrap_or(0)
}

/// Pure parsing of `/volumes` with optional `/system/df` size enrichment.
fn parse_volumes(value: &serde_json::Value, df: Option<&serde_json::Value>) -> Vec<VolumeInfo> {
    let mut volumes: Vec<VolumeInfo> = value
        .get("Volumes")
        .and_then(serde_json::Value::as_array)
        .map(|items| items.as_slice())
        .unwrap_or_default()
        .iter()
        .map(|volume| VolumeInfo {
            name: volume
                .get("Name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_string(),
            driver: volume
                .get("Driver")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_string(),
            mountpoint: volume
                .get("Mountpoint")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_string(),
            created_at: volume
                .get("CreatedAt")
                .and_then(serde_json::Value::as_str)
                .map(parse_created_at)
                .unwrap_or(0),
            used_by: volume
                .get("UsedBy")
                .and_then(serde_json::Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(serde_json::Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default(),
            size_bytes: volume_size(volume),
        })
        .collect();
    if let Some(df) = df {
        let sizes: std::collections::HashMap<&str, u64> = df
            .get("Volumes")
            .and_then(serde_json::Value::as_array)
            .map(|items| items.as_slice())
            .unwrap_or_default()
            .iter()
            .filter_map(|entry| {
                let name = entry.get("Name")?.as_str()?;
                Some((name, volume_size(entry)))
            })
            .collect();
        for volume in &mut volumes {
            if let Some(size) = sizes.get(volume.name.as_str()) {
                volume.size_bytes = *size;
            }
        }
    }
    volumes.sort_by(|left, right| {
        right
            .size_bytes
            .cmp(&left.size_bytes)
            .then_with(|| left.name.cmp(&right.name))
    });
    volumes
}

fn volume_is_unused(volume: &serde_json::Value) -> bool {
    volume
        .get("UsageData")
        .and_then(|usage| usage.get("RefCount"))
        .and_then(|value| value.as_u64())
        .unwrap_or(0)
        == 0
}

/// Without the `all=true` filter, `/volumes/prune` only removes anonymous
/// volumes. Those have a 64-character hex name; named volumes are left alone.
fn volume_is_anonymous(volume: &serde_json::Value) -> bool {
    let name = volume.get("Name").and_then(|value| value.as_str()).unwrap_or("");
    name.len() == 64 && name.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn network_is_unused(network: &serde_json::Value) -> bool {
    let name = network.get("Name").and_then(|value| value.as_str()).unwrap_or("");
    if matches!(name, "bridge" | "host" | "none") {
        return false;
    }
    network
        .get("Containers")
        .and_then(|value| value.as_object())
        .map(|containers| containers.is_empty())
        .unwrap_or(false)
}

pub struct ContainerEngineIntegration {
    engine: Engine,
    endpoint: String,
    /// Shared with app settings: Podman's native libpod pods are opt-in and
    /// only used after a successful probe of the versioned libpod endpoint.
    native_pods: Arc<AtomicBool>,
}

impl ContainerEngineIntegration {
    /// Build an integration for either engine. A failed lookup keeps a
    /// conventional socket path so the integration can simply report itself
    /// unavailable instead of failing to start the app.
    pub fn new(engine: Engine, fallback: Option<PathBuf>) -> Self {
        Self::new_with_native(engine, fallback, Arc::new(AtomicBool::new(false)))
    }

    pub fn new_with_native(
        engine: Engine,
        fallback: Option<PathBuf>,
        native_pods: Arc<AtomicBool>,
    ) -> Self {
        let endpoint = engine::resolve_endpoint_for(engine, fallback.as_deref()).unwrap_or_else(|_| {
            match engine {
                Engine::Docker => "unix:///var/run/docker.sock".into(),
                Engine::Podman => "unix:///run/podman/podman.sock".into(),
            }
        });
        Self { engine, endpoint, native_pods }
    }

    pub fn docker(fallback: Option<PathBuf>) -> Self {
        Self::new(Engine::Docker, fallback)
    }

    pub fn podman() -> Self {
        Self::new(Engine::Podman, None)
    }

    pub fn podman_native(native_pods: Arc<AtomicBool>) -> Self {
        Self::new_with_native(Engine::Podman, None, native_pods)
    }

    fn native_pods_enabled(&self) -> bool {
        self.engine == Engine::Podman && self.native_pods.load(Ordering::Relaxed)
    }

    /// Probe once per inventory call: a failed or unavailable libpod endpoint
    /// silently falls back to the Docker-compatible path.
    fn libpod_available(&self) -> bool {
        self.native_pods_enabled()
            && matches!(
                request("GET", &engine::libpod_path("/pods/json"), &self.endpoint, None),
                Ok((200, _))
            )
    }

    /// Used by the app to avoid registering two integrations for one socket
    /// (common when `DOCKER_HOST` points at Podman's Docker-compatible one).
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    fn ping(&self) -> bool {
        matches!(request("GET", "/_ping", &self.endpoint, None), Ok((200, _)))
    }

    fn get_json(&self, path: &str) -> Result<serde_json::Value> {
        let (status, body) = request("GET", path, &self.endpoint, None)?;
        if status != 200 {
            return Err(Error::DockerUnavailable(format!(
                "{} returned {status} for {path}",
                self.engine.display_name()
            )));
        }
        Ok(serde_json::from_str(&body)?)
    }

    /// Read-only volume inventory. `/system/df` supplies the sizes when the
    /// Engine includes `UsageData`; Podman's compatibility endpoint omits it on
    /// some versions, in which case sizes stay 0 and the UI says so.
    pub fn inspect_volumes(&self) -> Vec<VolumeInfo> {
        let Ok(value) = self.get_json("/volumes") else {
            return Vec::new();
        };
        let df = self.get_json("/system/df").ok();
        parse_volumes(&value, df.as_ref())
    }

    fn post(&self, path: &str) -> Result<serde_json::Value> {
        let (status, body) = request("POST", path, &self.endpoint, Some(""))?;
        if status < 200 || status >= 300 {
            return Err(Error::DockerUnavailable(format!(
                "{} returned {status} for {path}",
                self.engine.display_name()
            )));
        }
        if body.trim().is_empty() {
            return Ok(serde_json::Value::Null);
        }
        Ok(serde_json::from_str(&body)?)
    }

    /// Prune and return the Engine's reclaimed-byte estimate. A single failed
    /// category must not abort the rest of a cleanup.
    fn prune_post(&self, path: &str) -> u64 {
        self.post(path)
            .ok()
            .and_then(|value| value.get("SpaceReclaimed").and_then(|v| v.as_u64()))
            .unwrap_or(0)
    }

    /// Prune one category and add its estimate to the running total.
    fn prune_into(&self, path: &str, reclaimed: &mut u64) -> u64 {
        let bytes = self.prune_post(path);
        *reclaimed += bytes;
        bytes
    }

    /// On-demand estimate. Unlike `disk_usage`, this reads list endpoints to
    /// tell "unused" from "in use"; the poller never calls it.
    fn build_cleanup_plan(&self, options: &CleanupOptions) -> CleanupPlan {
        // Category ids and sources are engine-qualified so a machine running
        // both Docker and Podman can merge their plans without key collisions.
        let engine = self.engine.id();
        let display = self.engine.display_name();
        let mut plan = CleanupPlan {
            options: options.clone(),
            ..CleanupPlan::default()
        };
        let mut unavailable = Vec::new();

        let containers = self.get_json("/containers/json?all=1&size=1").ok();
        if containers.is_none() {
            unavailable.push("containers");
        }
        let mut container_count = 0usize;
        let mut container_bytes = 0u64;
        for container in as_array(containers.as_ref()) {
            if !container_is_prunable(container, options) {
                continue;
            }
            container_count += 1;
            container_bytes += container.get("SizeRw").and_then(|v| v.as_u64()).unwrap_or(0);
        }

        let images = self.get_json("/images/json?all=1").ok();
        if images.is_none() {
            unavailable.push("images");
        }
        let mut image_count = 0usize;
        let mut image_bytes = 0u64;
        for image in as_array(images.as_ref()) {
            if !image_is_unused(image, options) {
                continue;
            }
            image_count += 1;
            image_bytes += image.get("Size").and_then(|v| v.as_u64()).unwrap_or(0);
        }

        let networks = self.get_json("/networks").ok();
        if networks.is_none() {
            unavailable.push("networks");
        }
        let network_count = as_array(networks.as_ref())
            .iter()
            .filter(|network| network_is_unused(network))
            .count();

        let volumes = self.get_json("/volumes").ok();
        if volumes.is_none() {
            unavailable.push("volumes");
        }
        let volume_rows = volumes
            .as_ref()
            .and_then(|value| value.get("Volumes"))
            .and_then(|value| value.as_array())
            .map(|items| items.as_slice())
            .unwrap_or(&[]);
        let mut volume_count = 0usize;
        let mut volume_bytes = 0u64;
        for volume in volume_rows {
            if !volume_is_unused(volume) || !volume_is_anonymous(volume) {
                continue;
            }
            volume_count += 1;
            volume_bytes += volume_size(volume);
        }

        let df = self.get_json("/system/df").ok();
        if df.is_none() {
            unavailable.push("build cache");
        }
        plan.available = df.is_some() || containers.is_some() || images.is_some();
        if !unavailable.is_empty() {
            plan.message = Some(format!("No data for: {}", unavailable.join(", ")));
        }

        let mut cache_count = 0usize;
        let mut cache_bytes = 0u64;
        let mut cache_reclaimable = 0u64;
        for entry in df
            .as_ref()
            .and_then(|value| value.get("BuildCache"))
            .and_then(|value| value.as_array())
            .map(|items| items.as_slice())
            .unwrap_or(&[])
        {
            let size = entry.get("Size").and_then(|v| v.as_u64()).unwrap_or(0);
            let reclaimable = entry.get("ReclaimableSize").and_then(|v| v.as_u64()).unwrap_or(size);
            let count = entry
                .get("ReclaimableCount")
                .and_then(|v| v.as_u64())
                .or_else(|| {
                    let total = entry.get("TotalCount").and_then(|v| v.as_u64()).unwrap_or(0);
                    let active = entry.get("ActiveCount").and_then(|v| v.as_u64()).unwrap_or(0);
                    total.checked_sub(active)
                })
                .unwrap_or(0);
            cache_count += count as usize;
            cache_bytes += size;
            cache_reclaimable += reclaimable;
        }
        if let Some(keep) = options.keep_storage.as_deref().and_then(parse_size) {
            cache_reclaimable = cache_reclaimable.saturating_sub(keep);
        }

        let image_action = if options.all_images { "prune-images-unused" } else { "prune-images-dangling" };
        let image_label = if options.all_images { "Unused images" } else { "Dangling images" };
        plan.categories = vec![
            CleanupCategory {
                id: format!("{engine}:containers"),
                label: "Stopped containers".into(),
                action_id: "prune-containers".into(),
                confirm_message: Some("Remove stopped, dead and created containers? Running containers are never touched.".into()),
                count: container_count,
                bytes: container_bytes,
                reclaimable_bytes: container_bytes,
                destructive: false,
                detail: Some(format!("{} containers not running · writable-layer estimate · {}", container_count, age_note(options))),
                path: None,
                source: engine.into(),
                risk: "safe".into(),
                reason: Some("Only containers that are not running are considered; the Engine performs the removal.".into()),
            },
            CleanupCategory {
                id: format!("{engine}:images"),
                label: image_label.into(),
                action_id: image_action.into(),
                confirm_message: Some(if options.all_images {
                    "Remove all images with no container attached, including tagged ones?".into()
                } else {
                    "Remove dangling (untagged and unused) images?".into()
                }),
                count: image_count,
                bytes: image_bytes,
                reclaimable_bytes: image_bytes,
                destructive: false,
                detail: Some(format!("{} unreferenced images · shared layers may be reported more than once · {}", image_count, age_note(options))),
                path: None,
                source: engine.into(),
                risk: "safe".into(),
                reason: Some("Only images with no attached container are removed; shared layers may make sizes look larger than they are.".into()),
            },
            CleanupCategory {
                id: format!("{engine}:networks"),
                label: "Unused networks".into(),
                action_id: "prune-networks".into(),
                confirm_message: Some("Remove networks no container is connected to?".into()),
                count: network_count,
                bytes: 0,
                reclaimable_bytes: 0,
                destructive: false,
                detail: Some(format!("{} networks with no attached containers", network_count)),
                path: None,
                source: engine.into(),
                risk: "safe".into(),
                reason: Some("Networks still used by a container are never removed.".into()),
            },
            CleanupCategory {
                id: format!("{engine}:build-cache"),
                label: "Build cache".into(),
                action_id: "prune-build-cache".into(),
                confirm_message: Some(format!("Remove reclaimable {display} build cache? The next build may be slower.")),
                count: cache_count,
                bytes: cache_bytes,
                reclaimable_bytes: cache_reclaimable,
                destructive: false,
                detail: Some(match options.keep_storage.as_deref() {
                    Some(keep) => format!("{} reclaimable entries · keeping up to {keep}", cache_count),
                    None => format!("{} reclaimable cache entries · {}", cache_count, age_note(options)),
                }),
                path: None,
                source: engine.into(),
                risk: "safe".into(),
                reason: Some("The next build may need to redo work that was pruned.".into()),
            },
            CleanupCategory {
                id: format!("{engine}:volumes"),
                label: "Unused volumes".into(),
                action_id: "prune-volumes".into(),
                confirm_message: Some(format!("DANGER: also remove unused anonymous {display} volumes (and the data inside them). Named volumes are not touched. Continue only if you are certain.")),
                count: volume_count,
                bytes: volume_bytes,
                reclaimable_bytes: volume_bytes,
                destructive: true,
                detail: Some(format!("{} anonymous volumes with no references — data is NOT recoverable", volume_count)),
                path: None,
                source: engine.into(),
                risk: "high".into(),
                reason: Some("Anonymous volumes can hold database data; named volumes are left alone.".into()),
            },
        ];

        plan.total_reclaimable_bytes = plan
            .categories
            .iter()
            .filter(|category| !category.destructive)
            .map(|category| category.reclaimable_bytes)
            .sum();
        plan.total_including_volumes_bytes = plan.total_reclaimable_bytes
            + plan
                .categories
                .iter()
                .filter(|category| category.destructive)
                .map(|category| category.reclaimable_bytes)
                .sum::<u64>();
        plan
    }
}

/// Pick a presentational icon key from a Docker image reference. Registries,
/// organisation prefixes, tags and digests are stripped before matching;
/// unknown images keep the generic Docker icon. This only changes `Item.icon`
/// — `source`, `kind` and `id` stay Docker-owned so actions still route.
fn icon_for_image(image: &str) -> Option<&'static str> {
    let reference = image
        .split('@')
        .next()
        .unwrap_or(image)
        .rsplit('/')
        .next()
        .unwrap_or(image)
        .split(':')
        .next()
        .unwrap_or(image)
        .to_ascii_lowercase();

    Some(match reference.as_str() {
        "postgres" => "postgres",
        "mysql" => "mysql",
        "mariadb" => "mariadb",
        "mongo" | "mongodb" => "mongo",
        "redis" | "valkey" => "redis",
        "nginx" => "nginx",
        "httpd" | "apache" => "apache",
        "elasticsearch" => "elasticsearch",
        "opensearch" => "opensearch",
        "rabbitmq" => "rabbitmq",
        "sqlite" => "sqlite",
        "minio" => "minio",
        "adminer" => "adminer",
        _ => return None,
    })
}

/// Fall back to the container name for custom images named after the service
/// they run (for example `standalone-postgres` on `my-registry/custom:1`).
/// `fallback` is the engine's own brand mark when nothing else matches.
fn icon_for_service(image: &str, name: &str, fallback: &'static str) -> &'static str {
    if let Some(icon) = icon_for_image(image) {
        return icon;
    }
    let lowered = name.to_ascii_lowercase();
    for (needle, icon) in [
        ("postgres", "postgres"),
        ("mysql", "mysql"),
        ("mariadb", "mariadb"),
        ("mongo", "mongo"),
        ("redis", "redis"),
        ("nginx", "nginx"),
        ("apache", "apache"),
        ("elastic", "elasticsearch"),
        ("opensearch", "opensearch"),
        ("rabbit", "rabbitmq"),
        ("minio", "minio"),
    ] {
        if lowered.contains(needle) {
            return icon;
        }
    }
    fallback
}

/// Convert one `/containers/json` entry into a generic `Item`, including the
/// relationship metadata used to cluster it into a stack.
fn container_item(container: &serde_json::Value, engine: Engine) -> Item {
    let id = container.get("Id").and_then(|v| v.as_str()).unwrap_or("");
    let names = container.get("Names").and_then(|v| v.as_array());
    let name = names
        .and_then(|names| names.first())
        .and_then(|v| v.as_str())
        .map(|name| name.trim_start_matches('/').to_string())
        .unwrap_or_else(|| id[..id.len().min(12)].to_string());
    let image = container
        .get("Image")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown")
        .to_string();
    let state = container
        .get("State")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown")
        .to_string();
    let published: Vec<u16> = container
        .get("Ports")
        .and_then(|v| v.as_array())
        .map(|ports| {
            ports
                .iter()
                .filter_map(|port| port.get("PublicPort").and_then(|v| v.as_u64()))
                .filter_map(|port| u16::try_from(port).ok())
                .collect()
        })
        .unwrap_or_default();
    let ports: Vec<String> = published.iter().map(u16::to_string).collect();

    let labels = container.get("Labels").and_then(|v| v.as_object());
    let label = |key: &str| {
        labels
            .and_then(|map| map.get(key))
            .and_then(|v| v.as_str())
            .filter(|value| !value.is_empty())
    };
    // `podman-compose` writes its own label namespace; accept both so stacks
    // still form when the same project is described by either tool.
    let compose_project = label("com.docker.compose.project")
        .or_else(|| label("io.podman.compose.project"))
        .map(str::to_string);
    let compose_service = label("com.docker.compose.service")
        .or_else(|| label("io.podman.compose.service"))
        .map(str::to_string);
    let compose_dir = label("com.docker.compose.project.working_dir")
        .or_else(|| label("io.podman.compose.project.working_dir"));
    let networks: Vec<String> = container
        .get("NetworkSettings")
        .and_then(|v| v.get("Networks"))
        .and_then(|v| v.as_object())
        .map(|map| map.keys().cloned().collect())
        .unwrap_or_default();

    // Correlation signals: everything below is already present in the
    // `/containers/json` response, so no extra Engine call is needed.
    let mut signal_names = vec![name.clone()];
    if let Some(project) = &compose_project {
        signal_names.push(project.clone());
    }
    if let Some(service) = &compose_service {
        signal_names.push(service.clone());
    }
    let mut signal_paths: Vec<PathBuf> = compose_dir.map(PathBuf::from).into_iter().collect();
    let mut volume_names: Vec<String> = Vec::new();
    for mount in as_array(container.get("Mounts")) {
        match mount.get("Type").and_then(|v| v.as_str()).unwrap_or("") {
            "bind" => {
                if let Some(source) = mount.get("Source").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                    signal_paths.push(PathBuf::from(source));
                }
            }
            "volume" => {
                if let Some(volume) = mount.get("Name").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                    // Volumes are infrastructure, like networks: context for
                    // correlation, never part of a project's identity.
                    volume_names.push(volume.to_string());
                }
            }
            _ => {}
        }
    }
    let signal_networks: Vec<String> = networks
        .iter()
        .filter(|network| !matches!(network.as_str(), "bridge" | "host" | "none"))
        .cloned()
        .collect();

    let (group, group_label) = if let Some(project) = &compose_project {
        (Some(format!("compose:{project}")), Some(titleize(project)))
    } else if let Some(network) = signal_networks.first() {
        (Some(format!("net:{network}")), Some(format!("Network: {network}")))
    } else {
        (None, None)
    };
    let signals = StackSignals {
        names: signal_names,
        networks: signal_networks,
        paths: signal_paths,
        volumes: volume_names,
    };
    let relations = ItemRelations {
        group,
        group_label,
        ports: published,
        links: Vec::new(),
        dependencies: Vec::new(),
        signals,
    };

    let mut fields = vec![
        ItemField::new("ID", &id[..id.len().min(12)], "text"),
        ItemField::new("Image", &image, "text"),
        ItemField::new("Status", &state, "badge"),
    ];
    // The Engine API has no compose-up endpoint. Rather than invent a fake
    // action, expose the exact command the user can copy and run themselves.
    if let Some(dir) = compose_dir {
        let cli = if engine == Engine::Podman { "podman-compose" } else { "docker compose" };
        fields.push(ItemField::new(
            "Restore command",
            format!("{cli} --project-directory {dir} up -d"),
            "text",
        ));
    }
    if let Some(port) = ports.first() {
        fields.push(ItemField::new("Port", port, "port"));
    }
    if let Some(project) = &compose_project {
        fields.push(ItemField::new("Compose", project, "text"));
    }
    if let Some(service) = &compose_service {
        fields.push(ItemField::new("Service", service, "text"));
    }
    if !networks.is_empty() {
        fields.push(ItemField::new("Networks", networks.join(", "), "text"));
    }

    let mut actions = Vec::new();
    if compose_dir.is_some() {
        actions.push(ActionSpec::simple("copy-restore-command", "Copy restore command"));
    }
    if !ports.is_empty() {
        actions.push(ActionSpec::simple("open", "Open published port"));
    }
    // Docker's restart endpoint also starts a stopped container, so the same
    // action id covers both cases and stack-wide restart keeps working.
    // "Stop" is only offered while something is actually running: the Engine
    // answers 304 otherwise, which our POST path would surface as an error.
    if container_is_active(&state) {
        actions.push(ActionSpec::destructive(
            "restart",
            "Restart",
            &format!("Restart container '{name}'?"),
        ));
        actions.push(ActionSpec::destructive(
            "stop",
            "Stop…",
            &format!("Stop container '{name}'?"),
        ));
    } else {
        actions.push(ActionSpec::simple("restart", "Start"));
    }

    Item {
        id: format!("{}:container:{id}", engine.id()),
        source: engine.id().into(),
        kind: "container".into(),
        title: name.clone(),
        subtitle: image.clone(),
        icon: icon_for_service(&image, &name, engine.icon()).into(),
        icon_data: None,
        icon_path: None,
        status: state,
        fields,
        actions,
        relations,
        child_pids: Vec::new(),
    }
}

/// A native libpod pod. Pods are their own rows: they are not counted as
/// containers and never duplicate a container from the Engine's compat API.
fn pod_item(value: &serde_json::Value, engine: Engine) -> Item {
    let id = value.get("Id").and_then(|value| value.as_str()).unwrap_or("");
    let name = value
        .get("Name")
        .and_then(|value| value.as_str())
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| id[..id.len().min(12)].to_string());
    let status = value
        .get("Status")
        .and_then(|value| value.as_str())
        .unwrap_or("unknown")
        .to_string();
    let containers = value
        .get("Containers")
        .and_then(|value| value.as_array())
        .map(|containers| containers.len())
        .unwrap_or(0);
    let mut actions = Vec::new();
    if status == "running" {
        actions.push(ActionSpec::destructive(
            "stop",
            "Stop pod…",
            &format!("Stop pod '{name}' and all of its containers?"),
        ));
    } else {
        actions.push(ActionSpec::simple("start", "Start pod"));
    }
    actions.push(ActionSpec::destructive(
        "restart",
        "Restart pod…",
        &format!("Restart pod '{name}'?"),
    ));
    Item {
        id: format!("{}:pod:{id}", engine.id()),
        source: engine.id().into(),
        kind: "pod".into(),
        title: name,
        subtitle: format!("{containers} containers · {status}"),
        icon: engine.icon().into(),
        icon_data: None,
        icon_path: None,
        status,
        fields: vec![
            ItemField::new("ID", &id[..id.len().min(12)], "text"),
            ItemField::new("Status", value.get("Status").and_then(|v| v.as_str()).unwrap_or("unknown"), "badge"),
        ],
        actions,
        relations: ItemRelations::default(),
        child_pids: Vec::new(),
    }
}

impl Integration for ContainerEngineIntegration {
    fn id(&self) -> &'static str { self.engine.id() }

    fn available(&self) -> bool {
        self.ping()
    }

    fn status_message(&self) -> Option<String> {
        Some(format!(
            "{} is not reachable at {}",
            self.engine.display_name(),
            self.endpoint
        ))
    }

    fn inventory(&self) -> Result<Vec<Item>> {
        // `all=1` keeps stopped containers in the list. They still belong to
        // their stack and carry a red status dot; dropping them made rows
        // vanish from the UI with no indication of where they went.
        let containers = self.get_json("/containers/json?all=1")?;
        let mut items = Vec::new();

        if let Some(array) = containers.as_array() {
            for container in array {
                items.push(container_item(container, self.engine));
            }
        }

        // Native Podman pods are opt-in. A failed probe keeps the
        // Docker-compatibility path as the only source of rows.
        if self.libpod_available() {
            if let Ok(pods) = self.get_json(&engine::libpod_path("/pods/json")) {
                if let Some(array) = pods.as_array() {
                    for pod in array {
                        items.push(pod_item(pod, self.engine));
                    }
                }
            }
        }

        let display = self.engine.display_name();
        items.push(Item {
            id: format!("{}:system", self.engine.id()),
            source: self.engine.id().into(),
            kind: "system".into(),
            title: format!("{display} disk usage"),
            subtitle: "Prune unused build data".into(),
            icon: self.engine.icon().into(),
            icon_data: None,
            icon_path: None,
            status: "system".into(),
            fields: Vec::new(),
            actions: vec![
                ActionSpec::destructive(
                    "prune",
                    "Prune unused data…",
                    "Remove stopped containers, dangling images, unused networks and build cache? Volumes are NOT included.",
                ),
                ActionSpec::destructive(
                    "prune-volumes",
                    "Prune including volumes…",
                    &format!("DANGER: also remove unused anonymous {display} volumes. This can delete database data. Continue only if you are certain."),
                ),
                ActionSpec::destructive(
                    "prune-containers",
                    "Prune stopped containers…",
                    "Remove stopped, dead and created containers? Running containers are never touched.",
                ),
                ActionSpec::destructive(
                    "prune-images-dangling",
                    "Prune dangling images…",
                    "Remove dangling (untagged and unused) images?",
                ),
                ActionSpec::destructive(
                    "prune-images-unused",
                    "Prune all unused images…",
                    "Remove all images with no container attached, including tagged ones?",
                ),
                ActionSpec::destructive(
                    "prune-networks",
                    "Prune unused networks…",
                    "Remove networks no container is connected to?",
                ),
                ActionSpec::destructive(
                    "prune-build-cache",
                    "Prune build cache…",
                    &format!("Remove reclaimable {display} build cache? The next build may be slower."),
                ),
            ],
            relations: ItemRelations::default(),
            child_pids: Vec::new(),
        });

        Ok(items)
    }

    fn actions(&self, item: &Item) -> Vec<ActionSpec> {
        item.actions.clone()
    }

    fn execute(&self, item: &Item, action: &str, ctx: &ExecContext) -> Result<ActionResult> {
        match action {
            "stop" | "start" | "restart" if item.kind == "pod" => {
                let id = item
                    .id
                    .split_once(":pod:")
                    .map(|(_, id)| id)
                    .ok_or_else(|| Error::Other("Not a pod item".into()))?;
                let path = engine::libpod_path(&format!("/pods/{id}/{action}"));
                self.post(&path)?;
                Ok(ActionResult::ok(format!("Pod {action} requested")))
            }
            "open" | "copy-url" => Ok(ActionResult::ok("Opened in browser")),
            "copy-restore-command" => {
                let command = item
                    .fields
                    .iter()
                    .find(|field| field.label == "Restore command")
                    .map(|field| field.value.clone())
                    .ok_or_else(|| Error::Other("No restore command for this container".into()))?;
                Ok(ActionResult {
                    ok: true,
                    message: "RESTORE_COMMAND".into(),
                    data: Some(serde_json::json!({ "command": command })),
                })
            }
            "stop" | "restart" => {
                let id = item
                    .id
                    .split_once(":container:")
                    .map(|(_, id)| id)
                    .ok_or_else(|| Error::Other("Not a container item".into()))?;
                let suffix = if action == "stop" { "stop" } else { "restart" };
                let _ = self.post(&format!("/containers/{id}/{suffix}"))?;
                Ok(ActionResult::ok(format!("Container {action}ed")))
            }
            prune if prune.starts_with("prune") => {
                let options = CleanupOptions::from_params(&ctx.params);
                let until = options.until.as_deref();
                let mut reclaimed = 0u64;
                let mut removed: Vec<&str> = Vec::new();

                match prune {
                    "prune" | "prune-volumes" => {
                        let dangling = if options.all_images { "false" } else { "true" };
                        for (label, path) in [
                            ("stopped containers", with_query("/containers/prune", &filters_query(until, None))),
                            ("images", with_query("/images/prune", &filters_query(until, Some(dangling)))),
                            ("networks", with_query("/networks/prune", &filters_query(until, None))),
                            ("build cache", with_query("/build/prune", &build_cache_query(&options))),
                        ] {
                            if self.prune_into(&path, &mut reclaimed) > 0 && !removed.contains(&label) {
                                removed.push(label);
                            }
                        }
                        if prune == "prune-volumes" {
                            // No age filter here: the estimate cannot read a
                            // volume's creation time reliably, so execution
                            // stays aligned with what was previewed.
                            if self.prune_into("/volumes/prune", &mut reclaimed) > 0 {
                                removed.push("volumes");
                            }
                        }
                    }
                    "prune-containers" => {
                        if self.prune_into(
                            &with_query("/containers/prune", &filters_query(until, None)),
                            &mut reclaimed,
                        ) > 0
                        {
                            removed.push("stopped containers");
                        }
                    }
                    "prune-images-dangling" => {
                        if self.prune_into(
                            &with_query("/images/prune", &filters_query(until, Some("true"))),
                            &mut reclaimed,
                        ) > 0
                        {
                            removed.push("dangling images");
                        }
                    }
                    "prune-images-unused" => {
                        if self.prune_into(
                            &with_query("/images/prune", &filters_query(until, Some("false"))),
                            &mut reclaimed,
                        ) > 0
                        {
                            removed.push("unused images");
                        }
                    }
                    "prune-networks" => {
                        if self.prune_into(
                            &with_query("/networks/prune", &filters_query(until, None)),
                            &mut reclaimed,
                        ) > 0
                        {
                            removed.push("networks");
                        }
                    }
                    "prune-build-cache" => {
                        if self.prune_into(
                            &with_query("/build/prune", &build_cache_query(&options)),
                            &mut reclaimed,
                        ) > 0
                        {
                            removed.push("build cache");
                        }
                    }
                    _ => return Ok(ActionResult::err(format!("Unknown Docker prune action '{prune}'"))),
                }

                let detail = if removed.is_empty() {
                    "nothing reported as reclaimable".to_string()
                } else {
                    removed.join(", ")
                };
                Ok(ActionResult {
                    ok: true,
                    message: format!("Pruned {detail} — about {} reclaimed", format_bytes(reclaimed)),
                    data: Some(serde_json::json!({
                        "reclaimed_bytes": reclaimed,
                        "categories": removed,
                    })),
                })
            }
            other => Ok(ActionResult::err(format!("Unknown Docker action '{other}'"))),
        }
    }

    fn disk_usage(&self) -> Result<DiskUsage> {
        let value = self.get_json("/system/df")?;
        let sum_size = |key: &str| -> u64 {
            value
                .get(key)
                .and_then(|v| v.as_array())
                .map(|items| {
                    items
                        .iter()
                        .filter_map(|item| item.get("Size").and_then(|v| v.as_u64()))
                        .sum()
                })
                .unwrap_or(0)
        };
        let images_bytes = sum_size("Images");
        let containers_bytes = sum_size("Containers");
        let volumes_bytes = sum_size("Volumes");
        let build_cache_bytes = sum_size("BuildCache");

        // `system/df` alone cannot say whether a container/volume is in use,
        // so the quick estimate covers only the two categories it can prove:
        // unreferenced images and reclaimable build cache. The System page's
        // on-demand plan adds the rest.
        let images_unused_bytes = value
            .get("Images")
            .and_then(|v| v.as_array())
            .map(|items| {
                items
                    .iter()
                    .filter(|item| item.get("Containers").and_then(|v| v.as_u64()).unwrap_or(1) == 0)
                    .filter_map(|item| item.get("Size").and_then(|v| v.as_u64()))
                    .sum::<u64>()
            })
            .unwrap_or(0);
        let build_cache_reclaimable_bytes = value
            .get("BuildCache")
            .and_then(|v| v.as_array())
            .map(|items| {
                items
                    .iter()
                    .map(|item| {
                        item.get("ReclaimableSize")
                            .and_then(|v| v.as_u64())
                            .unwrap_or_else(|| item.get("Size").and_then(|v| v.as_u64()).unwrap_or(0))
                    })
                    .sum::<u64>()
            })
            .unwrap_or(0);

        Ok(DiskUsage {
            available: true,
            images_bytes,
            containers_bytes,
            volumes_bytes,
            build_cache_bytes,
            build_cache_reclaimable_bytes,
            images_unused_bytes,
            reclaimable_bytes: images_unused_bytes + build_cache_reclaimable_bytes,
            message: None,
        })
    }

    fn cleanup_plan(&self, options: &CleanupOptions) -> Result<CleanupPlan> {
        Ok(self.build_cleanup_plan(options))
    }

    fn inspect_volumes(&self) -> Result<Vec<VolumeInfo>> {
        Ok(ContainerEngineIntegration::inspect_volumes(self))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        build_cache_query, container_item, filters_query, icon_for_image, icon_for_service,
        image_is_dangling, image_is_unused, is_older_than, parse_created_at, parse_duration,
        parse_size, parse_volumes, titleize, volume_is_anonymous, ContainerEngineIntegration, Engine,
    };
    use devvisor_core::types::CleanupOptions;

    #[test]
    fn compose_project_label_is_readable() {
        assert_eq!(titleize("my-next-app"), "My Next App");
        assert_eq!(titleize("dev_stack_2"), "Dev Stack 2");
    }

    #[test]
    fn icon_key_comes_from_image_reference() {
        assert_eq!(icon_for_image("postgres:17-alpine"), Some("postgres"));
        assert_eq!(icon_for_image("ghcr.io/acme/redis:7"), Some("redis"));
        assert_eq!(icon_for_image("mongo"), Some("mongo"));
        assert_eq!(icon_for_image("my-registry/worker:1.2"), None);
    }

    #[test]
    fn icon_key_falls_back_to_container_name() {
        assert_eq!(icon_for_service("my-registry/custom:1", "standalone-postgres", "docker"), "postgres");
        assert_eq!(icon_for_service("unknown:latest", "web", "docker"), "docker");
        assert_eq!(icon_for_service("unknown:latest", "web", "podman"), "podman");
    }

    #[test]
    fn extracts_ports_and_compose_group() {
        let json = serde_json::json!({
            "Id": "abc123def456",
            "Names": ["/my-postgres"],
            "Image": "postgres:15",
            "State": "running",
            "Ports": [{ "PublicPort": 5432, "PrivatePort": 5432 }],
            "Labels": {
                "com.docker.compose.project": "my-next-app",
                "com.docker.compose.service": "db"
            },
            "NetworkSettings": { "Networks": { "my-next-app_default": {} } }
        });
        let item = container_item(&json, Engine::Docker);
        assert_eq!(item.title, "my-postgres");
        assert_eq!(item.icon, "postgres");
        assert_eq!(item.relations.ports, vec![5432]);
        assert_eq!(item.relations.group.as_deref(), Some("compose:my-next-app"));
        assert_eq!(item.relations.group_label.as_deref(), Some("My Next App"));
        assert!(item.fields.iter().any(|f| f.label == "Compose"));
        assert!(item.fields.iter().any(|f| f.label == "Service"));
    }

    #[test]
    fn podman_compose_labels_form_stacks_too() {
        let json = serde_json::json!({
            "Id": "abc123def456",
            "Names": ["/project-alpha-db"],
            "Image": "postgres:15",
            "State": "running",
            "Labels": {
                "io.podman.compose.project": "project-alpha",
                "io.podman.compose.service": "db",
                "io.podman.compose.project.working_dir": "/work/project-alpha"
            }
        });
        let item = container_item(&json, Engine::Podman);
        assert_eq!(item.relations.group.as_deref(), Some("compose:project-alpha"));
        assert_eq!(item.relations.group_label.as_deref(), Some("Project Alpha"));
        assert!(item.fields.iter().any(|field| field.value == "project-alpha"));
    }

    #[test]
    fn stopped_container_keeps_its_row_and_gets_a_start_action() {
        let json = serde_json::json!({
            "Id": "abc123def456",
            "Names": ["/my-postgres"],
            "Image": "postgres:15",
            "State": "exited",
            "Labels": { "com.docker.compose.project": "demo" },
            "NetworkSettings": { "Networks": { "demo_default": {} } }
        });
        let item = container_item(&json, Engine::Docker);
        assert_eq!(item.status, "exited");
        assert_eq!(item.relations.group.as_deref(), Some("compose:demo"));
        assert!(item.actions.iter().any(|action| action.id == "restart" && action.label == "Start"));
        assert!(!item.actions.iter().any(|action| action.id == "stop"));
    }

    #[test]
    fn running_container_still_offers_restart_and_stop() {
        let json = serde_json::json!({
            "Id": "abc123def456",
            "Names": ["/my-postgres"],
            "Image": "postgres:15",
            "State": "running",
            "Ports": [{ "PublicPort": 5432, "PrivatePort": 5432 }]
        });
        let item = container_item(&json, Engine::Docker);
        assert!(item.actions.iter().any(|action| action.id == "restart" && action.label == "Restart"));
        assert!(item.actions.iter().any(|action| action.id == "stop"));
    }

    #[test]
    fn custom_network_groups_without_compose() {
        let json = serde_json::json!({
            "Id": "abc123def456",
            "Names": ["/cache"],
            "Image": "redis:7",
            "State": "running",
            "NetworkSettings": { "Networks": { "backend": {}, "bridge": {} } }
        });
        let item = container_item(&json, Engine::Docker);
        assert_eq!(item.relations.group.as_deref(), Some("net:backend"));
        assert!(item.relations.ports.is_empty());
    }

    #[test]
    fn default_network_only_stays_ungrouped() {
        let json = serde_json::json!({
            "Id": "abc123def456",
            "Names": ["/standalone"],
            "Image": "nginx",
            "State": "running",
            "NetworkSettings": { "Networks": { "bridge": {} } }
        });
        let item = container_item(&json, Engine::Docker);
        assert!(item.relations.group.is_none());
    }

    #[test]
    fn prune_filters_are_encoded_as_one_query_value() {
        let query = filters_query(Some("24h"), Some("true"));
        assert!(query.starts_with("filters="));
        assert!(query.contains("%22until%22%3A%5B%2224h%22%5D"));
        assert!(query.contains("%22dangling%22%3A%5B%22true%22%5D"));
        assert_eq!(filters_query(None, None), "");
    }

    #[test]
    fn build_cache_query_combines_budget_and_age() {
        let options = CleanupOptions {
            until: Some("168h".into()),
            keep_storage: Some("2gb".into()),
            ..CleanupOptions::default()
        };
        let query = build_cache_query(&options);
        assert!(query.contains("keep-storage=2gb"));
        assert!(query.contains("filters="));
        assert_eq!(build_cache_query(&CleanupOptions::default()), "");
    }

    #[test]
    fn durations_and_sizes_are_parsed() {
        assert_eq!(parse_duration("24h"), Some(86_400));
        assert_eq!(parse_duration("7d"), Some(604_800));
        assert_eq!(parse_duration("2w"), Some(1_209_600));
        assert_eq!(parse_duration("soon"), None);
        assert_eq!(parse_size("2gb"), Some(2 * 1_000_u64.pow(3)));
        assert_eq!(parse_size("500m"), Some(500 * 1_000_u64.pow(2)));
        assert_eq!(parse_size("2gib"), Some(2 * 1_024_u64.pow(3)));
        assert_eq!(parse_size("nonsense"), None);
    }

    #[test]
    fn age_filter_keeps_recent_and_unknown_resources() {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        assert!(!is_older_than(now - 3_600, Some("24h")));
        assert!(is_older_than(now - 172_800, Some("24h")));
        assert!(is_older_than(0, Some("24h")));
        assert!(is_older_than(now, None));
    }

    #[test]
    fn image_selection_respects_dangling_and_all_flags() {
        let dangling = serde_json::json!({
            "RepoTags": ["<none>:<none>"], "Containers": 0, "Created": 1
        });
        let tagged = serde_json::json!({
            "RepoTags": ["web:latest"], "Containers": 0, "Created": 1
        });
        let attached = serde_json::json!({
            "RepoTags": ["<none>:<none>"], "Containers": 1, "Created": 1
        });
        assert!(image_is_dangling(&dangling));
        assert!(!image_is_dangling(&tagged));

        let default = CleanupOptions::default();
        assert!(image_is_unused(&dangling, &default));
        assert!(!image_is_unused(&tagged, &default));
        assert!(!image_is_unused(&attached, &default));

        let all = CleanupOptions { all_images: true, ..CleanupOptions::default() };
        assert!(image_is_unused(&tagged, &all));
        assert!(!image_is_unused(&attached, &all));
    }

    #[test]
    fn only_anonymous_volumes_are_included_in_the_estimate() {
        let anonymous = serde_json::json!({ "Name": "a".repeat(64) });
        let named = serde_json::json!({ "Name": "postgres-data" });
        assert!(volume_is_anonymous(&anonymous));
        assert!(!volume_is_anonymous(&named));
    }

    #[test]
    fn correlation_signals_come_from_compose_dir_mounts_and_networks() {
        let json = serde_json::json!({
            "Id": "abc123def456",
            "Names": ["/project-alpha-db"],
            "Image": "postgres:17-alpine",
            "State": "running",
            "Labels": {
                "com.docker.compose.project": "project-alpha",
                "com.docker.compose.service": "db",
                "com.docker.compose.project.working_dir": "/work/project-alpha"
            },
            "Mounts": [
                { "Type": "bind", "Source": "/work/project-alpha/config" },
                { "Type": "volume", "Name": "project-alpha-db-data" }
            ],
            "NetworkSettings": { "Networks": { "project-alpha_default": {}, "bridge": {} } }
        });
        let item = container_item(&json, Engine::Docker);
        let signals = &item.relations.signals;
        assert!(signals.names.iter().any(|name| name == "project-alpha"));
        assert!(signals.paths.iter().any(|path| path == std::path::Path::new("/work/project-alpha")));
        assert!(signals.paths.iter().any(|path| path == std::path::Path::new("/work/project-alpha/config")));
        assert_eq!(signals.networks, vec!["project-alpha_default"]);
        assert_eq!(signals.volumes, vec!["project-alpha-db-data"]);
        // Volume names are infrastructure, not identity: putting them in
        // `names` lets a shared word like "backup" bridge two projects.
        assert!(!signals.names.iter().any(|name| name.contains("db-data")));
    }

    #[test]
    fn podman_rows_are_owned_by_podman_but_keep_service_icons() {
        use devvisor_core::traits::Integration;

        let json = serde_json::json!({
            "Id": "abc123def456",
            "Names": ["/my-postgres"],
            "Image": "postgres:15",
            "State": "running",
            "Ports": [{ "PublicPort": 5432, "PrivatePort": 5432 }]
        });
        let item = container_item(&json, Engine::Podman);
        assert_eq!(item.id, "podman:container:abc123def456");
        assert_eq!(item.source, "podman");
        assert_eq!(item.icon, "postgres");

        let generic = container_item(
            &serde_json::json!({
                "Id": "def456", "Names": ["/worker"], "Image": "custom:1", "State": "running"
            }),
            Engine::Podman,
        );
        assert_eq!(generic.icon, "podman");

        let integration = ContainerEngineIntegration::podman();
        assert_eq!(Integration::id(&integration), "podman");
        assert!(!integration.endpoint().is_empty());
    }

    #[test]
    fn parses_created_at_without_a_date_dependency() {
        assert_eq!(parse_created_at("2024-01-02T03:04:05.123Z"), 1_704_164_645);
        assert_eq!(parse_created_at("not a date"), 0);
    }

    #[test]
    fn volume_inventory_enriches_sizes_from_system_df() {
        let volumes = serde_json::json!({
            "Volumes": [
                {
                    "Name": "demo_db",
                    "Driver": "local",
                    "Mountpoint": "/var/lib/docker/volumes/demo_db/_data",
                    "CreatedAt": "2024-01-02T03:04:05Z",
                    "UsedBy": ["demo-db-1"],
                    "UsageData": { "Size": 10, "RefCount": 1 }
                },
                {
                    "Name": "orphan",
                    "Driver": "local",
                    "Mountpoint": "/var/lib/docker/volumes/orphan/_data",
                    "CreatedAt": "bad",
                    "UsedBy": null,
                    "UsageData": { "Size": 5, "RefCount": 0 }
                }
            ]
        });
        let df = serde_json::json!({
            "Volumes": [
                { "Name": "demo_db", "UsageData": { "Size": 999 } },
                { "Name": "orphan", "UsageData": { "Size": 42 } }
            ]
        });
        let parsed = parse_volumes(&volumes, Some(&df));
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].name, "demo_db");
        assert_eq!(parsed[0].size_bytes, 999);
        assert_eq!(parsed[0].used_by, vec!["demo-db-1".to_string()]);
        assert!(parsed[0].created_at > 0);
        assert_eq!(parsed[1].size_bytes, 42);
        assert!(parsed[1].used_by.is_empty());
        // Podman gaps: no df payload keeps the in-list sizes and never panics.
        let bare = parse_volumes(&volumes, None);
        assert_eq!(bare[0].size_bytes, 10);
    }
}
