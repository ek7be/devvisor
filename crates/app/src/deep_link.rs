//! Navigation-only `devvisor://` deep links.
//!
//! A deep link may open the popover, select a view, or point at one item. It
//! can never execute an action: there is no action id in the grammar and the
//! frontend only uses the payload to navigate/highlight.

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::EVENT_DEEP_LINK;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeepLink {
    pub kind: String,
    pub value: Option<String>,
}

const SECTIONS: &[&str] = &[
    "home",
    "inventory",
    "activity",
    "ports",
    "cleanup",
    "disk-health",
    "container-cleanup",
    "dev-environment",
    "settings",
    "general",
];

/// Strict parser: only the three documented forms are accepted. Unknown
/// sections, malformed ids, query strings and fragments are refused.
pub fn parse_deep_link(url: &str) -> Option<DeepLink> {
    let rest = url.strip_prefix("devvisor://").or_else(|| url.strip_prefix("DEVVISOR://"))?;
    if rest.contains('?') || rest.contains('#') || rest.contains('\\') {
        return None;
    }
    let mut parts = rest.split('/');
    let head = parts.next()?.trim();
    let tail: Vec<&str> = parts.filter(|part| !part.is_empty()).collect();
    match head.to_ascii_lowercase().as_str() {
        "open" if tail.is_empty() => Some(DeepLink {
            kind: "open".into(),
            value: None,
        }),
        "view" if tail.len() == 1 && SECTIONS.contains(&tail[0].to_ascii_lowercase().as_str()) => {
            Some(DeepLink {
                kind: "view".into(),
                value: Some(tail[0].to_ascii_lowercase()),
            })
        }
        "item" if tail.len() == 1 && valid_item_id(tail[0]) => Some(DeepLink {
            kind: "item".into(),
            value: Some(tail[0].to_string()),
        }),
        _ => None,
    }
}

/// Item ids are `server:<pid>:<port>` or `<engine>:<kind>:<hex>`. Keep the
/// check deliberately narrow so a URL cannot smuggle in a path or a shell
/// metacharacter, and bound the length for a bounded UI.
fn valid_item_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, ':' | '-' | '_' | '.'))
}

/// Deliver a validated link to every open surface and reveal the popover.
pub fn dispatch(app: &AppHandle, link: DeepLink) {
    crate::tray::show_popover(app);
    let _ = app.emit(EVENT_DEEP_LINK, link);
}

/// macOS and Windows pass custom-scheme launches as command-line arguments.
/// This covers desktop launch without pulling in a deep-link plugin.
pub fn handle_startup_args(app: &AppHandle) {
    for argument in std::env::args().skip(1) {
        if let Some(link) = parse_deep_link(&argument) {
            dispatch(app, link);
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_the_three_documented_forms() {
        assert_eq!(
            parse_deep_link("devvisor://open"),
            Some(DeepLink {
                kind: "open".into(),
                value: None
            })
        );
        assert_eq!(
            parse_deep_link("devvisor://view/cleanup"),
            Some(DeepLink {
                kind: "view".into(),
                value: Some("cleanup".into())
            })
        );
        assert_eq!(
            parse_deep_link("devvisor://item/server:4242:3000"),
            Some(DeepLink {
                kind: "item".into(),
                value: Some("server:4242:3000".into())
            })
        );
    }

    #[test]
    fn refuses_unknown_or_dangerous_links() {
        assert_eq!(parse_deep_link("https://example.com"), None);
        assert_eq!(parse_deep_link("devvisor://stop/server:1:80"), None);
        assert_eq!(parse_deep_link("devvisor://view/../../etc"), None);
        assert_eq!(parse_deep_link("devvisor://item/../settings"), None);
        assert_eq!(parse_deep_link("devvisor://view/anything?go=1"), None);
        assert_eq!(parse_deep_link("devisor://open"), None);
    }
}
