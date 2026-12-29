//
// Copyright (c) 2025-2026 rustmailer.com (https://rustmailer.com)
//
// This file is part of the Bichon Email Archiving Project
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as
// published by the Free Software Foundation, either version 3 of the
// License, or (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <http://www.gnu.org/licenses/>.


use std::path::Path;

/// Free bytes available to the current user on the filesystem holding
/// `path`, or `None` if the query fails (path does not exist yet, unsupported
/// platform, ...).
pub fn available_space(path: &Path) -> Option<u64> {
    fs4::available_space(path).ok()
}

/// Free bytes on the filesystem holding `path`, or `u64::MAX` when the query
/// fails. Callers use this for optimistic preflight guards: an unknown figure
/// must never block an operation on a guess.
pub fn available_space_or_max(path: &Path) -> u64 {
    available_space(path).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_a_positive_amount_for_an_existing_directory() {
        let free = available_space(&std::env::temp_dir()).expect("temp dir must be queryable");
        assert!(free > 0, "expected non-zero free space, got {free}");
    }

    #[test]
    fn or_max_returns_the_query_result_when_it_succeeds() {
        // Do not compare two independent live statvfs reads: another process
        // can allocate a block between them on the same volume.
        let free = available_space_or_max(&std::env::temp_dir());
        assert_ne!(free, u64::MAX, "expected the real free-space reading, not the fallback sentinel");
        assert!(free > 0, "expected non-zero free space, got {free}");
    }

    /// On Unix `statvfs` needs the path to exist. (Windows resolves the
    /// containing volume from the path prefix even if the leaf is missing, so
    /// there is no portable "missing path" case to assert.)
    #[cfg(unix)]
    #[test]
    fn falls_back_to_max_when_the_path_cannot_be_queried() {
        let missing = std::env::temp_dir().join(format!(
            "bichon-disk-missing-{}-{}",
            std::process::id(),
            line!()
        ));
        assert_eq!(available_space(&missing), None);
        assert_eq!(available_space_or_max(&missing), u64::MAX);
    }
}
