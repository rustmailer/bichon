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
//
// Per-account data cleanup extension point.
//
// Community edition: no cleanup hooks are registered (account-owned data is
// already removed together with the account record).
// Pro edition: registers hooks that delete edition-specific per-account data
// (e.g. the document library) when an account is purged.
//
// Hooks run synchronously inside the account-deletion path after the mail
// index has been removed; they are fire-and-forget and must log their own
// errors.

use std::sync::{LazyLock, RwLock};

type CleanupFn = dyn Fn(u64) + Send + Sync;

static CLEANUP_HOOKS: LazyLock<RwLock<Vec<Box<CleanupFn>>>> =
    LazyLock::new(|| RwLock::new(Vec::new()));

/// Called by Pro/Enterprise at startup to register per-account cleanup logic.
pub fn register_cleanup(hook: impl Fn(u64) + Send + Sync + 'static) {
    CLEANUP_HOOKS.write().unwrap().push(Box::new(hook));
}

/// Invoked by bichon-core whenever an account is purged.
pub fn run_cleanups(account_id: u64) {
    let hooks = CLEANUP_HOOKS.read().unwrap();
    for hook in hooks.iter() {
        hook(account_id);
    }
}
