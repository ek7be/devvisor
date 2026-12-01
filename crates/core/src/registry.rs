use crate::traits::{FrameworkAdapter, Integration, Platform};
use crate::types::{ProcessInfo, ProjectInfo};

/// Ordered registry of trait objects. `A` is the *trait object* type, e.g.
/// `Registry<dyn FrameworkAdapter>`. Items are consulted in registration order,
/// which doubles as the explicit specificity order.
pub struct Registry<A: ?Sized> {
    items: Vec<Box<A>>,
}

impl<A: ?Sized> Default for Registry<A> {
    fn default() -> Self {
        Self { items: Vec::new() }
    }
}

impl<A: ?Sized> Registry<A> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn list(&self) -> &[Box<A>] {
        &self.items
    }
}

impl Registry<dyn FrameworkAdapter> {
    pub fn register<T: FrameworkAdapter + 'static>(&mut self, adapter: T) {
        self.items.push(Box::new(adapter));
    }

    pub fn find(&self, id: &str) -> Option<&dyn FrameworkAdapter> {
        self.items
            .iter()
            .find(|item| item.id() == id)
            .map(|item| item.as_ref())
    }

    /// Highest score wins. Ties keep the earlier (more specific) registration.
    pub fn best_match(
        &self,
        process: &ProcessInfo,
        project: &ProjectInfo,
    ) -> Option<&dyn FrameworkAdapter> {
        self.best_match_with_score(process, project)
            .map(|(adapter, _)| adapter)
    }

    pub fn best_match_with_score(
        &self,
        process: &ProcessInfo,
        project: &ProjectInfo,
    ) -> Option<(&dyn FrameworkAdapter, u8)> {
        let mut best: Option<(&dyn FrameworkAdapter, u8)> = None;
        for item in &self.items {
            let score = item.match_score(process, project);
            if score > 0 && best.map_or(true, |(_, top)| score > top) {
                best = Some((item.as_ref(), score));
            }
        }
        best
    }
}

impl Registry<dyn Integration> {
    pub fn register<T: Integration + 'static>(&mut self, integration: T) {
        self.items.push(Box::new(integration));
    }

    pub fn find(&self, id: &str) -> Option<&dyn Integration> {
        self.items
            .iter()
            .find(|item| item.id() == id)
            .map(|item| item.as_ref())
    }
}

impl Registry<dyn Platform> {
    pub fn register<T: Platform + 'static>(&mut self, platform: T) {
        self.items.push(Box::new(platform));
    }

    pub fn find(&self, id: &str) -> Option<&dyn Platform> {
        self.items
            .iter()
            .find(|item| item.id() == id)
            .map(|item| item.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Always;
    impl FrameworkAdapter for Always {
        fn id(&self) -> &'static str { "always" }
        fn display_name(&self) -> &'static str { "Always" }
        fn icon(&self) -> &'static str { "generic" }
        fn default_ports(&self) -> &[u16] { &[] }
        fn match_score(&self, _: &ProcessInfo, _: &ProjectInfo) -> u8 { 10 }
    }

    struct Never;
    impl FrameworkAdapter for Never {
        fn id(&self) -> &'static str { "never" }
        fn display_name(&self) -> &'static str { "Never" }
        fn icon(&self) -> &'static str { "generic" }
        fn default_ports(&self) -> &[u16] { &[] }
        fn match_score(&self, _: &ProcessInfo, _: &ProjectInfo) -> u8 { 0 }
    }

    #[test]
    fn picks_highest_nonzero_score() {
        let mut registry: Registry<dyn FrameworkAdapter> = Registry::new();
        registry.register(Never);
        registry.register(Always);
        let process = ProcessInfo {
            pid: 1, ppid: 0, pgid: 0, cmdline: vec!["node".into()],
            cwd: "/tmp".into(), started: std::time::SystemTime::now(),
            cpu_pct: 0.0, mem_bytes: 0, user: "test".into(),
        };
        let project = ProjectInfo::default();
        assert_eq!(registry.best_match(&process, &project).unwrap().id(), "always");
    }
}
