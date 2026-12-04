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

use crate::account::migration::AccountModel;
use crate::common::periodic::TaskHandle;
use crate::context::BichonTask;
use crate::oauth2::{refresh::OAuth2RefreshTask, task::OAuth2CleanTask};
use crate::store::tantivy::dedup::DedupTask;

pub struct PeriodicTasks {
    tasks: Vec<TaskHandle>,
}

impl PeriodicTasks {
    pub fn setup() -> Self {
        let mut tasks = Vec::new();
        tasks.push(OAuth2CleanTask::start());
        tasks.push(OAuth2RefreshTask::start());
        tasks.push(DedupTask::start());
        tasks.push(crate::archive::imap::cleanup::scheduler::start_scheduler());
        // One-shot, off the boot path: finish account deletions a previous
        // process left behind. The account record is removed last, so a record
        // still marked `deleting` means the purge was interrupted.
        tokio::spawn(async {
            if let Err(error) = AccountModel::resume_pending_deletions().await {
                tracing::error!(
                    "[CLEANUP_ACCOUNT_ERROR] failed to resume interrupted account deletions: {:#?}",
                    error
                );
            }
        });
        Self { tasks }
    }

    pub async fn shutdown(self) {
        for handle in self.tasks {
            handle.stop().await;
        }
    }
}
