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

//use poem_openapi::Object;
use chrono::{TimeZone, Utc};
use serde::{Deserialize, Serialize};

use crate::{bichon_version, error::BichonResult};

#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "web-api", derive(poem_openapi::Object))]
pub struct ReleaseNotification {
    /// Details of the latest release, if available. `None` if no release data is available.
    pub latest: Option<Release>,
    /// Indicates whether the latest release is newer than the current RustMailer service version.
    pub is_newer: bool,
    /// Optional error message if the release check failed (e.g., network or API issues).
    pub error_message: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "web-api", derive(poem_openapi::Object))]
pub struct Release {
    /// The tag name of the release (e.g., "v1.2.3").
    pub tag_name: String,
    /// The publication date of the release in string format (e.g., ISO 8601 format).
    pub published_at: String,
    /// The body of the release notes, typically in Markdown format.
    pub body: String,
    /// The URL to the release's web page (e.g., GitHub release page).
    pub html_url: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "web-api", derive(poem_openapi::Object))]
pub struct Notifications {
    pub release: ReleaseNotification,
    /// Operational alerts derived from local state (backup warnings, and
    /// future license/storage issues), shown in the WebUI notifications bell
    /// alongside the release check. Empty when nothing needs attention.
    #[serde(default)]
    pub alerts: Vec<SystemAlert>,
}

/// One alert shown to the admin in the notifications bell.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "web-api", derive(poem_openapi::Object))]
pub struct SystemAlert {
    /// Discriminator the UI uses to pick a label/icon (`"backup"`, ...).
    pub kind: String,
    /// `"warning"` (non-fatal, action recommended) or `"error"`.
    pub severity: String,
    /// Short one-line title.
    pub title: String,
    /// Longer human-readable detail.
    pub message: String,
}

/// GitHub repository the update check reads its latest release from.
///
/// Defaults to the community repository. Pro/Enterprise and Desktop are
/// published from `rustmailer/bichon-pro-release`; their server overrides this
/// at startup through [`set_release_repo`], so only the community build checks
/// the community repository.
static RELEASE_REPO: std::sync::OnceLock<(&'static str, &'static str)> =
    std::sync::OnceLock::new();

const DEFAULT_RELEASE_REPO: (&str, &str) = ("rustmailer", "bichon");

/// Override the repository used by the latest-release check.
///
/// Takes effect at most once per process; only the first call (the server
/// startup path) wins. Community never calls this and keeps the default.
pub fn set_release_repo(owner: &'static str, repo: &'static str) {
    let _ = RELEASE_REPO.set((owner, repo));
}

fn release_repo() -> (&'static str, &'static str) {
    RELEASE_REPO.get().copied().unwrap_or(DEFAULT_RELEASE_REPO)
}

/// Whether the product may contact GitHub for release information.
///
/// Defaults to `true` and can only be changed by the Pro/Enterprise server,
/// which exposes it as an administrator setting in the WebUI. The Community
/// build never calls [`set_updates_enabled`], so update checks cannot be
/// turned off there. When disabled, the server-side latest-release check and
/// the WebUI's GitHub star fetch are both skipped.
static UPDATES_ENABLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub fn updates_enabled() -> bool {
    UPDATES_ENABLED.load(std::sync::atomic::Ordering::Relaxed)
}

/// Override the update-check switch. Only the Pro/Enterprise server calls
/// this, from its persisted administrator setting.
pub fn set_updates_enabled(enabled: bool) {
    UPDATES_ENABLED.store(enabled, std::sync::atomic::Ordering::Relaxed);
}

pub async fn fetch_notifications() -> BichonResult<Notifications> {
    let release = if updates_enabled() {
        let current_version = bichon_version!();
        let (owner, repo) = release_repo();
        check_new_release(owner, repo, current_version).await
    } else {
        // Updates are disabled: report no release and, deliberately, no
        // error. The notification bell stays quiet instead of showing a
        // network failure the operator asked us not to cause.
        ReleaseNotification {
            latest: None,
            is_newer: false,
            error_message: None,
        }
    };
    Ok(Notifications {
        release,
        alerts: system_alerts(),
    })
}

/// Alerts derived from local state: the warnings and the error (a refused or
/// failed run) reported by the most recent backup run, plus the overdue check
/// for scheduled backups. Warnings flag e.g. a database that has grown large
/// enough to slow backups. The default administrator password is enforced at
/// login instead of shown here.
fn system_alerts() -> Vec<SystemAlert> {
    let state = crate::backup::manager::BACKUP_MANAGER.state();
    let mut alerts = backup_alerts(
        state.last_warnings,
        crate::backup::manager::BACKUP_MANAGER.last_error(),
    );
    // A failed run already produced an error above; the overdue check skips
    // that case. It exists for the case no failure was ever reported — the
    // process was down, or the scheduler never fired.
    if let Some(overdue) = crate::backup::schedule::overdue() {
        alerts.push(overdue_alert(&overdue));
    }
    alerts
}

/// Map a missed scheduled run to a bell alert. Pure so it is testable without
/// touching the process-global config or manager.
fn overdue_alert(overdue: &crate::backup::schedule::OverdueBackup) -> SystemAlert {
    let due = Utc.timestamp_millis_opt(overdue.due_at).single();
    let last = overdue
        .last_success_at
        .and_then(|at| Utc.timestamp_millis_opt(at).single());
    let message = match (last, due) {
        (Some(last), Some(due)) => format!(
            "No successful backup since {}. The '{}' schedule was due at {} UTC; \
             check that the service is running and the target is reachable, then \
             run a backup.",
            last.format("%Y-%m-%d %H:%M"),
            overdue.schedule,
            due.format("%Y-%m-%d %H:%M")
        ),
        (None, Some(due)) => format!(
            "No successful backup has been recorded since backups were configured. \
             The '{}' schedule was due at {} UTC; check the target and run a backup.",
            overdue.schedule,
            due.format("%Y-%m-%d %H:%M")
        ),
        _ => "A scheduled backup has not completed successfully. Check the service \
              and the target, then run a backup."
            .to_string(),
    };
    SystemAlert {
        kind: "backup".to_string(),
        severity: "error".to_string(),
        title: "Backup overdue".to_string(),
        message,
    }
}

/// Map the most recent backup run to bell alerts. Warnings are advisory;
/// an error means the run was refused or failed, which the operator must see
/// even if they never open the backup page (a mount-point guard can otherwise
/// leave the archive without a backup for weeks).
fn backup_alerts(warnings: Vec<String>, error: Option<String>) -> Vec<SystemAlert> {
    let mut alerts = warnings_to_alerts(warnings);
    if let Some(message) = error {
        alerts.push(SystemAlert {
            kind: "backup".to_string(),
            severity: "error".to_string(),
            title: "Backup failed".to_string(),
            message,
        });
    }
    alerts
}

/// Map backup-run warnings to notification alerts. Pure so it is testable
/// without touching the process-global manager state.
fn warnings_to_alerts(warnings: Vec<String>) -> Vec<SystemAlert> {
    warnings
        .into_iter()
        .map(|w| SystemAlert {
            kind: "backup".to_string(),
            severity: "warning".to_string(),
            title: "Backup warning".to_string(),
            message: w,
        })
        .collect()
}

async fn check_new_release(owner: &str, repo: &str, current_version: &str) -> ReleaseNotification {
    let url = format!(
        "https://api.github.com/repos/{}/{}/releases/latest",
        owner, repo
    );

    // Bounded, predictable egress: the update check is a single GET to a
    // fixed host. No redirects (a redirect could point anywhere), no system
    // proxy (traffic must not be routed through an operator's proxy), and
    // explicit timeouts so a stalled connection cannot hold the request.
    let client = match reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(5))
        .timeout(std::time::Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .build()
    {
        Ok(client) => client,
        Err(e) => {
            return ReleaseNotification {
                latest: None,
                is_newer: false,
                error_message: Some(format!("Failed to create HTTP client: {}", e)),
            }
        }
    };
    let response = match client
        .get(&url)
        .header("User-Agent", "reqwest")
        .send()
        .await
    {
        Ok(resp) => resp,
        Err(e) => {
            return ReleaseNotification {
                latest: None,
                is_newer: false,
                error_message: Some(format!("Failed to send request: {}", e)),
            }
        }
    };

    if response.status().is_success() {
        match response.json::<Release>().await {
            Ok(release) => {
                let is_newer = release.tag_name != current_version;
                ReleaseNotification {
                    latest: Some(release),
                    is_newer,
                    error_message: None,
                }
            }
            Err(e) => ReleaseNotification {
                latest: None,
                is_newer: false,
                error_message: Some(format!("Failed to parse response: {}", e)),
            },
        }
    } else {
        ReleaseNotification {
            latest: None,
            is_newer: false,
            error_message: Some(format!("Request failed with status: {}", response.status())),
        }
    }
}

#[cfg(test)]
mod test {
    use super::{backup_alerts, overdue_alert, release_repo, warnings_to_alerts};
    use crate::backup::schedule::OverdueBackup;

    #[test]
    fn default_release_repo_is_the_community_repository() {
        // Pro/Enterprise and Desktop override this at startup; the community
        // build never does and must keep checking rustmailer/bichon.
        assert_eq!(release_repo(), ("rustmailer", "bichon"));
    }

    #[test]
    fn backup_warnings_map_to_backup_alerts() {
        let alerts = warnings_to_alerts(vec!["audit database is 2048 MB".to_string()]);
        assert_eq!(alerts.len(), 1);
        let a = &alerts[0];
        assert_eq!(a.kind, "backup");
        assert_eq!(a.severity, "warning");
        assert!(a.message.contains("2048 MB"), "message must carry the detail");
    }

    #[test]
    fn empty_warnings_produce_no_alerts() {
        assert!(warnings_to_alerts(vec![]).is_empty());
    }

    #[test]
    fn a_backup_error_becomes_an_error_alert() {
        let alerts = backup_alerts(vec![], Some("local directory /backup is missing".into()));
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].kind, "backup");
        assert_eq!(alerts[0].severity, "error");
        assert!(alerts[0].message.contains("/backup"));
    }

    #[test]
    fn warnings_and_an_error_can_coexist() {
        let alerts = backup_alerts(
            vec!["audit database is 2048 MB".into()],
            Some("backup refused".into()),
        );
        assert_eq!(alerts.len(), 2);
        assert!(alerts.iter().any(|a| a.severity == "warning"));
        assert!(alerts.iter().any(|a| a.severity == "error"));
    }

    #[test]
    fn an_overdue_schedule_becomes_an_error_alert() {
        let overdue = OverdueBackup {
            due_at: 1_767_236_400_000,              // 2026-01-01 03:00 UTC
            last_success_at: Some(1_767_146_400_000), // 2025-12-31 02:00 UTC
            schedule: "0 0 3 * * *".to_string(),
        };
        let alert = overdue_alert(&overdue);
        assert_eq!(alert.kind, "backup");
        assert_eq!(alert.severity, "error");
        assert_eq!(alert.title, "Backup overdue");
        assert!(alert.message.contains("0 0 3 * * *"));
        assert!(alert.message.contains("No successful backup since"));
    }

    #[test]
    fn an_overdue_schedule_with_no_success_is_reported_as_such() {
        let overdue = OverdueBackup {
            due_at: 1_767_229_200_000,
            last_success_at: None,
            schedule: "0 0 3 * * *".to_string(),
        };
        let alert = overdue_alert(&overdue);
        assert!(alert
            .message
            .contains("No successful backup has been recorded"));
    }

    #[tokio::test]
    async fn test() {
        let current_version = crate::bichon_version!();
        println!("current_version: {}", crate::bichon_version!());
        let result =
            crate::version::check_new_release("rustmailer", "persistent-scheduler", current_version)
                .await;

        println!("{:#?}", result);
    }
}
