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

//! Owner-only permissions for files that hold credentials, deployment
//! identifiers or a license.
//!
//! Bichon normally runs as a single service user, but the data root is often a
//! bind mount, a backup snapshot or a volume shared with tooling. Relying on
//! the ambient umask leaves `license.txt`, `instance-id` and the memdb snapshot
//! readable by every local account. These helpers are intentionally best-effort:
//! a filesystem or platform that cannot express the mode (notably Windows ACLs)
//! must not stop the server from starting.

use std::io;
use std::path::Path;

/// Set `0600` on `path` where the platform supports POSIX modes.
#[cfg(unix)]
pub fn restrict_to_owner(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
}

/// No-op on platforms where the mode is not meaningful. Windows deployments
/// should protect the data directory with ACLs or a dedicated service account.
#[cfg(not(unix))]
pub fn restrict_to_owner(_path: &Path) -> io::Result<()> {
    Ok(())
}

/// Open a file that must be owner-only, creating it with `0600` when the
/// platform supports it. Existing files are tightened as well, so an install
/// created by an older build is corrected on the next write.
///
/// `append = false` truncates; `append = true` appends.
pub fn open_private(path: &Path, append: bool) -> io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true);
    if append {
        options.append(true);
    } else {
        options.truncate(true);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options.open(path)?;
    // `mode` only applies when the file is created; tighten an existing one.
    let _ = restrict_to_owner(path);
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn open_private_creates_and_appends() {
        let dir = std::env::temp_dir().join(format!(
            "bichon-private-fs-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("secret.txt");

        let mut first = open_private(&path, false).unwrap();
        first.write_all(b"one").unwrap();
        drop(first);

        let mut second = open_private(&path, true).unwrap();
        second.write_all(b"two").unwrap();
        drop(second);

        assert_eq!(std::fs::read_to_string(&path).unwrap(), "onetwo");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "expected owner-only mode, got {mode:o}");
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
