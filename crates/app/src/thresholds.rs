//! Pure sustained-threshold evaluation for per-server CPU and memory.
//!
//! No IO and no notifications here: the poller owns the clock and decides what
//! an emitted event means (an activity entry, plus an optional notification).
//! An unset threshold is disabled; a breach must hold continuously for
//! `sustained_seconds` before it is reported, and recovery is reported once.

use std::time::{Duration, Instant};

use devvisor_core::settings::MonitoringSettings;

/// Per-server evaluation state. `since` is the first instant of the current
/// continuous breach; `breached` remembers that a warning was already emitted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BreachState {
    pub since: Option<Instant>,
    pub breached: bool,
}

/// What changed for one server during an evaluation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThresholdEvent {
    /// The named metric has been over its configured value long enough.
    Breach { metric: &'static str, value: String },
    /// A previously reported breach has cleared.
    Recovered,
}

/// A threshold comparison with the "unset means disabled" rule in one place.
pub fn exceeds(value: f64, threshold: Option<f64>) -> bool {
    threshold.is_some_and(|limit| value >= limit)
}

/// Advance one server's state machine. `now` is supplied by the caller so this
/// function is deterministic and trivially testable without sleeping.
pub fn evaluate(
    state: &mut BreachState,
    cpu_pct: f32,
    mem_bytes: u64,
    settings: &MonitoringSettings,
    now: Instant,
) -> Option<ThresholdEvent> {
    let cpu = exceeds(cpu_pct as f64, settings.cpu_threshold_pct.map(f64::from));
    let mem = exceeds(
        mem_bytes as f64 / (1024.0 * 1024.0),
        settings.mem_threshold_mb.map(|value| value as f64),
    );

    if cpu || mem {
        if state.since.is_none() {
            state.since = Some(now);
        }
        let held = state
            .since
            .map(|since| now.duration_since(since) >= Duration::from_secs(settings.sustained_seconds))
            .unwrap_or(false);
        if state.breached || !held {
            return None;
        }
        state.breached = true;
        let (metric, value) = if cpu {
            ("CPU", format!("{cpu_pct:.0}%"))
        } else {
            ("memory", format!("{mem_bytes} bytes"))
        };
        Some(ThresholdEvent::Breach { metric, value })
    } else {
        let recovered = state.breached;
        state.since = None;
        state.breached = false;
        recovered.then_some(ThresholdEvent::Recovered)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(cpu: Option<f32>, mem: Option<u64>, seconds: u64) -> MonitoringSettings {
        MonitoringSettings {
            notify_on_health_change: false,
            cpu_threshold_pct: cpu,
            mem_threshold_mb: mem,
            sustained_seconds: seconds,
        }
    }

    #[test]
    fn unset_thresholds_never_breach() {
        let mut state = BreachState::default();
        let start = Instant::now();
        assert_eq!(
            evaluate(&mut state, 100.0, u64::MAX, &settings(None, None, 1), start + Duration::from_secs(10)),
            None
        );
        assert!(!state.breached);
    }

    #[test]
    fn a_brief_spike_is_ignored_but_a_sustained_one_is_reported() {
        let mut state = BreachState::default();
        let config = settings(Some(80.0), None, 5);
        let start = Instant::now();
        assert_eq!(evaluate(&mut state, 90.0, 0, &config, start), None);
        assert_eq!(evaluate(&mut state, 90.0, 0, &config, start + Duration::from_secs(4)), None);
        assert_eq!(
            evaluate(&mut state, 90.0, 0, &config, start + Duration::from_secs(5)),
            Some(ThresholdEvent::Breach { metric: "CPU", value: "90%".into() })
        );
        // A breach is announced once, not on every tick.
        assert_eq!(evaluate(&mut state, 90.0, 0, &config, start + Duration::from_secs(6)), None);
    }

    #[test]
    fn dropping_below_the_threshold_resets_and_recovers_once() {
        let mut state = BreachState::default();
        let config = settings(None, Some(512), 1);
        let start = Instant::now();
        let high = 600 * 1024 * 1024;
        assert_eq!(evaluate(&mut state, 0.0, high, &config, start), None);
        assert_eq!(
            evaluate(&mut state, 0.0, high, &config, start + Duration::from_secs(1)),
            Some(ThresholdEvent::Breach { metric: "memory", value: format!("{high} bytes") })
        );
        assert_eq!(
            evaluate(&mut state, 0.0, 0, &config, start + Duration::from_secs(2)),
            Some(ThresholdEvent::Recovered)
        );
        assert_eq!(evaluate(&mut state, 0.0, 0, &config, start + Duration::from_secs(3)), None);
    }

    #[test]
    fn a_dip_restarts_the_sustained_window() {
        let mut state = BreachState::default();
        let config = settings(Some(80.0), None, 5);
        let start = Instant::now();
        evaluate(&mut state, 90.0, 0, &config, start);
        evaluate(&mut state, 10.0, 0, &config, start + Duration::from_secs(3));
        // The clock is back at the start of a new window, so 4s is not enough.
        assert_eq!(evaluate(&mut state, 90.0, 0, &config, start + Duration::from_secs(4)), None);
    }
}
