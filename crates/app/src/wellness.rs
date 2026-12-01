//! Background worker for break reminders.
//!
//! A single short-tick thread keeps two independent countdowns (eye break and
//! "stand up and walk"), reads live settings every tick, and sends native
//! notifications through the shared helper. All due/gating logic is in small
//! pure functions so it can be unit-tested without a clock, a webview or an OS.
//!
//! Cadence is deliberately session-only: countdowns start when the app starts
//! and reset when settings or snooze state change. Nothing is written to disk
//! on every reminder.

use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};

use chrono::Timelike;
use devvisor_core::settings::WellnessSettings;
use devvisor_core::util::now_unix;
use tauri::AppHandle;

use crate::audio::{play_reminder_sound, ReminderSound};
use crate::notifications::show_notification;
use crate::state::ManagedState;

/// Wake once a second so snooze expiry and quiet-hour boundaries are prompt.
const TICK: Duration = Duration::from_secs(1);
/// One-shot snooze length offered in the tray menu.
pub const SNOOZE_SECONDS: u64 = 60 * 60;
/// Two breaks due this close together are treated as one event: only the
/// longer break is shown. Ties keep the walk (the historical collision rule).
const NEAR_SIMULTANEOUS_SECONDS: u64 = 2 * 60;

const EYE_TITLE: &str = "Devvisor · eye break";
const MOVE_TITLE: &str = "Devvisor · time to move";

/// Codes stored in `AppState::wellness_break_kind`. Zero means no break, so a
/// freshly built state has nothing showing in the menu bar.
pub const BREAK_NONE: u8 = 0;
pub const BREAK_EYE: u8 = 1;
pub const BREAK_MOVE: u8 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BreakKind {
    Eye,
    Move,
}

impl BreakKind {
    fn code(self) -> u8 {
        match self {
            Self::Eye => BREAK_EYE,
            Self::Move => BREAK_MOVE,
        }
    }

    fn from_code(code: u8) -> Option<Self> {
        match code {
            BREAK_EYE => Some(Self::Eye),
            BREAK_MOVE => Some(Self::Move),
            _ => None,
        }
    }
}

/// A break in progress, resolved from shared state at one instant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActiveBreak {
    pub kind: BreakKind,
    pub remaining_seconds: u64,
}

fn remaining_seconds(ends_at_unix: u64, now: u64) -> Option<u64> {
    ends_at_unix.checked_sub(now).filter(|seconds| *seconds > 0)
}

fn break_from_parts(kind_code: u8, ends_at_unix: u64, now: u64) -> Option<ActiveBreak> {
    Some(ActiveBreak {
        kind: BreakKind::from_code(kind_code)?,
        remaining_seconds: remaining_seconds(ends_at_unix, now)?,
    })
}

/// Read the current break. An expired deadline reads as "none" immediately, so
/// the menu bar never shows `0:00` while the worker catches up on its next tick.
pub fn active_break(state: &ManagedState, now: u64) -> Option<ActiveBreak> {
    break_from_parts(
        state.wellness_break_kind.load(Ordering::SeqCst),
        state.wellness_break_ends_unix.load(Ordering::SeqCst),
        now,
    )
}

/// Whether a newly due break may take over from one already counting down.
/// A shorter or equally long break leaves the active countdown alone instead
/// of cutting it short; it is skipped for this cycle. `None` means nothing is
/// running, so any break may start. The comparison uses the time *remaining*
/// on the active break, which is the value shown in the menu bar.
pub fn break_can_replace(active: Option<ActiveBreak>, seconds: u64) -> bool {
    match active {
        Some(active) => seconds > active.remaining_seconds,
        None => true,
    }
}

/// Start (or replace) the visible break. Write the deadline first so a reader
/// cannot see a new kind paired with an old deadline.
pub fn start_break(state: &ManagedState, kind: BreakKind, seconds: u64) {
    state
        .wellness_break_ends_unix
        .store(now_unix().saturating_add(seconds), Ordering::SeqCst);
    state.wellness_break_kind.store(kind.code(), Ordering::SeqCst);
}

/// Start a break only when it outlasts whatever is already on the menu bar.
/// Returns `false` without touching state when a longer break is in progress,
/// so the caller skips the notification as well as the countdown.
pub fn try_start_break(state: &ManagedState, kind: BreakKind, seconds: u64, now: u64) -> bool {
    if !break_can_replace(active_break(state, now), seconds) {
        return false;
    }
    start_break(state, kind, seconds);
    true
}

/// Dismiss the break: clear the kind first so no reader pairs "none" with a
/// still-live deadline, then drop the deadline.
pub fn clear_break(state: &ManagedState) {
    state.wellness_break_kind.store(BREAK_NONE, Ordering::SeqCst);
    state.wellness_break_ends_unix.store(0, Ordering::SeqCst);
}

/// Retire a break once its deadline passes. Called on every worker tick.
pub fn expire_break(state: &ManagedState, now: u64) {
    if state.wellness_break_kind.load(Ordering::SeqCst) != BREAK_NONE
        && state.wellness_break_ends_unix.load(Ordering::SeqCst) <= now
    {
        clear_break(state);
    }
}

/// `M:SS` text for the menu bar: 20 seconds becomes `0:20`, five minutes `5:00`.
pub fn format_countdown(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn eye_body(seconds: u32) -> String {
    format!("Look about 20 feet away for {seconds} seconds, and blink a few times.")
}

fn move_body(minutes: u32) -> String {
    let length = if minutes == 1 {
        "1 minute".to_string()
    } else {
        format!("{minutes} minutes")
    };
    format!("Stand up, stretch, and walk it off for {length}.")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReminderDecision {
    /// Not due yet — leave the countdown alone.
    Wait,
    /// Due and allowed — show a notification, then restart the countdown.
    Notify,
    /// Disabled / paused / snoozed / quiet — skip and restart the countdown,
    /// so no backlog is delivered when the gate opens again.
    Skip,
}

fn interval(minutes: u32) -> Duration {
    Duration::from_secs(minutes as u64 * 60)
}

/// Whether a local minute-of-day falls inside the quiet window. A window whose
/// start is later than its end crosses midnight. Equal bounds mean "no window"
/// (sanitize also disables the toggle in that case).
pub fn is_quiet(minute_of_day: u16, settings: &WellnessSettings) -> bool {
    if !settings.quiet_hours_enabled || settings.quiet_start_minute == settings.quiet_end_minute {
        return false;
    }
    if settings.quiet_start_minute < settings.quiet_end_minute {
        minute_of_day >= settings.quiet_start_minute && minute_of_day < settings.quiet_end_minute
    } else {
        minute_of_day >= settings.quiet_start_minute || minute_of_day < settings.quiet_end_minute
    }
}

fn decide_one(
    enabled: bool,
    elapsed: Duration,
    interval_minutes: u32,
    gated: bool,
) -> ReminderDecision {
    if !enabled {
        // Keep resetting while disabled, so re-enabling starts a full interval.
        return ReminderDecision::Skip;
    }
    if elapsed < interval(interval_minutes) {
        return ReminderDecision::Wait;
    }
    if gated {
        return ReminderDecision::Skip;
    }
    ReminderDecision::Notify
}

/// Decide both reminders for one tick. `minute_of_day`, `paused`, `snoozed` and
/// the elapsed times are all inputs, so this is pure and directly testable.
pub fn decide(
    settings: &WellnessSettings,
    minute_of_day: u16,
    paused: bool,
    snoozed: bool,
    eye_elapsed: Duration,
    move_elapsed: Duration,
) -> (ReminderDecision, ReminderDecision) {
    let gated = paused || snoozed || is_quiet(minute_of_day, settings);
    (
        decide_one(
            settings.enabled && settings.eye_break_enabled,
            eye_elapsed,
            settings.eye_interval_minutes,
            gated,
        ),
        decide_one(
            settings.enabled && settings.move_enabled,
            move_elapsed,
            settings.move_interval_minutes,
            gated,
        ),
    )
}

/// What one tick should show and whether each countdown restarts. A reminder
/// that is not due yet keeps its anchor; a notified or gated one starts over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TickPlan {
    show_eye: bool,
    show_move: bool,
    reset_eye: bool,
    reset_move: bool,
}

/// A reminder's state at one tick plus how long until it is due. `due_in` is
/// `None` when the reminder is not scheduled at all (disabled, gated), so a
/// suppressed reminder cannot accidentally collide with a live one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ReminderStatus {
    decision: ReminderDecision,
    /// Seconds until the reminder fires; zero when it is due on this tick.
    due_in: Option<u64>,
}

fn due_in(decision: ReminderDecision, elapsed: Duration, interval_minutes: u32) -> Option<u64> {
    match decision {
        ReminderDecision::Skip => None,
        ReminderDecision::Notify => Some(0),
        ReminderDecision::Wait => {
            Some(interval(interval_minutes).saturating_sub(elapsed).as_secs())
        }
    }
}

fn plan_tick(
    eye: ReminderStatus,
    movement: ReminderStatus,
    eye_break_seconds: u64,
    move_break_seconds: u64,
) -> TickPlan {
    let mut plan = TickPlan {
        show_eye: eye.decision == ReminderDecision::Notify,
        show_move: movement.decision == ReminderDecision::Notify,
        reset_eye: eye.decision != ReminderDecision::Wait,
        reset_move: movement.decision != ReminderDecision::Wait,
    };

    // Eye breaks and walks that land within the window are one event, not two
    // notifications. Keep the longer break; the shorter one is re-anchored so
    // it is neither shown now nor replayed a moment later. Ties keep the walk.
    let paired = match (eye.due_in, movement.due_in) {
        (Some(eye_in), Some(move_in)) => eye_in.abs_diff(move_in) <= NEAR_SIMULTANEOUS_SECONDS,
        _ => false,
    };
    if paired {
        if eye_break_seconds > move_break_seconds {
            plan.show_move = false;
            plan.reset_move = true;
        } else {
            plan.show_eye = false;
            plan.reset_eye = true;
        }
    }

    plan
}

/// Inputs shared by one tick's decision. Grouped so `advance` can stay a pure
/// function with a small signature as the number of inputs grows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TickContext {
    minute_of_day: u16,
    paused: bool,
    snoozed: bool,
    /// Break currently on the menu bar, read just before this tick's decisions.
    active: Option<ActiveBreak>,
}

/// Pure per-tick transition: decide both reminders from their countdown
/// anchors and return the plan plus the anchors for the next tick. The clock is
/// supplied by the caller so the cadence can be tested on a synthetic timeline.
/// A walk in progress owns the menu bar until it ends.
fn advance(
    settings: &WellnessSettings,
    ctx: TickContext,
    now: Instant,
    eye_anchor: Instant,
    move_anchor: Instant,
) -> (TickPlan, Instant, Instant) {
    let eye_elapsed = now.saturating_duration_since(eye_anchor);
    let move_elapsed = now.saturating_duration_since(move_anchor);
    let (eye, movement) = decide(
        settings,
        ctx.minute_of_day,
        ctx.paused,
        ctx.snoozed,
        eye_elapsed,
        move_elapsed,
    );
    let mut plan = plan_tick(
        ReminderStatus {
            decision: eye,
            due_in: due_in(eye, eye_elapsed, settings.eye_interval_minutes),
        },
        ReminderStatus {
            decision: movement,
            due_in: due_in(movement, move_elapsed, settings.move_interval_minutes),
        },
        settings.eye_break_seconds as u64,
        settings.move_break_minutes as u64 * 60,
    );

    // A walk owns the menu bar for its whole duration. The eye break must not
    // fire or take over, however the two lengths are configured — the walk has
    // already rested the eyes. Re-anchor the eye interval on every tick of the
    // walk, so a full interval begins once it ends (on expiry or on an early
    // dismiss), instead of an eye break landing right after the countdown.
    if matches!(
        ctx.active,
        Some(ActiveBreak {
            kind: BreakKind::Move,
            ..
        })
    ) {
        plan.show_eye = false;
        plan.reset_eye = true;
    }

    let eye_anchor = if plan.reset_eye { now } else { eye_anchor };
    let move_anchor = if plan.reset_move { now } else { move_anchor };
    (plan, eye_anchor, move_anchor)
}

fn local_minute_of_day() -> u16 {
    let now = chrono::Local::now();
    now.hour() as u16 * 60 + now.minute() as u16
}

pub fn start_wellness_worker(app: AppHandle, state: ManagedState) {
    thread::Builder::new()
        .name("devvisor-wellness".into())
        .spawn(move || run_loop(&app, &state))
        .expect("failed to spawn wellness worker");
}

/// Tray updates are main-thread work on macOS; dispatch rather than touching
/// the status item from the worker thread.
fn refresh_break_tray(app: &AppHandle) {
    let app_for_tray = app.clone();
    let _ = app.run_on_main_thread(move || crate::tray::refresh_break_countdown(&app_for_tray));
}

fn run_loop(app: &AppHandle, state: &ManagedState) {
    let start = Instant::now();
    // Each anchor marks when its current interval *began*. A reminder is due
    // once one full interval has elapsed since its anchor; treating the anchor
    // as a deadline and then waiting another interval would double the cadence.
    let mut eye_anchor = start;
    let mut move_anchor = start;
    let mut generation = state.wellness_generation.load(Ordering::SeqCst);
    let mut snooze_seen = state.wellness_snoozed_until_unix.load(Ordering::SeqCst) > now_unix();

    loop {
        thread::sleep(TICK);
        let now = Instant::now();
        let unix_now = now_unix();
        let settings = match state.settings.read() {
            Ok(guard) => guard.clone(),
            Err(_) => continue,
        };
        let settings = &settings.wellness;

        let current_generation = state.wellness_generation.load(Ordering::SeqCst);
        let paused = state.wellness_paused.load(Ordering::SeqCst);
        let snooze_until = state.wellness_snoozed_until_unix.load(Ordering::SeqCst);
        let snoozed = snooze_until > unix_now;
        let minute_of_day = local_minute_of_day();

        // A pause, snooze, quiet window or disabling reminders also ends any
        // break already in progress — its countdown should not outlive the gate.
        if !settings.enabled || paused || snoozed || is_quiet(minute_of_day, settings) {
            clear_break(state);
        }
        expire_break(state, unix_now);

        // Entering or leaving a snooze (and any settings save) gives both
        // reminders a fresh full interval rather than firing immediately.
        if snoozed != snooze_seen || current_generation != generation {
            snooze_seen = snoozed;
            generation = current_generation;
            eye_anchor = now;
            move_anchor = now;
            clear_break(state);
            refresh_break_tray(app);
            continue;
        }

        // The break on the bar at the start of this tick decides whether the
        // eye reminder is held; a walk that starts on this tick is handled by
        // the re-anchor below once `try_start_break` confirms it took over.
        let active = active_break(state, unix_now);
        let (plan, mut next_eye_anchor, next_move_anchor) = advance(
            settings,
            TickContext {
                minute_of_day,
                paused,
                snoozed,
                active,
            },
            now,
            eye_anchor,
            move_anchor,
        );
        let sound_enabled = settings.sound_enabled;
        // Start the countdown even if the OS refused the banner: the menu bar
        // is still the user's cue. A break due while a longer one is still
        // counting down is skipped by `try_start_break`, notification included;
        // its interval still resets in `advance`, so it is not replayed.
        if plan.show_eye
            && try_start_break(
                state,
                BreakKind::Eye,
                settings.eye_break_seconds as u64,
                unix_now,
            )
        {
            if show_notification(app, EYE_TITLE, &eye_body(settings.eye_break_seconds)) && sound_enabled {
                play_reminder_sound(ReminderSound::Eye);
            }
        }
        if plan.show_move
            && try_start_break(
                state,
                BreakKind::Move,
                settings.move_break_minutes as u64 * 60,
                unix_now,
            )
        {
            // The walk owns the bar from now on, so the eyes are rested. Give
            // the eye reminder a full fresh interval starting here; `advance`
            // keeps re-anchoring it on each tick while the walk is active, so
            // the timer is equally fresh when the countdown is dismissed early.
            next_eye_anchor = now;
            if show_notification(app, MOVE_TITLE, &move_body(settings.move_break_minutes)) && sound_enabled {
                play_reminder_sound(ReminderSound::Move);
            }
        }
        eye_anchor = next_eye_anchor;
        move_anchor = next_move_anchor;
        refresh_break_tray(app);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use ReminderDecision::{Notify, Skip, Wait};

    fn settings() -> WellnessSettings {
        WellnessSettings::default()
    }

    fn ctx(active: Option<ActiveBreak>) -> TickContext {
        TickContext {
            minute_of_day: 12 * 60,
            paused: false,
            snoozed: false,
            active,
        }
    }

    fn status(decision: ReminderDecision, due_in: Option<u64>) -> ReminderStatus {
        ReminderStatus { decision, due_in }
    }

    /// Default break lengths: 20-second eye break, 5-minute walk.
    fn plan(eye: ReminderStatus, movement: ReminderStatus) -> TickPlan {
        plan_tick(eye, movement, 20, 300)
    }

    #[test]
    fn quiet_hours_handle_normal_and_cross_midnight_windows() {
        let mut config = settings();
        config.quiet_hours_enabled = true;
        config.quiet_start_minute = 22 * 60;
        config.quiet_end_minute = 7 * 60;
        assert!(is_quiet(22 * 60, &config));
        assert!(is_quiet(2 * 60, &config));
        assert!(!is_quiet(7 * 60, &config));
        assert!(!is_quiet(12 * 60, &config));

        config.quiet_start_minute = 9 * 60;
        config.quiet_end_minute = 17 * 60;
        assert!(!is_quiet(8 * 60, &config));
        assert!(is_quiet(9 * 60, &config));
        assert!(is_quiet(16 * 60 + 59, &config));
        assert!(!is_quiet(17 * 60, &config));
    }

    #[test]
    fn quiet_hours_off_or_equal_bounds_never_suppress() {
        let config = settings();
        assert!(!is_quiet(23 * 60, &config));
        let mut config = settings();
        config.quiet_hours_enabled = true;
        config.quiet_end_minute = config.quiet_start_minute;
        assert!(!is_quiet(config.quiet_start_minute, &config));
    }

    #[test]
    fn due_reminders_are_notified_or_skipped() {
        let mut config = settings();
        config.quiet_hours_enabled = true;
        let eye_due = interval(config.eye_interval_minutes);
        let move_wait = Duration::from_secs(60);
        assert_eq!(
            decide(&config, 12 * 60, false, false, eye_due, move_wait),
            (ReminderDecision::Notify, ReminderDecision::Wait)
        );
        assert_eq!(
            decide(&config, 12 * 60, true, false, eye_due, move_wait),
            (ReminderDecision::Skip, ReminderDecision::Wait)
        );
        assert_eq!(
            decide(&config, 23 * 60, false, false, eye_due, move_wait),
            (ReminderDecision::Skip, ReminderDecision::Wait)
        );
    }

    #[test]
    fn disabled_reminders_are_skipped_while_off() {
        let mut config = settings();
        config.enabled = false;
        config.move_enabled = false;
        assert_eq!(
            decide(&config, 12 * 60, false, false, Duration::MAX, Duration::MAX),
            (ReminderDecision::Skip, ReminderDecision::Skip)
        );
    }

    #[test]
    fn not_due_reminders_wait_even_when_gated() {
        let config = settings();
        assert_eq!(
            decide(&config, 12 * 60, true, true, Duration::ZERO, Duration::ZERO),
            (ReminderDecision::Wait, ReminderDecision::Wait)
        );
    }

    #[test]
    fn collision_shows_only_the_walk_and_restarts_both_countdowns() {
        assert_eq!(
            plan(status(Notify, Some(0)), status(Notify, Some(0))),
            TickPlan {
                show_eye: false,
                show_move: true,
                reset_eye: true,
                reset_move: true,
            }
        );
    }

    #[test]
    fn a_single_due_reminder_shows_only_its_own_notification() {
        // If the other break is outside the window it does not interfere.
        assert_eq!(
            plan(status(Notify, Some(0)), status(Wait, Some(600))),
            TickPlan {
                show_eye: true,
                show_move: false,
                reset_eye: true,
                reset_move: false,
            }
        );
        assert_eq!(
            plan(status(Wait, Some(1200)), status(Notify, Some(0))),
            TickPlan {
                show_eye: false,
                show_move: true,
                reset_eye: false,
                reset_move: true,
            }
        );
    }

    #[test]
    fn skipped_reminders_restart_without_notifying_and_waiting_ones_do_not() {
        assert_eq!(
            plan(status(Skip, None), status(Skip, None)),
            TickPlan {
                show_eye: false,
                show_move: false,
                reset_eye: true,
                reset_move: true,
            }
        );
        assert_eq!(
            plan(status(Wait, Some(1200)), status(Wait, Some(3600))),
            TickPlan {
                show_eye: false,
                show_move: false,
                reset_eye: false,
                reset_move: false,
            }
        );
        // A gated walk does not suppress a due eye break.
        assert_eq!(
            plan(status(Notify, Some(0)), status(Skip, None)),
            TickPlan {
                show_eye: true,
                show_move: false,
                reset_eye: true,
                reset_move: true,
            }
        );
    }

    #[test]
    fn near_simultaneous_breaks_show_only_the_longer_one() {
        // The eye break is due first, the walk one minute later: the eye is
        // skipped and re-anchored, while the walk keeps its clock and fires
        // on time.
        assert_eq!(
            plan(status(Notify, Some(0)), status(Wait, Some(60))),
            TickPlan {
                show_eye: false,
                show_move: false,
                reset_eye: true,
                reset_move: false,
            }
        );
        // The walk is due first, the eye one minute later: the walk shows, the
        // eye is re-anchored and cannot produce a second pop-up.
        assert_eq!(
            plan(status(Wait, Some(60)), status(Notify, Some(0))),
            TickPlan {
                show_eye: false,
                show_move: true,
                reset_eye: true,
                reset_move: true,
            }
        );
        // A shorter reminder that is merely coming up is suppressed early too.
        assert_eq!(
            plan(status(Wait, Some(60)), status(Wait, Some(120))),
            TickPlan {
                show_eye: false,
                show_move: false,
                reset_eye: true,
                reset_move: false,
            }
        );
    }

    #[test]
    fn the_winner_comes_from_the_configured_break_lengths() {
        // A long eye break beats a short walk, even though the walk is the
        // default winner. Ties still keep the walk.
        let eye_long = |eye, movement| plan_tick(eye, movement, 300, 60);
        assert_eq!(
            eye_long(status(Notify, Some(0)), status(Notify, Some(0))),
            TickPlan {
                show_eye: true,
                show_move: false,
                reset_eye: true,
                reset_move: true,
            }
        );
        assert_eq!(
            eye_long(status(Notify, Some(0)), status(Wait, Some(90))),
            TickPlan {
                show_eye: true,
                show_move: false,
                reset_eye: true,
                reset_move: true,
            }
        );
        assert_eq!(
            plan_tick(
                status(Notify, Some(0)),
                status(Notify, Some(0)),
                120,
                120
            ),
            TickPlan {
                show_eye: false,
                show_move: true,
                reset_eye: true,
                reset_move: true,
            }
        );
    }

    #[test]
    fn breaks_outside_the_two_minute_window_are_independent() {
        assert_eq!(
            plan(status(Notify, Some(0)), status(Wait, Some(121))),
            TickPlan {
                show_eye: true,
                show_move: false,
                reset_eye: true,
                reset_move: false,
            }
        );
        assert_eq!(
            plan(status(Wait, Some(121)), status(Notify, Some(0))),
            TickPlan {
                show_eye: false,
                show_move: true,
                reset_eye: false,
                reset_move: true,
            }
        );
    }

    #[test]
    fn a_short_interval_fires_after_one_interval_and_keeps_that_cadence() {
        // Regression: the old worker treated its deadline as a countdown
        // anchor, so a 2-minute reminder first fired at 4 minutes and then
        // only every 4 minutes.
        let mut config = settings();
        config.eye_interval_minutes = 2;
        config.move_enabled = false;
        let base = Instant::now();
        let mut eye_anchor = base;
        let mut move_anchor = base;
        let mut fires = Vec::new();

        for second in 1..=9 * 60 {
            let now = base + Duration::from_secs(second);
            let (plan, next_eye, next_move) =
                advance(&config, ctx(None), now, eye_anchor, move_anchor);
            eye_anchor = next_eye;
            move_anchor = next_move;
            if plan.show_eye {
                fires.push(second);
            }
        }

        assert_eq!(fires, vec![120, 240, 360, 480]);
    }

    #[test]
    fn reanchoring_defers_the_next_reminder_by_a_full_interval() {
        // A settings save or snooze resets both anchors to "now"; the next
        // reminder must still wait a full interval, not fire immediately.
        let mut config = settings();
        config.eye_interval_minutes = 2;
        config.move_enabled = false;
        let base = Instant::now();
        let reanchor = base + Duration::from_secs(60);
        let (plan, _, _) = advance(&config, ctx(None), reanchor, reanchor, reanchor);
        assert!(!plan.show_eye);
        let due = reanchor + interval(config.eye_interval_minutes);
        let (plan, _, _) = advance(&config, ctx(None), due, reanchor, reanchor);
        assert!(plan.show_eye);
    }

    #[test]
    fn near_colliding_intervals_produce_one_notification_per_cycle() {
        // Every other eye break would land a minute before a walk. With the
        // two-minute window the eye breaks are skipped and only the walk fires.
        let mut config = settings();
        config.eye_interval_minutes = 2;
        config.move_interval_minutes = 3;
        let base = Instant::now();
        let mut eye_anchor = base;
        let mut move_anchor = base;
        let mut fires = Vec::new();

        for second in 1..=7 * 60 {
            let now = base + Duration::from_secs(second);
            let (plan, next_eye, next_move) =
                advance(&config, ctx(None), now, eye_anchor, move_anchor);
            eye_anchor = next_eye;
            move_anchor = next_move;
            if plan.show_eye {
                fires.push((second, BreakKind::Eye));
            }
            if plan.show_move {
                fires.push((second, BreakKind::Move));
            }
        }

        assert_eq!(
            fires,
            vec![(180, BreakKind::Move), (360, BreakKind::Move)]
        );
    }

    #[test]
    fn countdown_text_uses_minutes_and_seconds() {
        assert_eq!(format_countdown(20), "0:20");
        assert_eq!(format_countdown(59), "0:59");
        assert_eq!(format_countdown(60), "1:00");
        assert_eq!(format_countdown(300), "5:00");
    }

    #[test]
    fn an_active_break_reports_time_left_and_expires_at_zero() {
        let active = break_from_parts(BREAK_EYE, 1_000, 980).unwrap();
        assert_eq!(active.kind, BreakKind::Eye);
        assert_eq!(active.remaining_seconds, 20);

        // An expired deadline reads as no break, so the tray never shows 0:00.
        assert_eq!(break_from_parts(BREAK_EYE, 1_000, 1_000), None);
        assert_eq!(break_from_parts(BREAK_EYE, 1_000, 1_001), None);
        assert_eq!(break_from_parts(BREAK_MOVE, 0, 0), None);
        assert_eq!(break_from_parts(BREAK_NONE, 1_000, 0), None);
    }

    #[test]
    fn a_shorter_break_does_not_interrupt_a_longer_countdown() {
        // A walk is showing 3:00 left when a 20-second eye break comes due.
        // The eye break must not take over the menu bar.
        let walking = Some(ActiveBreak {
            kind: BreakKind::Move,
            remaining_seconds: 180,
        });
        assert!(!break_can_replace(walking, 20));
        // Equal values also leave the break already on screen alone.
        assert!(!break_can_replace(walking, 180));
        // Nothing running: any break may start.
        assert!(break_can_replace(None, 20));
        // A genuinely longer break may supersede a short countdown.
        let resting_eyes = Some(ActiveBreak {
            kind: BreakKind::Eye,
            remaining_seconds: 5,
        });
        assert!(break_can_replace(resting_eyes, 300));
    }

    #[test]
    fn an_expired_break_does_not_block_the_next_one() {
        // Expired deadlines already read as "none", so the next break starts.
        assert!(break_can_replace(
            break_from_parts(BREAK_MOVE, 1_000, 1_000),
            20
        ));
    }

    #[test]
    fn an_active_walk_holds_the_eye_break_even_when_configured_longer() {
        // A walk owns the menu bar for its whole duration. A due eye reminder
        // must not fire or take over, even when its configured length exceeds
        // the time left on the walk: the walk has already rested the eyes.
        let mut config = settings();
        config.eye_interval_minutes = 1;
        config.eye_break_seconds = 900;
        let base = Instant::now();
        let now = base + Duration::from_secs(60);
        let walking = Some(ActiveBreak {
            kind: BreakKind::Move,
            remaining_seconds: 180,
        });
        let (plan, next_eye, next_move) = advance(&config, ctx(walking), now, base, base);
        assert!(!plan.show_eye);
        assert!(plan.reset_eye);
        assert_eq!(next_eye, now);
        // The walk itself is still waiting, so its anchor is untouched.
        assert!(!plan.show_move);
        assert_eq!(next_move, base);
    }

    #[test]
    fn the_eye_interval_starts_fresh_at_the_end_of_a_walk() {
        // Eye interval 5 min; a walk (modelled directly, so no second walk
        // competes near the eye break) runs from 10:00 to 15:00. The eye break
        // due at the walk's start is held; the next one arrives a full interval
        // after the last tick of the walk, not when the countdown reaches zero.
        let mut config = settings();
        config.eye_interval_minutes = 5;
        let base = Instant::now();
        let mut eye_anchor = base;
        let mut move_anchor = base;
        let mut fires = Vec::new();

        for second in 1..=20 * 60 {
            let now = base + Duration::from_secs(second);
            let active = ((600..900).contains(&second)).then(|| ActiveBreak {
                kind: BreakKind::Move,
                remaining_seconds: 900 - second,
            });
            let (plan, next_eye, next_move) =
                advance(&config, ctx(active), now, eye_anchor, move_anchor);
            eye_anchor = next_eye;
            move_anchor = next_move;
            if plan.show_eye {
                fires.push((second, BreakKind::Eye));
            }
            if plan.show_move {
                fires.push((second, BreakKind::Move));
            }
        }

        assert_eq!(fires, vec![(300, BreakKind::Eye), (1199, BreakKind::Eye)]);
    }

    #[test]
    fn the_eye_anchor_stays_fresh_throughout_a_walk() {
        // Clicking the countdown dismisses a walk outside the worker. Because
        // the eye anchor is re-anchored on every tick of the walk, it is already
        // fresh at dismissal: no eye break can land right afterwards.
        let config = settings();
        let base = Instant::now();
        let walk_start = base + Duration::from_secs(600);
        let mut eye_anchor = walk_start;
        let move_anchor = walk_start;
        for second in 601..900 {
            let now = base + Duration::from_secs(second);
            let active = Some(ActiveBreak {
                kind: BreakKind::Move,
                remaining_seconds: 900 - second,
            });
            let (plan, next_eye, _) = advance(&config, ctx(active), now, eye_anchor, move_anchor);
            assert!(!plan.show_eye);
            eye_anchor = next_eye;
            assert_eq!(eye_anchor, now);
        }
    }

    #[test]
    fn notification_text_uses_the_configured_break_lengths() {
        assert_eq!(
            eye_body(20),
            "Look about 20 feet away for 20 seconds, and blink a few times."
        );
        assert_eq!(
            move_body(1),
            "Stand up, stretch, and walk it off for 1 minute."
        );
        assert_eq!(
            move_body(5),
            "Stand up, stretch, and walk it off for 5 minutes."
        );
    }
}
