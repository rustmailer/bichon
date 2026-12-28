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
// along with this program. If not, see <http://www.gnu.org/licenses/>.

// Document-library export extension point.
//
// Community edition: UnavailableExporter — a `Documents` export is refused.
// Pro edition: the document library implements the trait and registers it at
// startup through `set_exporter`.
//
// Used in: crates/server/src/export/mod.rs

use std::collections::HashSet;
use std::io::Write;
use std::path::Path;
use std::sync::{LazyLock, RwLock};

use crate::export::DocumentsExportFilter;

/// Preview of what a document-library export would contain, restricted to the
/// authorized account scope.
#[derive(Debug, Clone, Default)]
pub struct DocumentsExportEstimate {
    /// Accounts with at least one visible document in the selection.
    pub account_ids: Vec<u64>,
    /// Number of library entries (documents) matched.
    pub entries: u64,
    /// Number of source files (one per visible occurrence).
    pub files: u64,
    /// Summed size of the source files in bytes.
    pub total_size: u64,
}

/// Result of running a document-library export.
#[derive(Debug, Clone, Default)]
pub struct DocumentsExportOutcome {
    /// Number of library entries (documents) in the export.
    pub entries: u64,
    /// Number of source files written to the artifact.
    pub exported: u64,
    /// Number of source files that could not be read and were skipped.
    pub failed: u64,
}

pub trait DocumentsExporter: Send + Sync {
    /// Estimate the selection within `scope`. `scope: None` means the caller
    /// holds the unscoped export permission (every account).
    fn preview(
        &self,
        scope: &Option<HashSet<u64>>,
        filter: &DocumentsExportFilter,
    ) -> Result<DocumentsExportEstimate, String>;

    /// Build the ZIP artifact at `dest` and append one JSON line per exported
    /// file to `manifest` (`account_id`, `envelope_id`, `content_hash`,
    /// `subject`, ...) so the export verification pass can re-check each file
    /// against the archive. `progress` receives `(processed, exported,
    /// failed)` after every file; `is_cancelled` is polled between files.
    #[allow(clippy::too_many_arguments)]
    fn run(
        &self,
        scope: &Option<HashSet<u64>>,
        filter: &DocumentsExportFilter,
        user: &str,
        dest: &Path,
        manifest: &mut dyn Write,
        progress: &dyn Fn(u64, u64, u64),
        is_cancelled: &dyn Fn() -> bool,
    ) -> Result<DocumentsExportOutcome, String>;
}

struct UnavailableExporter;

impl DocumentsExporter for UnavailableExporter {
    fn preview(
        &self,
        _scope: &Option<HashSet<u64>>,
        _filter: &DocumentsExportFilter,
    ) -> Result<DocumentsExportEstimate, String> {
        Err("Document library export is not available on this deployment.".into())
    }

    fn run(
        &self,
        _scope: &Option<HashSet<u64>>,
        _filter: &DocumentsExportFilter,
        _user: &str,
        _dest: &Path,
        _manifest: &mut dyn Write,
        _progress: &dyn Fn(u64, u64, u64),
        _is_cancelled: &dyn Fn() -> bool,
    ) -> Result<DocumentsExportOutcome, String> {
        Err("Document library export is not available on this deployment.".into())
    }
}

static EXPORTER: LazyLock<RwLock<Box<dyn DocumentsExporter>>> =
    LazyLock::new(|| RwLock::new(Box::new(UnavailableExporter)));

/// Called by Pro/Enterprise at startup to install the document-library
/// exporter.
pub fn set_exporter(exporter: Box<dyn DocumentsExporter>) {
    *EXPORTER.write().unwrap() = exporter;
}

pub fn preview(
    scope: &Option<HashSet<u64>>,
    filter: &DocumentsExportFilter,
) -> Result<DocumentsExportEstimate, String> {
    EXPORTER.read().unwrap().preview(scope, filter)
}

#[allow(clippy::too_many_arguments)]
pub fn run(
    scope: &Option<HashSet<u64>>,
    filter: &DocumentsExportFilter,
    user: &str,
    dest: &Path,
    manifest: &mut dyn Write,
    progress: &dyn Fn(u64, u64, u64),
    is_cancelled: &dyn Fn() -> bool,
) -> Result<DocumentsExportOutcome, String> {
    EXPORTER
        .read()
        .unwrap()
        .run(scope, filter, user, dest, manifest, progress, is_cancelled)
}
