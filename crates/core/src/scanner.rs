use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::time::SystemTime;

use crate::health::HealthCache;
use crate::registry::Registry;
use crate::settings::Settings;
use crate::traits::{FrameworkAdapter, Integration, Platform};
use crate::types::{
    ActionSpec, Counts, DetectedServer, HealthStatus, Inventory, Item, ItemField, ItemRelations,
    LifecycleSpec, Metrics, PortDependency, ProjectInfo, Socket, StackSignals, CONTAINER_ENGINE_IDS,
};
use crate::util::{
    container_is_active, describe_port, format_bytes, path_is_within, read_git_branch, titleize,
};

const PROJECT_MARKERS: &[&str] = &[
    "package.json",
    "pyproject.toml",
    "go.mod",
    "Cargo.toml",
    ".git",
];

/// Consecutive failed integration scans tolerated before reporting the source
/// as unavailable. At the 2s poll interval this is a ~10s grace window: long
/// enough to ride out a transient Engine hiccup, short enough that a genuine
/// stop still surfaces promptly.
const INTEGRATION_GRACE_SCANS: usize = 5;

/// Last successful payload from an integration, kept so one transient failure
/// cannot blank every container row for a whole poll.
#[derive(Clone)]
struct CachedIntegration {
    items: Vec<Item>,
    failures: usize,
}

/// Owns the registries and platform, and produces a fresh `Inventory`.
pub struct Scanner {
    pub platform: Arc<dyn Platform>,
    pub adapters: Arc<Registry<dyn FrameworkAdapter>>,
    pub integrations: Arc<Registry<dyn Integration>>,
    /// Shared with the app so Settings changes take effect on the next poll.
    pub settings: Arc<RwLock<Settings>>,
    /// Health verdicts written by the background probe worker. Reads are cheap
    /// so the 2-second scan never touches the network.
    pub health_cache: Arc<HealthCache>,
    cache: Mutex<HashMap<String, CachedIntegration>>,
}

impl Scanner {
    pub fn new(
        platform: Arc<dyn Platform>,
        adapters: Arc<Registry<dyn FrameworkAdapter>>,
        integrations: Arc<Registry<dyn Integration>>,
        settings: Arc<RwLock<Settings>>,
    ) -> Self {
        Self {
            platform,
            adapters,
            integrations,
            settings,
            health_cache: crate::health::new_cache(),
            cache: Mutex::new(HashMap::new()),
        }
    }

    pub fn scan(&self) -> Inventory {
        let mut servers = Vec::new();
        let mut seen = HashSet::new();
        let (port_whitelist, monitoring) = self
            .settings
            .read()
            .map(|guard| {
                (
                    guard.general.port_whitelist.clone(),
                    guard.general.monitoring_enabled,
                )
            })
            .unwrap_or((Vec::new(), true));

        // With the master switch off no process, engine socket or connection
        // table is touched at all.
        let sockets = if monitoring {
            self.platform.listen_sockets().unwrap_or_default()
        } else {
            Vec::new()
        };
        for socket in sockets {
            if socket.port < 1024 && !port_whitelist.contains(&socket.port) {
                continue;
            }
            if socket.pid < self.platform.min_pid() {
                continue;
            }
            // Collapse IPv4/IPv6 duplicates of one listener.
            let key = (socket.pid, socket.port);
            if !seen.insert(key) {
                continue;
            }
            match self.detect_server(&socket) {
                Some(server) => servers.push(server),
                None => {
                    seen.remove(&key);
                }
            }
        }

        servers.sort_by_key(|server| server.port);

        // `items` is the single list the UI renders: servers first, then
        // integration rows. Keeping servers here means adding a new adapter or
        // integration never needs a frontend change.
        let mut items: Vec<Item> = servers.iter().map(server_item).collect();
        // One entry per container engine: (id, reachable, failure message).
        let mut engine_states: Vec<(&str, bool, Option<String>)> = Vec::new();
        for integration in self.integrations.list() {
            // The master switch covers engines too: when it is off no engine
            // socket is opened, and the UI is told why engines are dark.
            if !monitoring {
                engine_states.push((
                    integration.id(),
                    false,
                    Some("Monitoring is off in Settings".into()),
                ));
                continue;
            }
            let id = integration.id();
            let is_engine = CONTAINER_ENGINE_IDS.contains(&id);
            // `inventory()` doubles as the availability check. A separate
            // `available()` ping used to add another socket round-trip that
            // could fail independently and wipe every container for this poll.
            let mut found = match integration.inventory() {
                Ok(found) => {
                    if let Ok(mut cache) = self.cache.lock() {
                        cache.insert(
                            id.to_string(),
                            CachedIntegration { items: found.clone(), failures: 0 },
                        );
                    }
                    found
                }
                Err(err) => {
                    let cached = if let Ok(mut cache) = self.cache.lock() {
                        if let Some(entry) = cache.get_mut(id) {
                            entry.failures += 1;
                            if entry.failures <= INTEGRATION_GRACE_SCANS {
                                Some(entry.items.clone())
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    match cached {
                        Some(cached) => cached,
                        None => {
                            if is_engine {
                                engine_states.push((id, false, Some(err.to_string())));
                            }
                            continue;
                        }
                    }
                }
            };
            if is_engine {
                engine_states.push((id, true, None));
            }
            items.append(&mut found);
        }

        // Podman can be reached through Docker's socket, in which case both
        // integrations report the same containers. Keep the first row so a
        // container is never counted or rendered twice.
        dedup_container_items(&mut items);

        // Stopped containers stay in `items` but are not services: the tray's
        // idle/active state and the header count must describe what is running.
        let active_containers = items
            .iter()
            .filter(|item| item.kind == "container" && container_is_active(&item.status))
            .count();
        // The field keeps its original name for the UI, but now means "at
        // least one container engine (Docker or Podman) is available".
        let docker_available = if engine_states.is_empty() {
            true
        } else {
            engine_states.iter().any(|(_, reachable, _)| *reachable)
        };
        let docker_message = if docker_available {
            None
        } else {
            Some(
                engine_states
                    .iter()
                    .filter_map(|(id, _, message)| {
                        message.as_ref().map(|message| format!("{id}: {message}"))
                    })
                    .collect::<Vec<_>>()
                    .join("; "),
            )
        };

        // Link host dev servers to containers through host-side ports, then
        // group them so the UI can show one stack with edges between rows.
        let connections = if monitoring {
            self.platform.outbound_connections().unwrap_or_default()
        } else {
            Vec::new()
        };
        let mut server_ports: HashMap<String, Vec<u16>> = HashMap::new();
        let mut server_deps: HashMap<String, Vec<PortDependency>> = HashMap::new();
        for server in &servers {
            let pids: HashSet<u32> = std::iter::once(server.pid)
                .chain(server.process_tree.iter().copied())
                .collect();
            let mut ports = Vec::new();
            let mut dependencies = Vec::new();
            for connection in &connections {
                if !pids.contains(&connection.pid) || connection.remote_addr != "localhost" {
                    continue;
                }
                if connection.remote_port == server.port {
                    // A loopback self-connection is not a dependency.
                    continue;
                }
                if !ports.contains(&connection.remote_port) {
                    ports.push(connection.remote_port);
                    dependencies.push(PortDependency {
                        port: connection.remote_port,
                        label: Some(describe_port(connection.remote_port)),
                    });
                }
            }
            server_ports.insert(server.id.clone(), ports);
            server_deps.insert(server.id.clone(), dependencies);
        }
        relate_items(&mut items, &server_ports);
        // Group the rest automatically from shared paths, ports, networks and
        // names. Nothing has to be declared by the user.
        infer_stacks(&mut items);
        for item in &mut items {
            if let Some(dependencies) = server_deps.get(&item.id) {
                item.relations.dependencies = dependencies.clone();
            }
        }

        // Custom actions attach to server rows by project root. The existing
        // UI and context menu render them like any other ActionSpec.
        let custom_actions = self
            .settings
            .read()
            .map(|guard| guard.custom_actions.clone())
            .unwrap_or_default();
        if !custom_actions.is_empty() {
            for item in &mut items {
                if item.kind != "server" {
                    continue;
                }
                let root = item.icon_path.as_deref().unwrap_or(Path::new(""));
                for action in &custom_actions {
                    if path_is_within(root, &action.project_root) {
                        item.actions.push(ActionSpec {
                            id: format!("custom:{}", action.id),
                            label: action.label.clone(),
                            icon: None,
                            destructive: false,
                            needs_confirm: action.needs_confirm,
                            confirm_message: Some(format!(
                                "Run '{}' in {}?",
                                action.program,
                                action.project_root.display()
                            )),
                        });
                    }
                }
            }
        }

        let attention = !docker_available || active_containers > 0;

        Inventory {
            servers,
            items,
            scanned_at: SystemTime::now(),
            counts: Counts {
                servers: 0,
                containers: active_containers,
                attention,
            },
            docker_available,
            docker_message,
            metrics_history: HashMap::new(),
        }
        .with_server_count()
    }

    fn detect_server(&self, socket: &Socket) -> Option<DetectedServer> {
        let process = self.platform.process(socket.pid).ok()?;
        // The safety promise is "never another user's process". Enforce it
        // while scanning too, not just when an action is executed — otherwise
        // system services would be listed as actionable dev servers on
        // platforms with a low PID floor.
        if let Some(current) = crate::actions::current_user() {
            if !process.user.eq_ignore_ascii_case(&current) {
                return None;
            }
        }
        let project = detect_project(&process.cwd);
        let (adapter, score) = self
            .adapters
            .best_match_with_score(&process, &project)?;

        let now = SystemTime::now();
        let uptime_secs = now
            .duration_since(process.started)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let metrics = Metrics {
            cpu_pct: process.cpu_pct,
            mem_bytes: process.mem_bytes,
            uptime_secs,
        };
        let process_tree = self.platform.descendants(socket.pid);
        let actions = server_actions(adapter, socket.port, &project.root);
        let url = format!("http://127.0.0.1:{}", socket.port);
        let id = format!("server:{}:{}", socket.pid, socket.port);
        // Only adapters that declare a health endpoint get a health verdict.
        // The real probe runs on a background thread; here we just read its
        // last cached result (or `Unknown` until the first probe completes).
        let health = self
            .health_cache
            .get(&id)
            .or_else(|| adapter.health(&url).map(|_| HealthStatus::Unknown));

        let server = DetectedServer {
            id,
            framework: adapter.id().into(),
            display_name: adapter.display_name().into(),
            icon: adapter.icon().into(),
            port: socket.port,
            project: project.clone(),
            cwd: process.cwd.clone(),
            pid: process.pid,
            started: process.started,
            process_tree,
            cmdline: process.cmdline.clone(),
            metrics,
            health,
            actions,
            stop_policy: adapter.stop_policy(),
            match_score: score,
        };
        // Keep the process around for the safety re-check via a hidden item field.
        let _ = process;
        Some(server)
    }
}

/// Convert a detected server into the same generic `Item` shape used by
/// integrations, so the UI can render one list without framework knowledge.
pub fn server_item(server: &DetectedServer) -> Item {
    let uptime = format_duration(server.metrics.uptime_secs);
    let mut names = vec![server.project.name.clone()];
    if let Some(folder) = server.project.root.file_name() {
        let folder = folder.to_string_lossy().into_owned();
        if !names.contains(&folder) {
            names.push(folder);
        }
    }
    let signals = StackSignals {
        names,
        paths: vec![server.project.root.clone()],
        ..StackSignals::default()
    };
    let mut fields = vec![
        ItemField::new("URL", format!("127.0.0.1:{}", server.port), "port"),
        ItemField::new("PID", server.pid.to_string(), "pid"),
        ItemField::new("Uptime", uptime, "duration"),
        ItemField::new("CPU", format!("{:.1}%", server.metrics.cpu_pct), "text"),
        ItemField::new("Memory", format_bytes(server.metrics.mem_bytes), "bytes"),
        ItemField::new("Project", server.project.root.display().to_string(), "text"),
        ItemField::new(
            "Process tree",
            std::iter::once(server.pid)
                .chain(server.process_tree.iter().copied())
                .map(|pid| pid.to_string())
                .collect::<Vec<_>>()
                .join(" → "),
            "text",
        ),
        ItemField::new("Command", server.cmdline.join(" "), "text"),
    ];
    if let Some(health) = server.health {
        fields.push(ItemField::new(
            "Health",
            format!("{health:?}").to_ascii_lowercase(),
            "badge",
        ));
    }

    Item {
        id: server.id.clone(),
        source: "server".into(),
        kind: "server".into(),
        title: server.display_name.clone(),
        subtitle: server.project.name.clone(),
        icon: server.icon.clone(),
        icon_data: None,
        icon_path: Some(server.project.root.clone()),
        status: server
            .health
            .map(|health| format!("{health:?}").to_ascii_lowercase())
            .unwrap_or_else(|| "running".into()),
        fields,
        actions: server.actions.clone(),
        relations: ItemRelations { signals, ..ItemRelations::default() },
        child_pids: server.process_tree.clone(),
    }
}

/// Drop duplicate container rows reported by two engines that share a socket.
/// The suffix after `:container:` is the Engine id, which is stable across
/// Docker and Podman for the same container.
pub fn dedup_container_items(items: &mut Vec<Item>) {
    let mut seen = HashSet::new();
    items.retain(|item| {
        if item.kind != "container" {
            return true;
        }
        let key = item
            .id
            .split_once(":container:")
            .map(|(_, id)| id.to_string())
            .unwrap_or_else(|| item.id.clone());
        seen.insert(key)
    });
}

/// Adds stack groups and edges by matching the ports a server connects to
/// against the ports containers publish on the host. Kept pure so it can be
/// unit-tested without a platform.
pub fn relate_items(items: &mut [Item], server_ports: &HashMap<String, Vec<u16>>) {
    let titles: HashMap<String, String> = items
        .iter()
        .map(|item| (item.id.clone(), item.title.clone()))
        .collect();

    let mut pairs: Vec<(String, Vec<String>)> = Vec::new();
    for (server_id, ports) in server_ports {
        if ports.is_empty() {
            continue;
        }
        let linked: Vec<String> = items
            .iter()
            .filter(|item| item.kind == "container")
            .filter(|item| item.relations.ports.iter().any(|port| ports.contains(port)))
            .map(|item| item.id.clone())
            .collect();
        if !linked.is_empty() {
            pairs.push((server_id.clone(), linked));
        }
    }

    for (server_id, linked) in &pairs {
        // Prefer a compose group the linked containers already carry; fall
        // back to a group named after the server.
        let first = |pick: fn(&Item) -> Option<String>| -> Option<String> {
            linked
                .iter()
                .find_map(|id| items.iter().find(|item| &item.id == id).and_then(pick))
        };
        let group = first(|item| item.relations.group.clone())
            .unwrap_or_else(|| format!("auto:{server_id}"));
        let label = first(|item| item.relations.group_label.clone()).unwrap_or_else(|| {
            items
                .iter()
                .find(|item| &item.id == server_id)
                .map(|item| item.title.clone())
                .unwrap_or_else(|| "Dev stack".into())
        });

        if let Some(server) = items.iter_mut().find(|item| &item.id == server_id) {
            server.relations.group = Some(group.clone());
            server.relations.group_label = Some(label.clone());
            for id in linked {
                if !server.relations.links.contains(id) {
                    server.relations.links.push(id.clone());
                }
            }
            add_related_field(server, "Connected containers", linked, &titles);
        }

        for id in linked {
            if let Some(container) = items.iter_mut().find(|item| &item.id == id) {
                if container.relations.group.is_none() {
                    container.relations.group = Some(group.clone());
                    container.relations.group_label = Some(label.clone());
                }
                if !container.relations.links.contains(server_id) {
                    container.relations.links.push(server_id.clone());
                }
                add_related_field(
                    container,
                    "Connected servers",
                    std::slice::from_ref(server_id),
                    &titles,
                );
            }
        }
    }
}

/// Words that describe a role or environment rather than a project identity.
/// Dropping them keeps a worker container clusterable with the app it serves
/// without merging unrelated database containers everywhere.
const STACK_STOPWORDS: &[&str] = &[
    "default", "bridge", "host", "none", "docker", "compose", "project", "service", "app", "apps", "site",
    "postgres", "postgresql", "mysql", "mariadb", "mongo", "mongodb", "redis", "valkey",
    "nginx", "apache", "httpd", "elasticsearch", "opensearch", "rabbitmq", "sqlite",
    "minio", "adminer", "worker", "workers", "backup", "backups", "cron", "scheduler",
    "backend", "back", "frontend", "front",
    "server", "client", "database", "cache", "db", "api", "web", "next", "nextjs", "vite",
    "dev", "develop", "development", "local", "prod", "production", "staging", "stage",
    "test", "testing", "latest", "alpine", "data", "volume", "network", "root", "src",
    "workspace", "workspaces", "projects", "worktrees", "tmp", "var", "home", "users",
];

fn tokenize(value: &str) -> HashSet<String> {
    let mut tokens = HashSet::new();
    let mut current = String::new();
    for ch in value.chars() {
        let boundary = !ch.is_ascii_alphanumeric()
            || (ch.is_ascii_uppercase()
                && current.chars().last().is_some_and(|last| last.is_ascii_lowercase()));
        if boundary {
            if current.len() >= 3 {
                tokens.insert(current.to_ascii_lowercase());
            }
            current.clear();
        }
        if ch.is_ascii_alphanumeric() {
            current.push(ch);
        }
    }
    if current.len() >= 3 {
        tokens.insert(current.to_ascii_lowercase());
    }
    tokens.retain(|token| !STACK_STOPWORDS.contains(&token.as_str()));
    tokens
}

/// Tokens that say what an item *is*: container/service/compose project name
/// or dev-server project name. These are decisive for grouping.
fn identity_tokens(signals: &StackSignals) -> HashSet<String> {
    let mut tokens = HashSet::new();
    for value in &signals.names {
        tokens.extend(tokenize(value));
    }
    tokens
}

/// Tokens that say where an item is attached: networks and volumes. These are
/// supporting evidence only — a bridge container can join several projects'
/// networks, so a shared network must never override a conflicting identity.
fn context_tokens(signals: &StackSignals) -> HashSet<String> {
    let mut tokens = HashSet::new();
    for value in signals.networks.iter().chain(signals.volumes.iter()) {
        tokens.extend(tokenize(value));
    }
    tokens
}

fn overlap(a: &HashSet<String>, b: &HashSet<String>, idf: &HashMap<String, f32>) -> f32 {
    let weight = |token: &String| idf.get(token).copied().unwrap_or(1.0);
    let shared = a.intersection(b).map(weight).sum::<f32>();
    let smallest = a.iter().map(weight).sum::<f32>().min(b.iter().map(weight).sum::<f32>());
    if smallest > 0.0 {
        (shared / smallest).min(1.0)
    } else {
        0.0
    }
}

fn path_affinity(a: &[PathBuf], b: &[PathBuf]) -> f32 {
    for left in a {
        for right in b {
            if left == right || left.starts_with(right) || right.starts_with(left) {
                return 1.0;
            }
        }
    }
    // Sibling directories inside the same workspace are a weaker hint: two
    // compose projects for one app are often checked out side by side.
    for left in a {
        for right in b {
            if left.parent().is_some_and(|parent| Some(parent) == right.parent()) {
                return 0.35;
            }
        }
    }
    0.0
}

/// Combined confidence that two items belong to the same stack.
fn affinity(a: &Item, b: &Item, idf: &HashMap<String, f32>) -> f32 {
    let signals_a = &a.relations.signals;
    let signals_b = &b.relations.signals;
    let identity = overlap(
        &identity_tokens(signals_a),
        &identity_tokens(signals_b),
        idf,
    );
    if identity > 0.0 {
        // A shared project identity is decisive. Shared infrastructure or a
        // common role word cannot pull a bridge container into another stack.
        return (0.7 + 0.3 * identity).min(1.0);
    }

    let context = overlap(
        &context_tokens(signals_a),
        &context_tokens(signals_b),
        idf,
    );
    let path = path_affinity(&signals_a.paths, &signals_b.paths);
    let port = if a.relations.links.contains(&b.id) || b.relations.links.contains(&a.id) {
        1.0
    } else {
        0.0
    };
    let network = if signals_a.networks.iter().any(|network| {
        !matches!(network.as_str(), "bridge" | "host" | "none")
            && signals_b.networks.contains(network)
    }) {
        1.0
    } else {
        0.0
    };
    let volume = if signals_a.volumes.iter().any(|volume| signals_b.volumes.contains(volume)) {
        1.0
    } else {
        0.0
    };

    // Without a shared identity, a single supporting signal is intentionally
    // too weak to merge; two agreeing signals are enough.
    let mut score = path.max(port);
    score += 0.35 * network + 0.15 * volume + 0.15 * context;
    score.min(0.95)
}

fn union_root(parent: &mut [usize], mut node: usize) -> usize {
    while parent[node] != node {
        let next = parent[node];
        parent[node] = parent[next];
        node = parent[node];
    }
    node
}

fn union_join(parent: &mut [usize], a: usize, b: usize) {
    let left = union_root(parent, a);
    let right = union_root(parent, b);
    if left != right {
        parent[right] = left;
    }
}

/// Pick the token shared by the most members of a cluster, weighted by how
/// rare it is across all observed items. Tokens seen once do not make a label.
fn cluster_token(items: &[&Item], idf: &HashMap<String, f32>) -> Option<String> {
    let mut scores: HashMap<String, (f32, usize)> = HashMap::new();
    for item in items {
        for token in identity_tokens(&item.relations.signals) {
            let weight = idf.get(&token).copied().unwrap_or(1.0);
            let entry = scores.entry(token).or_insert((0.0, 0));
            entry.0 += weight;
            entry.1 += 1;
        }
    }
    scores
        .iter()
        .filter(|(_, (_, count))| *count >= 2)
        // Deterministic tie-break: HashMap iteration order changes between
        // scans, and a flickering stack label would be very visible.
        .max_by(|a, b| a.1.0.total_cmp(&b.1.0).then_with(|| b.0.cmp(a.0)))
        .map(|(token, _)| token.clone())
}

/// Group servers and containers that share strong correlated signals. Runs
/// after `relate_items`, so live port links feed the score too. Entirely
/// automatic: no labels, manifests or other user-supplied metadata.
pub fn infer_stacks(items: &mut [Item]) {
    let candidates: Vec<usize> = items
        .iter()
        .enumerate()
        .filter(|(_, item)| matches!(item.kind.as_str(), "server" | "container"))
        .map(|(index, _)| index)
        .collect();

    let mut frequency: HashMap<String, f32> = HashMap::new();
    for &index in &candidates {
        let signals = &items[index].relations.signals;
        for token in identity_tokens(signals).into_iter().chain(context_tokens(signals)) {
            *frequency.entry(token).or_default() += 1.0;
        }
    }
    let idf: HashMap<String, f32> = frequency
        .into_iter()
        .map(|(token, count)| {
            let weight = (token.len().min(10) as f32) / (1.0 + count);
            (token, weight)
        })
        .collect();

    let mut parent: Vec<usize> = (0..candidates.len()).collect();
    for left in 0..candidates.len() {
        for right in (left + 1)..candidates.len() {
            let a = candidates[left];
            let b = candidates[right];
            if affinity(&items[a], &items[b], &idf) >= 0.6 {
                union_join(&mut parent, left, right);
            }
        }
    }

    let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
    for node in 0..candidates.len() {
        groups.entry(union_root(&mut parent, node)).or_default().push(node);
    }

    for members in groups.values() {
        if members.len() < 2 {
            continue;
        }
        let refs: Vec<&Item> = members.iter().map(|&index| &items[candidates[index]]).collect();

        // Keep an existing shared compose/network group when every member
        // already carries it (e.g. a single-compose deployment). Otherwise
        // synthesize one from the strongest shared identity token.
        let first_group = refs[0].relations.group.clone();
        let (group_id, group_label) = if first_group.is_some()
            && refs.iter().all(|item| item.relations.group.as_deref() == first_group.as_deref())
        {
            let label = refs[0]
                .relations
                .group_label
                .clone()
                .unwrap_or_else(|| titleize(first_group.as_deref().unwrap_or("stack")));
            (first_group.unwrap(), label)
        } else {
            let token = cluster_token(&refs, &idf).unwrap_or_else(|| "dev-stack".into());
            (format!("inferred:{token}"), titleize(&token))
        };

        for &member in members {
            let index = candidates[member];
            items[index].relations.group = Some(group_id.clone());
            items[index].relations.group_label = Some(group_label.clone());
        }
        for (position, &member) in members.iter().enumerate() {
            let index = candidates[member];
            for &other in members.iter().skip(position + 1) {
                let other_index = candidates[other];
                if !items[index].relations.links.contains(&items[other_index].id) {
                    items[index].relations.links.push(items[other_index].id.clone());
                }
                if !items[other_index].relations.links.contains(&items[index].id) {
                    items[other_index].relations.links.push(items[index].id.clone());
                }
            }
        }
    }
}

fn add_related_field(
    item: &mut Item,
    label: &str,
    ids: &[String],
    titles: &HashMap<String, String>,
) {
    let names: Vec<String> = ids.iter().filter_map(|id| titles.get(id).cloned()).collect();
    if names.is_empty() {
        return;
    }
    if let Some(field) = item.fields.iter_mut().find(|field| field.label == label) {
        let mut all: Vec<String> = field.value.split(", ").map(str::to_string).collect();
        for name in names {
            if !all.contains(&name) {
                all.push(name);
            }
        }
        field.value = all.join(", ");
    } else {
        item.fields.push(ItemField::new(label, names.join(", "), "text"));
    }
}

fn format_duration(secs: u64) -> String {
    let (hours, minutes, seconds) = (secs / 3600, (secs % 3600) / 60, secs % 60);
    if hours > 0 {
        format!("{hours}h {minutes}m")
    } else if minutes > 0 {
        format!("{minutes}m {seconds}s")
    } else {
        format!("{seconds}s")
    }
}

impl Inventory {
    fn with_server_count(mut self) -> Self {
        self.counts.servers = self.servers.len();
        self
    }
}

/// Builds the generic action list from adapter lifecycle metadata. The UI
/// renders these without knowing anything about the framework.
fn server_actions(adapter: &dyn FrameworkAdapter, port: u16, project_root: &Path) -> Vec<ActionSpec> {
    let mut actions = vec![
        ActionSpec::simple("open", "Open in browser"),
        ActionSpec::simple("copy-url", "Copy URL"),
        ActionSpec::simple("reveal", "Reveal project folder"),
    ];

    // A start action only appears when a manifest gives us an explicit argv.
    // The confirmation is honest about the one supported way to pass a port.
    if crate::startup::derive_start(project_root, adapter.id()).is_some() {
        actions.push(ActionSpec {
            id: "start".into(),
            label: "Start…".into(),
            icon: None,
            destructive: false,
            needs_confirm: true,
            confirm_message: Some(format!(
                "Start this project with the command derived from its manifest? Only inline PORT=-style environment variables from the project are available; other environment overrides are not applied."
            )),
        });
    }

    if let Some(lifecycle) = adapter.lifecycle() {
        let LifecycleSpec { status, logs, .. } = lifecycle;
        if status.is_some() {
            actions.push(ActionSpec::simple("status", "Status"));
        }
        if logs.is_some() {
            actions.push(ActionSpec::simple("logs", "Logs"));
        }
    }

    actions.push(ActionSpec::destructive(
        "restart",
        "Restart",
        &format!("Restart the dev server on port {}? The exact command and working directory will be reused.", port),
    ));
    actions.push(ActionSpec::destructive(
        "stop",
        "Stop…",
        &format!("Stop the dev server on port {} and its child processes?", port),
    ));
    actions
}

/// Walk upward from a process' cwd to the nearest project root. Pure filesystem
/// logic — no OS commands, so it lives in core.
pub fn detect_project(start: &Path) -> ProjectInfo {
    let mut dir = start.to_path_buf();
    loop {
        if PROJECT_MARKERS.iter().any(|marker| dir.join(marker).exists()) {
            break;
        }
        if !dir.pop() {
            break;
        }
    }

    let name = read_package_name(&dir.join("package.json"))
        .or_else(|| read_toml_project_name(&dir.join("pyproject.toml")))
        .or_else(|| {
            dir.file_name()
                .map(|name| name.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| "unknown project".into());

    let git_branch = read_git_branch(&dir.join(".git"));

    ProjectInfo { root: dir, name, git_branch }
}

fn read_package_name(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    value.get("name")?.as_str().map(str::to_string)
}

fn read_toml_project_name(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut in_project = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_project = trimmed == "[project]";
            continue;
        }
        if in_project {
            if let Some((key, value)) = trimmed.split_once('=') {
                if key.trim() == "name" {
                    return Some(value.trim().trim_matches(['"', '\'']).to_string());
                }
            }
        }
    }
    None
}

/// Snapshot of the environment used for restart reconstruction.
pub fn inline_env(cmdline: &[String]) -> HashMap<String, String> {
    let mut env = HashMap::new();
    for token in cmdline {
        if let Some((key, value)) = token.split_once('=') {
            if !key.is_empty()
                && key.chars().all(|c| c.is_ascii_uppercase() || c == '_')
                && !value.is_empty()
            {
                env.insert(key.to_string(), value.to_string());
            }
        } else {
            break;
        }
    }
    env
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_env_stops_at_first_command_token() {
        let cmd = vec![
            "PORT=3001".to_string(),
            "NODE_ENV=dev".to_string(),
            "node".to_string(),
            "next".to_string(),
        ];
        let env = inline_env(&cmd);
        assert_eq!(env.get("PORT").map(String::as_str), Some("3001"));
        assert_eq!(env.get("NODE_ENV").map(String::as_str), Some("dev"));
        assert_eq!(env.len(), 2);
    }

    fn container(id: &str, ports: &[u16], group: Option<&str>, group_label: Option<&str>) -> Item {
        Item {
            id: id.into(),
            source: "docker".into(),
            kind: "container".into(),
            title: format!("container-{id}"),
            subtitle: "image".into(),
            icon: "docker".into(),
            icon_data: None,
            icon_path: None,
            status: "running".into(),
            fields: Vec::new(),
            actions: Vec::new(),
            relations: ItemRelations {
                group: group.map(str::to_string),
                group_label: group_label.map(str::to_string),
                ports: ports.to_vec(),
                links: Vec::new(),
                signals: StackSignals {
                    names: vec![id.to_string()],
                    ..StackSignals::default()
                },
                ..ItemRelations::default()
            },
            child_pids: Vec::new(),
        }
    }

    fn server(id: &str) -> Item {
        Item {
            id: id.into(),
            source: "server".into(),
            kind: "server".into(),
            title: "Next.js".into(),
            subtitle: "my-next-app".into(),
            icon: "nextjs".into(),
            icon_data: None,
            icon_path: None,
            status: "running".into(),
            fields: Vec::new(),
            actions: Vec::new(),
            relations: ItemRelations::default(),
            child_pids: Vec::new(),
        }
    }

    #[test]
    fn duplicate_containers_from_two_engines_are_dropped() {
        let mut docker = container("docker:c1", &[], None, None);
        docker.id = "docker:container:abc123".into();
        let mut podman = container("podman:c1", &[], None, None);
        podman.id = "podman:container:abc123".into();
        let mut other = container("podman:c2", &[], None, None);
        other.id = "podman:container:def456".into();

        let mut items = vec![docker, podman, other, server("server:1:3000")];
        dedup_container_items(&mut items);

        let containers: Vec<&Item> = items.iter().filter(|item| item.kind == "container").collect();
        assert_eq!(containers.len(), 2);
        assert_eq!(containers[0].id, "docker:container:abc123");
        assert_eq!(containers[1].id, "podman:container:def456");
        // Non-container rows are never touched.
        assert_eq!(items.len(), 3);
    }

    #[test]
    fn links_server_to_containers_by_shared_port() {
        let mut items = vec![
            server("server:1:3000"),
            container("docker:db", &[5432], Some("compose:app"), Some("App")),
            container("docker:cache", &[6379], None, None),
            container("docker:other", &[8080], None, None),
        ];
        let mut ports = HashMap::new();
        ports.insert("server:1:3000".to_string(), vec![5432, 6379]);

        relate_items(&mut items, &ports);

        let s = &items[0];
        assert_eq!(s.relations.links.len(), 2);
        assert!(s.relations.links.contains(&"docker:db".to_string()));
        assert!(s.relations.links.contains(&"docker:cache".to_string()));
        // Reuse the compose group from the linked container.
        assert_eq!(s.relations.group.as_deref(), Some("compose:app"));
        assert_eq!(s.relations.group_label.as_deref(), Some("App"));
        assert!(items[2].relations.group.is_some()); // cache inherits group
        assert!(items[3].relations.group.is_none()); // unlinked stays flat
        assert!(items[3].relations.links.is_empty());
        assert!(s.fields.iter().any(|f| f.label == "Connected containers"));
    }

    #[test]
    fn synthesizes_group_when_no_container_has_one() {
        let mut items = vec![server("server:2:3000"), container("docker:db", &[5432], None, None)];
        let mut ports = HashMap::new();
        ports.insert("server:2:3000".to_string(), vec![5432]);

        relate_items(&mut items, &ports);

        assert_eq!(items[0].relations.group.as_deref(), Some("auto:server:2:3000"));
        assert_eq!(items[1].relations.group.as_deref(), Some("auto:server:2:3000"));
        assert!(items[1].relations.links.contains(&"server:2:3000".to_string()));
    }

    #[test]
    fn no_links_when_ports_do_not_match() {
        let mut items = vec![server("server:3:3000"), container("docker:db", &[5432], None, None)];
        let mut ports = HashMap::new();
        ports.insert("server:3:3000".to_string(), vec![3306]);

        relate_items(&mut items, &ports);

        assert!(items[0].relations.links.is_empty());
        assert!(items[1].relations.links.is_empty());
        assert!(items[0].relations.group.is_none());
    }

    fn correlated(
        kind: &str,
        id: &str,
        names: &[&str],
        paths: &[&str],
        networks: &[&str],
        volumes: &[&str],
        group: Option<&str>,
    ) -> Item {
        Item {
            id: id.into(),
            source: if kind == "server" { "server" } else { "docker" }.into(),
            kind: kind.into(),
            title: id.into(),
            subtitle: String::new(),
            icon: "docker".into(),
            icon_data: None,
            icon_path: None,
            status: "running".into(),
            fields: Vec::new(),
            actions: Vec::new(),
            relations: ItemRelations {
                group: group.map(str::to_string),
                group_label: group.map(titleize),
                ports: Vec::new(),
                links: Vec::new(),
                signals: StackSignals {
                    names: names.iter().map(|name| name.to_string()).collect(),
                    paths: paths.iter().map(PathBuf::from).collect(),
                    networks: networks.iter().map(|network| network.to_string()).collect(),
                    volumes: volumes.iter().map(|volume| volume.to_string()).collect(),
                },
                ..ItemRelations::default()
            },
            child_pids: Vec::new(),
        }
    }

    #[test]
    fn infers_one_stack_from_shared_project_signals() {
        let mut items = vec![
            // Hot-reload dev server, no live port link to either container.
            correlated(
                "server", "server:1:3001", &["project-alpha"], &["/work/project-alpha"],
                &[], &[], None,
            ),
            // Database container from one compose project.
            correlated(
                "container", "docker:db", &["project-alpha-db", "project-alpha"],
                &["/work/project-alpha"], &["alpha-net"], &["alpha-db-data"],
                Some("compose:project-alpha"),
            ),
            // Worker container from a *different* compose project.
            correlated(
                "container", "docker:worker", &["project-alpha-worker", "worker-project-alpha"],
                &["/workers/project-alpha"], &["worker-net"], &[],
                Some("compose:worker-project-alpha"),
            ),
        ];

        infer_stacks(&mut items);

        for item in &items {
            assert_eq!(item.relations.group.as_deref(), Some("inferred:alpha"));
            assert_eq!(item.relations.group_label.as_deref(), Some("Alpha"));
        }
        assert_eq!(items[0].relations.links.len(), 2);
        assert_eq!(items[1].relations.links.len(), 2);
    }

    #[test]
    fn keeps_existing_group_when_all_members_share_it() {
        let mut items = vec![
            correlated(
                "server", "server:1:3000", &["project-alpha"], &["/srv/project-alpha"],
                &[], &[], Some("compose:project-alpha"),
            ),
            correlated(
                "container", "docker:db", &["project-alpha-db"], &["/srv/project-alpha"],
                &["alpha-net"], &[], Some("compose:project-alpha"),
            ),
        ];

        infer_stacks(&mut items);

        assert_eq!(items[0].relations.group.as_deref(), Some("compose:project-alpha"));
        assert_eq!(items[0].relations.group_label.as_deref(), Some("Compose Project Alpha"));
    }

    #[test]
    fn bridge_container_does_not_merge_the_projects_it_connects_to() {
        // A worker container can sit on two projects' networks. Its own
        // identity decides its stack, not the infrastructure it joins.
        let mut items = vec![
            correlated(
                "container", "docker:worker",
                &["project-alpha-worker", "worker-project-alpha", "backup-worker"],
                &["/workers/project-alpha"],
                &["alpha-net", "beta-internal"],
                &["alpha-backup-data"], None,
            ),
            correlated(
                "container", "docker:db",
                &["project-alpha-db", "project-alpha", "postgres"],
                &["/work/project-alpha"],
                &["alpha-net"], &["alpha-db-data"],
                Some("compose:project-alpha"),
            ),
            correlated(
                "container", "docker:other-db",
                &["project-beta-db", "project-beta"],
                &["/work/project-beta"],
                &["beta-internal"],
                &["beta-backup-data", "beta-db-data"],
                Some("compose:project-beta"),
            ),
            correlated(
                "server", "server:1:3001", &["project-alpha"],
                &["/work/project-alpha"], &[], &[], None,
            ),
        ];

        infer_stacks(&mut items);

        let alpha_group = items[0].relations.group.clone();
        assert_eq!(alpha_group.as_deref(), Some("inferred:alpha"));
        assert_eq!(items[1].relations.group, alpha_group);
        assert_eq!(items[3].relations.group, alpha_group);
        assert_eq!(items[2].relations.group.as_deref(), Some("compose:project-beta"));
    }

    #[test]
    fn unrelated_items_stay_separate() {
        let mut items = vec![
            correlated("server", "server:1:5173", &["solo-project"], &["/work/solo"], &[], &[], None),
            correlated("container", "docker:other", &["other-project"], &["/opt/other"], &[], &[], None),
        ];

        infer_stacks(&mut items);

        assert!(items[0].relations.group.is_none());
        assert!(items[1].relations.group.is_none());
    }

    // --- resilience to transient integration failures -----------------------

    use crate::error::{Error, Result};
    use crate::types::{ActionResult, ExecContext, ProcessInfo, StopPolicy};

    struct EmptyPlatform;
    impl Platform for EmptyPlatform {
        fn id(&self) -> &'static str { "fake" }
        fn listen_sockets(&self) -> Result<Vec<Socket>> { Ok(Vec::new()) }
        fn process(&self, pid: u32) -> Result<ProcessInfo> { Err(Error::ProcessNotFound(pid)) }
        fn descendants(&self, _pid: u32) -> Vec<u32> { Vec::new() }
        fn terminate_tree(&self, _pid: u32, _policy: &StopPolicy) -> Result<()> { Ok(()) }
        fn docker_endpoint(&self) -> Option<PathBuf> { None }
    }

    /// Integration that fails on the listed 1-based `inventory()` calls.
    struct FlakyDocker {
        call: Mutex<usize>,
        fail_calls: HashSet<usize>,
    }

    impl FlakyDocker {
        fn failing_on(calls: &[usize]) -> Self {
            Self { call: Mutex::new(0), fail_calls: calls.iter().copied().collect() }
        }
    }

    impl Integration for FlakyDocker {
        fn id(&self) -> &'static str { "docker" }
        fn inventory(&self) -> Result<Vec<Item>> {
            let call = {
                let mut guard = self.call.lock().unwrap();
                *guard += 1;
                *guard
            };
            if self.fail_calls.contains(&call) {
                return Err(Error::DockerUnavailable("transient Engine hiccup".into()));
            }
            Ok(vec![container("docker:c1", &[], None, None)])
        }
        fn actions(&self, _item: &Item) -> Vec<ActionSpec> { Vec::new() }
        fn execute(
            &self,
            _item: &Item,
            _action: &str,
            _ctx: &ExecContext,
        ) -> Result<ActionResult> {
            Ok(ActionResult::ok("ok"))
        }
    }

    fn settings() -> Arc<RwLock<Settings>> {
        Arc::new(RwLock::new(Settings::default()))
    }

    fn scanner_with(integration: FlakyDocker) -> Scanner {
        let mut integrations: Registry<dyn Integration> = Registry::new();
        integrations.register(integration);
        let adapters: Arc<Registry<dyn FrameworkAdapter>> = Arc::new(Registry::new());
        Scanner::new(Arc::new(EmptyPlatform), adapters, Arc::new(integrations), settings())
    }

    #[test]
    fn a_transient_failure_keeps_containers_visible() {
        // Scans 2 and 3 fail once each; neither may blank the container list.
        let scanner = scanner_with(FlakyDocker::failing_on(&[2, 3]));
        for expected in [1, 1, 1, 1] {
            let inventory = scanner.scan();
            assert!(inventory.docker_available);
            assert_eq!(inventory.counts.containers, expected);
            assert_eq!(
                inventory.items.iter().filter(|item| item.kind == "container").count(),
                expected,
            );
        }
    }

    #[test]
    fn a_failure_before_any_success_reports_unavailable_immediately() {
        let scanner = scanner_with(FlakyDocker::failing_on(&[1]));
        let inventory = scanner.scan();
        assert!(!inventory.docker_available);
        assert_eq!(inventory.counts.containers, 0);
        assert!(inventory.docker_message.is_some());
    }

    /// Docker's inventory with one live and one stopped container.
    struct MixedDocker;
    impl Integration for MixedDocker {
        fn id(&self) -> &'static str { "docker" }
        fn inventory(&self) -> Result<Vec<Item>> {
            let running = container("docker:running", &[], None, None);
            let mut stopped = container("docker:stopped", &[], None, None);
            stopped.status = "exited".into();
            Ok(vec![running, stopped])
        }
        fn actions(&self, _item: &Item) -> Vec<ActionSpec> { Vec::new() }
        fn execute(
            &self,
            _item: &Item,
            _action: &str,
            _ctx: &ExecContext,
        ) -> Result<ActionResult> {
            Ok(ActionResult::ok("ok"))
        }
    }

    #[test]
    fn stopped_containers_are_listed_but_not_counted_as_services() {
        let mut integrations: Registry<dyn Integration> = Registry::new();
        integrations.register(MixedDocker);
        let adapters: Arc<Registry<dyn FrameworkAdapter>> = Arc::new(Registry::new());
        let scanner = Scanner::new(Arc::new(EmptyPlatform), adapters, Arc::new(integrations), settings());

        let inventory = scanner.scan();
        assert_eq!(inventory.counts.containers, 1);
        assert!(inventory.counts.attention);
        assert_eq!(
            inventory.items.iter().filter(|item| item.kind == "container").count(),
            2,
        );
        assert!(inventory
            .items
            .iter()
            .any(|item| item.id == "docker:stopped" && item.status == "exited"));
    }

    #[test]
    fn sustained_failures_eventually_drop_cached_containers() {
        // Scan 1 succeeds; scans 2..=7 fail (6 failures > the 5-scan grace).
        let failures: Vec<usize> = (2..=INTEGRATION_GRACE_SCANS + 2).collect();
        let scanner = scanner_with(FlakyDocker::failing_on(&failures));
        assert_eq!(scanner.scan().counts.containers, 1);

        for _ in 0..INTEGRATION_GRACE_SCANS {
            let inventory = scanner.scan();
            assert!(inventory.docker_available);
            assert_eq!(inventory.counts.containers, 1);
        }

        let inventory = scanner.scan();
        assert!(!inventory.docker_available);
        assert_eq!(inventory.counts.containers, 0);
    }

    // --- configurable privileged-port whitelist -----------------------------

    struct OneSocketPlatform;
    impl Platform for OneSocketPlatform {
        fn id(&self) -> &'static str { "fake" }
        fn listen_sockets(&self) -> Result<Vec<Socket>> {
            Ok(vec![Socket {
                port: 80,
                addr: "127.0.0.1".into(),
                pid: 4242,
                ipv6: false,
                pair_id: "80".into(),
            }])
        }
        fn process(&self, pid: u32) -> Result<ProcessInfo> {
            Ok(ProcessInfo {
                pid,
                ppid: 1,
                pgid: 4242,
                cmdline: vec!["node".into(), "server.js".into()],
                cwd: PathBuf::from("/tmp/demo"),
                started: SystemTime::now(),
                cpu_pct: 0.0,
                mem_bytes: 0,
                user: crate::actions::current_user().unwrap_or_default(),
            })
        }
        fn descendants(&self, _pid: u32) -> Vec<u32> { Vec::new() }
        fn terminate_tree(&self, _pid: u32, _policy: &StopPolicy) -> Result<()> { Ok(()) }
        fn docker_endpoint(&self) -> Option<PathBuf> { None }
    }

    struct AnyAdapter;
    impl FrameworkAdapter for AnyAdapter {
        fn id(&self) -> &'static str { "any" }
        fn display_name(&self) -> &'static str { "Any" }
        fn icon(&self) -> &'static str { "any" }
        fn default_ports(&self) -> &[u16] { &[] }
        fn match_score(&self, _process: &ProcessInfo, _project: &ProjectInfo) -> u8 { 100 }
    }

    #[test]
    fn privileged_port_requires_a_whitelist_entry() {
        let mut adapters: Registry<dyn FrameworkAdapter> = Registry::new();
        adapters.register(AnyAdapter);
        let integrations: Registry<dyn Integration> = Registry::new();
        let settings = settings();
        let scanner = Scanner::new(
            Arc::new(OneSocketPlatform),
            Arc::new(adapters),
            Arc::new(integrations),
            settings.clone(),
        );

        assert!(scanner.scan().servers.is_empty());
        settings.write().unwrap().general.port_whitelist = vec![80];
        assert_eq!(scanner.scan().servers.len(), 1);
    }

    #[test]
    fn one_monitoring_switch_gates_servers_and_engines() {
        let mut integrations: Registry<dyn Integration> = Registry::new();
        integrations.register(FlakyDocker::failing_on(&[]));
        let mut adapters: Registry<dyn FrameworkAdapter> = Registry::new();
        adapters.register(AnyAdapter);
        let settings = settings();
        settings.write().unwrap().general.port_whitelist = vec![80];
        let scanner = Scanner::new(
            Arc::new(OneSocketPlatform),
            Arc::new(adapters),
            Arc::new(integrations),
            settings.clone(),
        );

        // On: a server and a container are found.
        let inventory = scanner.scan();
        assert_eq!(inventory.servers.len(), 1);
        assert_eq!(inventory.counts.containers, 1);

        // Off: neither sockets nor engine sockets are touched, and the empty
        // inventory is what the UI receives.
        settings.write().unwrap().general.monitoring_enabled = false;
        let inventory = scanner.scan();
        assert!(inventory.servers.is_empty());
        assert!(inventory.items.is_empty());
        assert_eq!(inventory.counts.containers, 0);
        assert!(!inventory.docker_available);
        assert!(inventory
            .docker_message
            .unwrap_or_default()
            .contains("Monitoring is off in Settings"));
    }
}
