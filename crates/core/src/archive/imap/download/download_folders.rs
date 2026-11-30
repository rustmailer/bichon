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

use std::collections::BTreeSet;

use crate::{
    decode_mailbox_name, encode_mailbox_name, raise_error,
    {
        account::{
            migration::{AccountModel, AccountType, REMOTE_CLEANUP_FOLDER},
            state::DownloadState,
        },
        archive::imap::mailbox::{AttributeEnum, MailBox},
        archive::imap::mailbox_cache,
        error::{code::ErrorCode, BichonResult},
        imap::{
            executor::{poll_with_stall_reports, ImapExecutor, STALL_REPORT_INTERVAL},
            session::SessionStream,
        },
        mailbox::list::convert_names_to_mailboxes,
    },
};
use async_imap::{types::Name, Session};
use tokio_util::sync::CancellationToken;
use tracing::{debug, info, warn};

pub async fn get_download_folders(
    account: &AccountModel,
    session: &mut Session<Box<dyn SessionStream>>,
    token: &CancellationToken,
) -> BichonResult<Vec<MailBox>> {
    assert_eq!(account.account_type, AccountType::IMAP);
    // A large account can make `LIST *` take a while; keep the status card
    // informed instead of leaving the round silent. The token makes the wait
    // cancellable without dropping and rebuilding the command future.
    let account_id = account.id;
    let listing = ImapExecutor::list_all_mailboxes(session);
    let names = match poll_with_stall_reports(listing, STALL_REPORT_INTERVAL, token, |stall_secs| {
        let _ = DownloadState::update_session_message(
            account_id,
            format!("Listing mailboxes… IMAP server silent for {stall_secs}s"),
        );
    })
    .await
    {
        Some(result) => result?,
        None => {
            return Err(raise_error!(
                "Mailbox listing cancelled".to_string(),
                ErrorCode::InternalError
            ))
        }
    };
    if names.is_empty() {
        warn!(
            "Account {}: No mailboxes returned from IMAP server.",
            account.id
        );
        return Err(raise_error!(format!(
            "No mailboxes returned from IMAP server for account {}. This is unexpected and may indicate an issue with the IMAP server.",
            &account.id
        ), ErrorCode::ImapUnexpectedResult));
    }
    let mailboxes: Vec<(MailBox, Name)> = names.into_iter().map(|n| ((&n).into(), n)).collect();

    for (mailbox, _) in &mailboxes {
        debug!(
            "[MAILBOX DEBUG] Account {}: mailbox='{}', attributes={:?}",
            account.id, mailbox.name, mailbox.attributes
        );
    }

    let is_noselect = |mailbox: &MailBox| {
        mailbox
            .attributes
            .iter()
            .any(|attr| matches!(attr.attr, AttributeEnum::NoSelect))
    };

    // bichon_auto_created_trash is Bichon-owned cleanup output. It must never
    // be a download source, even if a user added it to the subscription list.
    let is_cleanup_destination =
        |mailbox: &MailBox| mailbox.name.eq_ignore_ascii_case(REMOTE_CLEANUP_FOLDER);

    let is_default_mailbox = |mailbox: &MailBox| {
        mailbox.name.eq_ignore_ascii_case("INBOX")
            || mailbox
                .attributes
                .iter()
                .any(|attr| matches!(attr.attr, AttributeEnum::Sent))
    };

    // The set `get_download_folders` falls back to when the account has no
    // explicit selection. Auto-add uses it as its baseline so an account that
    // never picked folders does not lose INBOX/Sent when a new folder is
    // appended (see `detect_mailbox_changes`).
    let default_folders: Vec<String> = mailboxes
        .iter()
        .filter(|(mailbox, _)| {
            !is_noselect(mailbox) && !is_cleanup_destination(mailbox) && is_default_mailbox(mailbox)
        })
        .map(|(mailbox, _)| mailbox.name.clone())
        .collect();

    detect_mailbox_changes(
        account,
        mailboxes.iter().map(|(m, _)| m.name.clone()).collect(),
        &default_folders,
    )
    .await?;
    let account = AccountModel::get(account.id)?;
    let subscribed = &account.download_folders.unwrap_or_default();

    let mut matched_mailboxes: Vec<&Name> = if !subscribed.is_empty() {
        mailboxes
            .iter()
            .filter(|(mailbox, _)| {
                subscribed.contains(&mailbox.name)
                    && !is_noselect(mailbox)
                    && !is_cleanup_destination(mailbox)
            })
            .map(|(_, name)| name)
            .collect()
    } else {
        Vec::new()
    };

    if matched_mailboxes.is_empty() {
        matched_mailboxes = mailboxes
            .iter()
            .filter(|(mailbox, _)| {
                !is_noselect(mailbox)
                    && !is_cleanup_destination(mailbox)
                    && is_default_mailbox(mailbox)
            })
            .map(|(_, name)| name)
            .collect();

        debug!(
            "[MAILBOX DEBUG] Account {}: matched_mailboxes (default selection) = {:?}",
            account.id,
            matched_mailboxes
                .iter()
                .map(|n| decode_mailbox_name!(n.name().to_string()))
                .collect::<Vec<_>>()
        );

        if !matched_mailboxes.is_empty() {
            let sync_folders: Vec<String> = matched_mailboxes
                .iter()
                .map(|n| decode_mailbox_name!(n.name().to_string()))
                .collect();
            AccountModel::update_download_folders(account.id, sync_folders)?;
        } else {
            warn!(
                "Account {}: No subscribed mailboxes found. This is unexpected — IMAP server should at least provide INBOX.",
                account.id
            );
            return Err(raise_error!(format!(
                "No subscribed mailboxes found for account {}. This is unexpected — IMAP server should at least provide INBOX.",
                &account.id
            ), ErrorCode::ImapUnexpectedResult));
        }
    }
    convert_names_to_mailboxes(account.id, session, matched_mailboxes).await
}

pub async fn detect_mailbox_changes(
    account: &AccountModel,
    all_names: BTreeSet<String>,
    default_folders: &[String],
) -> BichonResult<()> {
    if account.known_folders.is_none() {
        // First time sync: just save without comparing
        AccountModel::update_known_folders(account.id, all_names)?;
        return Ok(());
    }
    let known_folders = account.known_folders.clone().unwrap_or_default();
    // Compute differences
    let new_folders: Vec<String> = all_names
        .difference(&known_folders)
        .filter(|name| !name.eq_ignore_ascii_case(REMOTE_CLEANUP_FOLDER))
        .cloned()
        .collect();
    let mut deleted_folders: Vec<String> = known_folders.difference(&all_names).cloned().collect();

    // A folder disappearing from a LIST response is not proof that it was
    // deleted: async-imap ends a listing stream without an error on a tagged
    // NO/BAD, on EOF before the tagged completion, and on a session whose read
    // side died after an earlier parse failure (#439). Pruning from
    // `download_folders` is persisted, so a truncated listing would silently
    // stop archiving those folders even after a retry re-lists them (they
    // would come back as "new" and auto-add is off by default). Ask the
    // server about each candidate on a fresh connection first.
    if !deleted_folders.is_empty() {
        match confirm_missing_folders(account.id, &deleted_folders).await? {
            Some(confirmed) => deleted_folders = confirmed,
            // The listing is not trustworthy. Leave both `download_folders`
            // and `known_folders` untouched so the next round can re-evaluate.
            None => return Ok(()),
        }
    }

    let has_changes = !new_folders.is_empty() || !deleted_folders.is_empty();
    let download_folders = account.download_folders.as_deref().unwrap_or_default();
    // Handle deleted folders in sync_folders
    if !deleted_folders.is_empty() {
        // Check if any deleted folders are in sync_folders
        let remaining_sync_folders: Vec<String> = download_folders
            .iter()
            .filter(|folder| !deleted_folders.contains(folder))
            .cloned()
            .collect();

        // If sync_folders changed, update them
        if remaining_sync_folders.len() != download_folders.len() {
            let removed_count = download_folders.len() - remaining_sync_folders.len();
            info!(
                "Account {}: Removed {} deleted folders from sync_folders",
                account.id, removed_count
            );
            // Note: When all subscribed folders are deleted (remaining_sync_folders empty),
            // the system's default behavior is to automatically fall back to syncing
            // only the default folders (INBOX and Sent) in subsequent operations
            AccountModel::update_download_folders(account.id, remaining_sync_folders)?;
        }

        info!(
            "Account {}: Folders deleted: {:?}",
            account.id, deleted_folders
        );
    }

    // Fire events for new folders if needed
    if !new_folders.is_empty() {
        info!(
            "Account {}: New folders detected: {:?}",
            account.id, new_folders
        );
        if account.auto_download_new_mailboxes.unwrap_or(false) {
            // Baseline: the account's explicit selection. When it never chose
            // one (`None` or empty), use the same defaults the fallback in
            // `get_download_folders` persists — otherwise the append would
            // write a list of new folders only, which is non-empty and would
            // suppress that fallback, silently dropping INBOX/Sent.
            let baseline: &[String] = if download_folders.is_empty() {
                default_folders
            } else {
                download_folders
            };
            let mut updated: Vec<String> = baseline.to_vec();
            updated.extend(new_folders.iter().cloned());
            AccountModel::update_download_folders(account.id, updated)?;
            info!(
                "Account {}: Auto-added {} new folders to download list",
                account.id,
                new_folders.len()
            );
        }
    }

    // Update known folders only if there were changes
    if has_changes {
        AccountModel::update_known_folders(account.id, all_names)?;
        mailbox_cache::invalidate(account.id).await;
    }
    Ok(())
}

/// What a direct probe says about one mailbox name.
enum Probe {
    /// The server positively proved the mailbox exists.
    Present,
    /// The server positively said it does not exist (`NO ... NONEXISTENT`).
    Missing,
    /// No trustworthy answer: throttled, truncated, or a "successful" reply
    /// with no metadata because the session's read side already died (#439).
    Unknown,
}

/// Whether an IMAP failure is the server saying the mailbox does not exist.
///
/// Only a tagged `NO` carrying the `NONEXISTENT` response code proves absence;
/// a throttling `NO`, a `BAD`, or a lost connection must not be read as one.
fn is_nonexistent_error(error: &async_imap::error::Error) -> bool {
    matches!(
        error,
        async_imap::error::Error::No(text)
            if text.to_ascii_uppercase().contains("NONEXISTENT")
    )
}

/// Ask the server whether one mailbox still exists.
///
/// STATUS is the primary probe because it also works for `\NoSelect` folders.
/// Some servers (notably Tencent) answer STATUS under a mailbox alias without
/// metadata, so fall back to EXAMINE the same way `mailbox_metadata` does for
/// discovery. A reply with no UIDVALIDITY means we cannot tell "missing" from
/// "the session is broken", so it is `Unknown`, never `Missing`.
async fn probe_mailbox(
    session: &mut Session<Box<dyn SessionStream>>,
    encoded_name: &str,
) -> Probe {
    match session.status(encoded_name, "(UIDVALIDITY)").await {
        Ok(status) if status.uid_validity.is_some_and(|uid| uid != 0) => Probe::Present,
        Ok(_) => match session.examine(encoded_name).await {
            Ok(mailbox) if mailbox.uid_validity.is_some_and(|uid| uid != 0) => Probe::Present,
            Ok(_) => Probe::Unknown,
            Err(error) if is_nonexistent_error(&error) => Probe::Missing,
            Err(_) => Probe::Unknown,
        },
        Err(error) if is_nonexistent_error(&error) => Probe::Missing,
        Err(_) => Probe::Unknown,
    }
}

/// Verify the folders a listing claims are gone, on a fresh connection.
///
/// Returns `Some(confirmed)` only when every candidate was positively proven
/// missing. A single `Present` (the listing was truncated) or `Unknown` (the
/// probe could not be trusted) makes the listing untrustworthy, so the caller
/// must not persist any change from this round.
async fn confirm_missing_folders(
    account_id: u64,
    candidates: &[String],
) -> BichonResult<Option<Vec<String>>> {
    if candidates.is_empty() {
        return Ok(Some(Vec::new()));
    }
    // #437: names that need quoted-string escaping are double-escaped by the
    // IMAP stack (imap-proto keeps the escape, async-imap adds another), so
    // STATUS reports NONEXISTENT for a folder that exists. Never treat such a
    // name as deletion evidence until the upstream parser fix ships.
    if let Some(name) = candidates
        .iter()
        .find(|name| name.contains('"') || name.contains('\\'))
    {
        warn!(
            "Account {}: skipping folder-change detection: '{}' needs quoted-string escaping and cannot be verified (#437)",
            account_id, name
        );
        return Ok(None);
    }

    let mut session = ImapExecutor::create_connection(account_id).await?;
    let mut confirmed = Vec::with_capacity(candidates.len());
    let mut trustworthy = true;
    for name in candidates {
        match probe_mailbox(&mut session, &encode_mailbox_name!(name)).await {
            Probe::Missing => confirmed.push(name.clone()),
            Probe::Present => {
                warn!(
                    "Account {}: '{}' is absent from the LIST but still exists on the server; treating the listing as truncated (#439)",
                    account_id, name
                );
                trustworthy = false;
                break;
            }
            Probe::Unknown => {
                warn!(
                    "Account {}: could not verify whether '{}' still exists; skipping folder-change detection this round (#439)",
                    account_id, name
                );
                trustworthy = false;
                break;
            }
        }
    }
    session.logout().await.ok();
    Ok(trustworthy.then_some(confirmed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::account::entity::{AuthConfig, AuthType, Encryption, ImapConfig};
    use crate::account::payload::AccountCreateRequest;
    use crate::database::{insert_impl, manager::DB_MANAGER};
    use crate::imap::mock_server::{
        status_response, MockImapServer, MockImapServerHandle,
    };
    use crate::settings::{cli::SETTINGS, dir::DATA_DIR_MANAGER};
    use std::sync::Once;
    use std::time::Duration;
    use tokio_io_timeout::TimeoutStream;

    /// DB-backed tests in this binary share one on-disk root (the global
    /// statics freeze on first deref), so assertions are scoped to the account
    /// each test creates.
    static TEST_ENV: Once = Once::new();

    fn init_test_env() {
        TEST_ENV.call_once(|| {
            let root = crate::test_support::unique_test_root("bichon-core-test");
            std::env::set_var("BICHON_ROOT_DIR", &root);
            std::env::set_var("BICHON_ENCRYPT_PASSWORD", "test-password");
            let _ = &*SETTINGS;
            let _ = &*DATA_DIR_MANAGER;
            let _ = &*DB_MANAGER;
        });
    }

    fn insert_imap_account(
        email: &str,
        download_folders: Option<Vec<String>>,
        known_folders: &[&str],
        auto_add: bool,
    ) -> AccountModel {
        let mut account = AccountModel::new(
            1,
            AccountCreateRequest {
                email: email.to_string(),
                enabled: true,
                account_type: AccountType::IMAP,
                auto_download_new_mailboxes: Some(auto_add),
                ..Default::default()
            },
        )
        .unwrap();
        account.download_folders = download_folders;
        account.known_folders = Some(known_folders.iter().map(|s| s.to_string()).collect());
        insert_impl(DB_MANAGER.db(), account.clone()).unwrap();
        account
    }

    fn names(items: &[&str]) -> BTreeSet<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    /// Like [`insert_imap_account`], but pointing at a running mock server so
    /// `confirm_missing_folders` can open its verification connection.
    fn insert_imap_account_with_server(
        email: &str,
        download_folders: Option<Vec<String>>,
        known_folders: &[&str],
        auto_add: bool,
        handle: &MockImapServerHandle,
    ) -> AccountModel {
        let mut account = AccountModel::new(
            1,
            AccountCreateRequest {
                email: email.to_string(),
                enabled: true,
                account_type: AccountType::IMAP,
                auto_download_new_mailboxes: Some(auto_add),
                imap: Some(ImapConfig {
                    host: handle.host(),
                    port: handle.port(),
                    encryption: Encryption::None,
                    auth: AuthConfig {
                        auth_type: AuthType::Password,
                        password: Some("pass".into()),
                    },
                    use_proxy: None,
                }),
                ..Default::default()
            },
        )
        .unwrap();
        account.download_folders = download_folders;
        account.known_folders = Some(known_folders.iter().map(|s| s.to_string()).collect());
        insert_impl(DB_MANAGER.db(), account.clone()).unwrap();
        account
    }

    /// An authenticated session over a real socket, like the production one.
    async fn mock_session(handle: &MockImapServerHandle) -> Session<Box<dyn SessionStream>> {
        let tcp = tokio::net::TcpStream::connect((handle.host(), handle.port()))
            .await
            .unwrap();
        let mut timeout_stream = TimeoutStream::new(tcp);
        timeout_stream.set_read_timeout(Some(Duration::from_secs(5)));
        let stream: Box<dyn SessionStream> = Box::new(Box::pin(timeout_stream));
        let mut client = async_imap::Client::new(stream);
        client.read_response().await.unwrap();
        client
            .login("user", "pass")
            .await
            .map_err(|(e, _)| panic!("Login failed: {e:?}"))
            .unwrap()
    }

    /// A folder the server positively reports as gone is pruned, and the
    /// known-folder set follows.
    #[tokio::test]
    async fn verified_deletion_prunes_the_selection() {
        init_test_env();
        let handle = MockImapServer::new()
            .respond("LOGIN", "{TAG} OK LOGIN done\r\n")
            .respond(
                "CAPABILITY",
                "* CAPABILITY IMAP4rev1\r\n{TAG} OK CAPABILITY\r\n",
            )
            .respond(
                "STATUS",
                "{TAG} NO [NONEXISTENT] Mailbox doesn't exist: Gone\r\n",
            )
            .respond("LOGOUT", "* BYE\r\n{TAG} OK\r\n")
            .start()
            .await;
        let account = insert_imap_account_with_server(
            "verified-deletion@test.example",
            Some(vec!["INBOX".to_string(), "Gone".to_string()]),
            &["INBOX", "Gone"],
            false,
            &handle,
        );

        detect_mailbox_changes(&account, names(&["INBOX"]), &["INBOX".to_string()])
            .await
            .unwrap();

        let stored = AccountModel::get(account.id).unwrap();
        assert_eq!(stored.download_folders, Some(vec!["INBOX".to_string()]));
        assert_eq!(stored.known_folders, Some(names(&["INBOX"])));
    }

    /// Regression test for #439: when a truncated LIST omits a folder the
    /// server still has, the folder must stay selected and known. A single
    /// persisted prune would silently stop archiving it, because it would
    /// later come back as "new" and auto-add is off by default.
    #[tokio::test]
    async fn truncated_listing_does_not_drop_a_live_folder() {
        init_test_env();
        let handle = MockImapServer::new()
            .respond("LOGIN", "{TAG} OK LOGIN done\r\n")
            .respond(
                "CAPABILITY",
                "* CAPABILITY IMAP4rev1\r\n{TAG} OK CAPABILITY\r\n",
            )
            .respond("STATUS", status_response("Sent", 0, 0, 0, Some(7)))
            .respond("LOGOUT", "* BYE\r\n{TAG} OK\r\n")
            .start()
            .await;
        let account = insert_imap_account_with_server(
            "truncated-listing@test.example",
            Some(vec!["INBOX".to_string(), "Sent".to_string()]),
            &["INBOX", "Sent"],
            false,
            &handle,
        );

        detect_mailbox_changes(&account, names(&["INBOX"]), &["INBOX".to_string()])
            .await
            .unwrap();

        let stored = AccountModel::get(account.id).unwrap();
        assert_eq!(
            stored.download_folders,
            Some(vec!["INBOX".to_string(), "Sent".to_string()])
        );
        assert_eq!(stored.known_folders, Some(names(&["INBOX", "Sent"])));
    }

    /// A probe that "succeeds" with no metadata is the poisoned-session shape
    /// (#439) and must not be read as deletion. The mock has no STATUS or
    /// EXAMINE script, so it answers tagged OK with no untagged data — exactly
    /// what a session with a dead read side returns.
    #[tokio::test]
    async fn unverifiable_deletion_leaves_state_untouched() {
        init_test_env();
        let handle = MockImapServer::new()
            .respond("LOGIN", "{TAG} OK LOGIN done\r\n")
            .respond(
                "CAPABILITY",
                "* CAPABILITY IMAP4rev1\r\n{TAG} OK CAPABILITY\r\n",
            )
            .respond("LOGOUT", "* BYE\r\n{TAG} OK\r\n")
            .start()
            .await;
        let account = insert_imap_account_with_server(
            "unverifiable-deletion@test.example",
            Some(vec!["INBOX".to_string(), "Gone".to_string()]),
            &["INBOX", "Gone"],
            false,
            &handle,
        );

        detect_mailbox_changes(&account, names(&["INBOX"]), &["INBOX".to_string()])
            .await
            .unwrap();

        let stored = AccountModel::get(account.id).unwrap();
        assert_eq!(
            stored.download_folders,
            Some(vec!["INBOX".to_string(), "Gone".to_string()])
        );
        assert_eq!(stored.known_folders, Some(names(&["INBOX", "Gone"])));
    }

    /// #437 interaction: a name that needs quoted-string escaping is
    /// double-escaped by the IMAP stack, so STATUS would report NONEXISTENT
    /// for a folder that exists. Such a name must block pruning instead of
    /// proving deletion. The account has no IMAP server configured, so a
    /// connection attempt would fail loudly if the guard did not run first.
    #[tokio::test]
    async fn quoted_folder_name_blocks_pruning() {
        init_test_env();
        let account = insert_imap_account(
            "quoted-name@test.example",
            Some(vec!["INBOX".to_string(), "Folder \"X\"".to_string()]),
            &["INBOX", "Folder \"X\""],
            false,
        );

        detect_mailbox_changes(&account, names(&["INBOX"]), &["INBOX".to_string()])
            .await
            .unwrap();

        let stored = AccountModel::get(account.id).unwrap();
        assert_eq!(
            stored.download_folders,
            Some(vec!["INBOX".to_string(), "Folder \"X\"".to_string()])
        );
        assert_eq!(
            stored.known_folders,
            Some(names(&["INBOX", "Folder \"X\""]))
        );
    }

    /// An account that never picked folders (`download_folders = None`) must
    /// not lose INBOX/Sent when auto-add appends a newly discovered folder.
    /// Before the fix the append started from an empty baseline, wrote only
    /// the new folder, and the fallback in `get_download_folders` never ran
    /// because the result was non-empty.
    #[tokio::test]
    async fn auto_add_keeps_default_folders_when_selection_is_none() {
        init_test_env();
        let account =
            insert_imap_account("auto-add-none@test.example", None, &["INBOX", "Sent"], true);
        let default_folders = vec!["INBOX".to_string(), "Sent".to_string()];

        detect_mailbox_changes(
            &account,
            names(&["INBOX", "Sent", "INBOX/New"]),
            &default_folders,
        )
        .await
        .unwrap();

        let stored = AccountModel::get(account.id).unwrap();
        assert_eq!(
            stored.download_folders,
            Some(vec![
                "INBOX".to_string(),
                "Sent".to_string(),
                "INBOX/New".to_string()
            ])
        );
    }

    /// An explicit selection stays the baseline — the defaults are only a
    /// fallback for accounts that never chose folders.
    #[tokio::test]
    async fn auto_add_appends_to_the_explicit_selection() {
        init_test_env();
        let account = insert_imap_account(
            "auto-add-explicit@test.example",
            Some(vec!["INBOX".to_string()]),
            &["INBOX", "Sent", "Sent Items"],
            true,
        );
        let default_folders = vec!["INBOX".to_string(), "Sent".to_string()];

        detect_mailbox_changes(
            &account,
            names(&["INBOX", "Sent", "Sent Items", "Junk"]),
            &default_folders,
        )
        .await
        .unwrap();

        let stored = AccountModel::get(account.id).unwrap();
        assert_eq!(
            stored.download_folders,
            Some(vec!["INBOX".to_string(), "Junk".to_string()])
        );
    }

    /// With auto-add off, discovery only updates `known_folders`; the download
    /// list stays exactly as it was.
    #[tokio::test]
    async fn no_auto_add_leaves_the_selection_untouched() {
        init_test_env();
        let account =
            insert_imap_account("auto-add-off@test.example", None, &["INBOX", "Sent"], false);
        let default_folders = vec!["INBOX".to_string(), "Sent".to_string()];

        detect_mailbox_changes(
            &account,
            names(&["INBOX", "Sent", "INBOX/New"]),
            &default_folders,
        )
        .await
        .unwrap();

        let stored = AccountModel::get(account.id).unwrap();
        assert_eq!(stored.download_folders, None);
        assert!(stored
            .known_folders
            .as_ref()
            .is_some_and(|folders| folders.contains("INBOX/New")));
    }

    /// End-to-end (#439): a LIST that ends with a tagged NO after partial data
    /// is a silent truncation. Running the real `get_download_folders` entry
    /// point must return the truncated list but leave the persisted selection
    /// alone, otherwise the next round sees the missing folder as "new" and
    /// auto-add (off by default) never restores it.
    #[tokio::test]
    async fn get_download_folders_keeps_selection_when_listing_is_truncated() {
        init_test_env();
        let handle = MockImapServer::new()
            .respond("LOGIN", "{TAG} OK LOGIN done\r\n")
            .respond(
                "CAPABILITY",
                "* CAPABILITY IMAP4rev1\r\n{TAG} OK CAPABILITY\r\n",
            )
            .respond(
                "LIST",
                "* LIST (\\HasNoChildren) \"/\" \"INBOX\"\r\n\
                 {TAG} NO [SERVERBUG] listing failed halfway\r\n",
            )
            // The verification connection asks about the folder the truncated
            // listing omitted; it still exists.
            .respond("STATUS \"Sent\"", status_response("Sent", 3, 0, 4, Some(7)))
            .respond(
                "STATUS \"INBOX\"",
                status_response("INBOX", 1, 0, 2, Some(42)),
            )
            .respond("LOGOUT", "* BYE\r\n{TAG} OK\r\n")
            .start()
            .await;
        let account = insert_imap_account_with_server(
            "truncated-sync@test.example",
            Some(vec!["INBOX".to_string(), "Sent".to_string()]),
            &["INBOX", "Sent"],
            false,
            &handle,
        );

        let mut session = mock_session(&handle).await;
        let mailboxes = get_download_folders(&account, &mut session, &CancellationToken::new())
            .await
            .unwrap();
        session.logout().await.ok();

        // This round only sees the truncated list...
        assert_eq!(mailboxes.len(), 1);
        assert_eq!(mailboxes[0].name, "INBOX");
        // ...but nothing is persisted from it.
        let stored = AccountModel::get(account.id).unwrap();
        assert_eq!(
            stored.download_folders,
            Some(vec!["INBOX".to_string(), "Sent".to_string()])
        );
        assert_eq!(stored.known_folders, Some(names(&["INBOX", "Sent"])));
    }

    /// End-to-end companion: a complete LIST that omits a folder the server
    /// confirms as gone still prunes it, so the guard does not disable the
    /// intended cleanup.
    #[tokio::test]
    async fn get_download_folders_prunes_a_verified_deletion() {
        init_test_env();
        let handle = MockImapServer::new()
            .respond("LOGIN", "{TAG} OK LOGIN done\r\n")
            .respond(
                "CAPABILITY",
                "* CAPABILITY IMAP4rev1\r\n{TAG} OK CAPABILITY\r\n",
            )
            .respond(
                "LIST",
                "* LIST (\\HasNoChildren) \"/\" \"INBOX\"\r\n{TAG} OK listed\r\n",
            )
            .respond(
                "STATUS \"Sent\"",
                "{TAG} NO [NONEXISTENT] Mailbox doesn't exist: Sent\r\n",
            )
            .respond(
                "STATUS \"INBOX\"",
                status_response("INBOX", 1, 0, 2, Some(42)),
            )
            .respond("LOGOUT", "* BYE\r\n{TAG} OK\r\n")
            .start()
            .await;
        let account = insert_imap_account_with_server(
            "verified-sync@test.example",
            Some(vec!["INBOX".to_string(), "Sent".to_string()]),
            &["INBOX", "Sent"],
            false,
            &handle,
        );

        let mut session = mock_session(&handle).await;
        let mailboxes = get_download_folders(&account, &mut session, &CancellationToken::new())
            .await
            .unwrap();
        session.logout().await.ok();

        assert_eq!(mailboxes.len(), 1);
        assert_eq!(mailboxes[0].name, "INBOX");
        let stored = AccountModel::get(account.id).unwrap();
        assert_eq!(stored.download_folders, Some(vec!["INBOX".to_string()]));
        assert_eq!(stored.known_folders, Some(names(&["INBOX"])));
    }
}
