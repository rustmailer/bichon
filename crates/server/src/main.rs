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

use bichon_core::error::BichonResult;

// glibc malloc and mimalloc keep memory freed by import, sync and indexing
// threads, so RSS stays near its peak (#459). jemalloc with background purging
// hands that memory back to the OS a few seconds after use. jemalloc does not
// build on MSVC, so Windows keeps mimalloc.
//
// aarch64 Linux release builds set JEMALLOC_SYS_WITH_LG_PAGE=14 at compile
// time. That gives jemalloc a 16 KiB internal page, which also works on 4K
// aarch64 kernels; a 4K build aborts on 16K-page kernels such as Raspberry Pi
// OS. See crates/server/Cargo.toml and the release workflow.
#[cfg(target_env = "msvc")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[cfg(not(target_env = "msvc"))]
#[global_allocator]
static GLOBAL: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;

#[cfg(not(target_env = "msvc"))]
#[allow(non_upper_case_globals)]
#[export_name = "_rjem_malloc_conf"]
pub static malloc_conf: &[u8] = b"background_thread:true,dirty_decay_ms:5000,muzzy_decay_ms:5000\0";

#[tokio::main]
async fn main() -> BichonResult<()> {
    bichon_server::run().await
}
