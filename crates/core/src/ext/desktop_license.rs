//! Desktop-edition licence plumbing shared between the desktop host and the
//! embedded server. Normal server builds never touch this: the default is
//! "not a desktop build".
//!
//! Bichon Desktop is free by default. A valid paid licence (or the built-in
//! 14-day Pro trial) just unlocks the Pro capabilities bundled into the
//! desktop product (MCP, attachment content search, document library, integrity
//! checks). There is no archive-wide read-only mode: community features keep
//! working forever.

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, RwLock};

/// Snapshot exposed to the desktop WebUI.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DesktopLicenseInfo {
    /// Hardware-derived machine code (64 hex chars) the user submits for
    /// offline licence issuance.
    pub machine_code: String,
    /// `free`, `trial`, or `pro`.
    pub plan: String,
    /// Whether Pro capabilities are unlocked (paid licence valid, or the
    /// trial is running). Pro data that already exists stays readable even
    /// when this is false.
    pub pro_active: bool,
    pub trial_days_remaining: Option<u32>,
    /// Informational: date the licence was issued with. Updates are included;
    /// this value no longer gates features or startup.
    pub updates_until: Option<i64>,
    /// Human-readable explanation when Pro is not active / on errors.
    pub message: Option<String>,
}

pub type ActivateHandler = fn(&str) -> Result<DesktopLicenseInfo, String>;

static INFO: LazyLock<RwLock<Option<DesktopLicenseInfo>>> = LazyLock::new(|| RwLock::new(None));
static ACTIVATE: LazyLock<RwLock<Option<ActivateHandler>>> = LazyLock::new(|| RwLock::new(None));
static PRO_ACTIVE: AtomicBool = AtomicBool::new(false);
static APP_VERSION: LazyLock<RwLock<Option<String>>> = LazyLock::new(|| RwLock::new(None));

/// Product version of the Bichon Desktop build, set by the desktop host. The
/// embedded server crate carries the shared server version, so the desktop
/// update check must report this value instead.
pub fn set_app_version(version: &str) {
    *APP_VERSION.write().unwrap() = Some(version.to_string());
}

pub fn app_version() -> Option<String> {
    APP_VERSION.read().unwrap().clone()
}

pub fn set_info(info: DesktopLicenseInfo) {
    PRO_ACTIVE.store(info.pro_active, Ordering::SeqCst);
    *INFO.write().unwrap() = Some(info);
}

pub fn get_info() -> Option<DesktopLicenseInfo> {
    INFO.read().unwrap().clone()
}

pub fn set_activate_handler(handler: ActivateHandler) {
    *ACTIVATE.write().unwrap() = Some(handler);
}

pub fn activate(key: &str) -> Result<DesktopLicenseInfo, String> {
    let handler = *ACTIVATE.read().unwrap();
    match handler {
        Some(handler) => match handler(key) {
            Ok(info) => {
                set_info(info.clone());
                Ok(info)
            }
            Err(e) => Err(e),
        },
        None => Err("Desktop licence activation is not available in this build.".to_string()),
    }
}

/// Whether Pro capabilities are unlocked in this desktop process. Always
/// false on normal server builds (no desktop licence info is ever set there).
pub fn is_pro_active() -> bool {
    PRO_ACTIVE.load(Ordering::SeqCst)
}
