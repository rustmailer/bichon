//
// Copyright (c) 2025-2026 rustmailer.com (https://rustmailer.com)
//
// This file is part of the Bichon Email Archiving Project
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <http://www.gnu.org/licenses/>.

//! Scheduled backups.
//!
//! A [`PeriodicTask`] ticks every 60s and fires a run when the cron
//! expression in the configured schedule (`backup.schedule`) matches. The same "next occurrence
//! after the last trigger, and it is already in the past" test used by the
//! IMAP download scheduler ([`crate::archive::imap::download`]) drives the
//! decision, so a slot missed while the process was busy (e.g. during a long
//! backup window) is caught up on once the window closes.
//!
//! `LAST_TRIGGER_AT` starts at process start rather than epoch, so a server
//! that comes up *after* today's slot does not fire a backup immediately on
//! the first tick; slots that already passed while the process was down are
//! not backfilled.

use std::str::FromStr;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use chrono::{TimeZone, Utc};
use cron::Schedule;

use crate::backup::config;
use crate::backup::gate::WRITE_GATE;
use crate::backup::manager::{self, BackupTrigger};
use crate::common::periodic::PeriodicTask;
use crate::error::BichonResult;
use crate::utc_now;
use tracing::{info, warn};

const SCHEDULE_TICK: Duration = Duration::from_secs(60);

/// UTC millis of the last scheduled instant we fired for. See module docs for
/// the process-start initialization rationale.
static LAST_TRIGGER_AT: AtomicI64 = AtomicI64::new(0);

/// Start the scheduled backup task (a no-op when backups are disabled — the
/// tick checks the setting and simply does nothing). The returned handle is
/// dropped intentionally: the loop self-terminates on the shared shutdown
/// signal, matching the retention scheduler.
pub fn start_scheduler() {
    LAST_TRIGGER_AT.store(utc_now!(), Ordering::Release);
    info!("backup: scheduler started ({}s tick)", SCHEDULE_TICK.as_secs());
    let task = PeriodicTask::new("backup-scheduler");
    task.start(
        |_param: Option<u64>| Box::pin(async move { scheduler_tick().await }),
        None,
        SCHEDULE_TICK,
        false,
        false,
    );
}

async fn scheduler_tick() -> BichonResult<()> {
    if !config::enabled() {
        return Ok(());
    }
    // A run is already underway (gate paused) — leave the slot for the next
    // tick after the window closes, which the catch-up logic will pick up.
    if WRITE_GATE.is_paused() {
        return Ok(());
    }
    let schedule_str = config::schedule();
    let last = LAST_TRIGGER_AT.load(Ordering::Acquire);
    if should_trigger_schedule(&schedule_str, last) {
        LAST_TRIGGER_AT.store(utc_now!(), Ordering::Release);
        if let Err(e) = manager::request_run(BackupTrigger::Schedule) {
            // The scheduled path has no caller to report to: record the
            // refusal as a failed run so the bell and the error log show it.
            let message = format!("backup: scheduled run rejected: {e}");
            warn!("{message}");
            manager::BACKUP_MANAGER.record_rejected("schedule", &message);
        }
    }
    Ok(())
}

/// True when a scheduled instant falls strictly between `last_trigger_at`
/// (UTC millis) and now — i.e. the slot came due and has not been fired for.
fn should_trigger_schedule(schedule_str: &str, last_trigger_at: i64) -> bool {
    // An empty expression is the WebUI's "Manual" preset — the "no schedule,
    // manual runs only" setting `config::validate` accepts — so it is checked
    // before parsing. Without this the 60s tick would warn about a deliberate
    // configuration on every pass.
    if schedule_str.trim().is_empty() {
        return false;
    }
    let schedule = match Schedule::from_str(schedule_str) {
        Ok(s) => s,
        Err(e) => {
            warn!(
                "backup: invalid cron expression '{schedule_str}', no scheduled backups: {e}"
            );
            return false;
        }
    };
    let last_utc = match Utc.timestamp_millis_opt(last_trigger_at) {
        chrono::LocalResult::Single(dt) => dt,
        _ => {
            warn!("backup: invalid last_trigger_at timestamp: {last_trigger_at}");
            return false;
        }
    };
    let now = Utc::now();
    schedule.after(&last_utc).next().map_or(false, |next| next <= now)
}

/// Next occurrence of the cron schedule after now, as an RFC 3339 string.
/// `None` when the expression is invalid. Used by the status API / UI to show
/// when the next backup is due.
pub fn next_run(schedule_str: &str) -> Option<String> {
    let schedule = Schedule::from_str(schedule_str).ok()?;
    schedule.after(&Utc::now()).next().map(|dt| dt.to_rfc3339())
}

/// Grace after a scheduled occurrence before a missing success counts as
/// overdue. Long enough for a run that starts on time and takes hours; short
/// enough that a daily schedule still raises the alarm the same day.
pub const OVERDUE_GRACE_MS: i64 = 6 * 60 * 60 * 1000;

/// A scheduled run that should have produced a successful backup but did not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OverdueBackup {
    /// UTC millis of the first scheduled occurrence after the last success
    /// (or after the configuration was saved) that went by without one.
    pub due_at: i64,
    /// UTC millis of the last successful run, `None` if none was ever
    /// recorded for the current target.
    pub last_success_at: Option<i64>,
    /// The cron expression in force, for the alert text.
    pub schedule: String,
}

/// The scheduled occurrence missing a success, if `now` is past it plus
/// [`OVERDUE_GRACE_MS`].
///
/// `anchor_millis` is the later of the last success and the configuration
/// save (see [`overdue`]). The first occurrence after the anchor is the first
/// run that should have succeeded.
fn overdue_due_at(schedule_str: &str, anchor_millis: i64, now_millis: i64) -> Option<i64> {
    let schedule = Schedule::from_str(schedule_str.trim()).ok()?;
    let anchor = Utc.timestamp_millis_opt(anchor_millis).single()?;
    let due_millis = schedule.after(&anchor).next()?.timestamp_millis();
    (now_millis >= due_millis.saturating_add(OVERDUE_GRACE_MS)).then_some(due_millis)
}

/// Overdue state for the configured schedule, if the operator should be told.
///
/// Suppressed while a run is in progress (a long run legitimately delays the
/// next success) and when the most recent run already failed — that failure
/// alert covers the same ground, and it is read back from the persisted run
/// history after a restart. This then fires when no failure was ever
/// recorded: the scheduler never fired, or the process was down after a
/// successful run — exactly the "no backup for two weeks and nothing warned
/// me" case.
pub fn overdue() -> Option<OverdueBackup> {
    if !config::enabled() {
        return None;
    }
    if manager::BACKUP_MANAGER.state().running
        || manager::BACKUP_MANAGER.last_error().is_some()
    {
        return None;
    }
    let schedule = config::schedule();
    let last_success_at = manager::BACKUP_MANAGER.last_success_at();
    // The expectation starts at the later of the last success and the last
    // save: with no success yet that dates it from configuration (no alert on
    // a fresh install), and a schedule change — even to a less frequent one —
    // does not instantly look overdue against an old success.
    let anchor = match (last_success_at, config::saved_at()) {
        (Some(success), Some(saved)) => Some(success.max(saved)),
        (Some(success), None) => Some(success),
        (None, Some(saved)) => Some(saved),
        (None, None) => None,
    }?;
    let due_at = overdue_due_at(&schedule, anchor, utc_now!())?;
    Some(OverdueBackup {
        due_at,
        last_success_at,
        schedule,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Timelike;

    #[test]
    fn cron_every_minute_triggers_after_a_minute_passes() {
        // "0 * * * * *" = every minute at second 0. last trigger 90s ago → the
        // minute boundary has passed → trigger.
        let now = Utc::now();
        let last = now.timestamp_millis() - 90_000;
        assert!(should_trigger_schedule("0 * * * * *", last));
    }

    #[test]
    fn cron_daily_triggers_when_the_slot_was_missed_while_running() {
        // Last trigger 25h ago → today's slot has already passed → trigger
        // (catch-up semantics, matching the IMAP scheduler).
        let now = Utc::now();
        let last = now.timestamp_millis() - 25 * 60 * 60 * 1000;
        assert!(should_trigger_schedule("0 0 3 * * *", last));
    }

    #[test]
    fn cron_does_not_trigger_twice_for_the_same_slot() {
        // Last trigger *after* the slot (e.g. set to "now" when the run
        // started) → the next occurrence is in the future → no trigger.
        let now = Utc::now();
        assert!(!should_trigger_schedule("0 0 3 * * *", now.timestamp_millis()));
    }

    #[test]
    fn cron_future_slot_does_not_trigger() {
        // A slot that is 2h in the future (whatever the clock says) must not
        // trigger when the last trigger was "now".
        let now = Utc::now();
        let future = now + chrono::Duration::hours(2);
        let spec = format!("{} {} * * *", future.minute(), future.hour());
        assert!(!should_trigger_schedule(&spec, now.timestamp_millis()));
    }

    #[test]
    fn cron_invalid_expression_never_triggers() {
        assert!(!should_trigger_schedule("not a cron", utc_now!()));
    }

    /// An empty schedule is the WebUI's "Manual" preset rather than a mistake:
    /// it must never fire, and it must not be reported as invalid either —
    /// this runs on every 60s tick, so a warning here would repeat forever for
    /// a configuration the user chose on purpose.
    #[test]
    fn empty_schedule_means_manual_only() {
        assert!(!should_trigger_schedule("", utc_now!()));
        assert!(!should_trigger_schedule("   ", utc_now!()));
    }

    #[test]
    fn overdue_fires_only_after_the_grace() {
        // Success at 02:00 with a daily 03:00 schedule → the next run is due
        // at 03:00 and counts as missed once the grace has elapsed.
        let anchor = Utc
            .with_ymd_and_hms(2026, 1, 1, 2, 0, 0)
            .unwrap()
            .timestamp_millis();
        let due = Utc
            .with_ymd_and_hms(2026, 1, 1, 3, 0, 0)
            .unwrap()
            .timestamp_millis();
        assert_eq!(
            overdue_due_at("0 0 3 * * *", anchor, due + OVERDUE_GRACE_MS - 1),
            None
        );
        assert_eq!(
            overdue_due_at("0 0 3 * * *", anchor, due + OVERDUE_GRACE_MS),
            Some(due)
        );
    }

    #[test]
    fn a_success_after_the_slot_moves_the_due_date_forward() {
        // Success at 03:10, after today's 03:00 slot: today's run happened, so
        // the first expectable miss is tomorrow's slot, not today's.
        let anchor = Utc
            .with_ymd_and_hms(2026, 1, 1, 3, 10, 0)
            .unwrap()
            .timestamp_millis();
        let tomorrow = Utc
            .with_ymd_and_hms(2026, 1, 2, 3, 0, 0)
            .unwrap()
            .timestamp_millis();
        let noon = Utc
            .with_ymd_and_hms(2026, 1, 1, 12, 0, 0)
            .unwrap()
            .timestamp_millis();
        assert_eq!(overdue_due_at("0 0 3 * * *", anchor, noon), None);
        assert_eq!(
            overdue_due_at("0 0 3 * * *", anchor, tomorrow + OVERDUE_GRACE_MS),
            Some(tomorrow)
        );
    }

    #[test]
    fn manual_or_invalid_schedule_is_never_overdue() {
        let anchor = Utc
            .with_ymd_and_hms(2026, 1, 1, 0, 0, 0)
            .unwrap()
            .timestamp_millis();
        let a_year_later = anchor + 365 * 24 * 60 * 60 * 1000;
        assert_eq!(overdue_due_at("", anchor, a_year_later), None);
        assert_eq!(overdue_due_at("   ", anchor, a_year_later), None);
        assert_eq!(overdue_due_at("not a cron", anchor, a_year_later), None);
    }
}
