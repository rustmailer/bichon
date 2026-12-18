use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    net::IpAddr,
};

use crate::{
    error::{code::ErrorCode, BichonResult},
    raise_error,
    users::{permissions::Permission, role::UserRole, UserModel},
};

#[derive(Clone, Debug)]
pub struct ClientContext {
    /// Effective client address after the trusted-proxy resolution.
    pub ip_addr: Option<IpAddr>,
    /// The socket peer. Kept separately so callers can tell whether the
    /// forwarded chain was actually honoured (for example, when guarding a
    /// trusted-proxy change against locking out the current proxy).
    pub peer_ip: Option<IpAddr>,
    pub user: UserModel,
}

impl ClientContext {
    pub fn require_any_permission(
        &self,
        requirements: Vec<(Option<u64>, &str)>,
    ) -> BichonResult<()> {
        for (account_id, permission) in requirements {
            if self.has_permission(account_id, permission) {
                return Ok(());
            }
        }
        Err(raise_error!(
            "Access denied: Insufficient permissions to perform this action.".into(),
            ErrorCode::Forbidden
        ))
    }

    /// Resolve a user's effective permissions and test one against them.
    ///
    /// Expiry is applied here, at resolution time, and nowhere else. There is
    /// deliberately no background job that sweeps expired assignments out of
    /// `global_roles` / `account_access_map`: a sweeper that fails to run, or
    /// that runs on one node of several, would leave an expired delegation
    /// live — and "the grant is still in the list" is not something an auditor
    /// can tell apart from a valid one. Deriving from the stored expiry on
    /// every check makes expiry authoritative rather than eventual, and works
    /// identically on IMAP, SMTP and REST because they all come through here.
    ///
    /// The cost is one map lookup per assignment per check, which is noise
    /// beside the `UserRole::find` DB reads already in this loop.
    fn permissions_allow(user: &UserModel, account_id: Option<u64>, permission: &str) -> bool {
        let now = crate::utc_now!();
        let mut global_perms = HashSet::new();
        for rid in &user.global_roles {
            if user.global_role_expired(*rid, now) {
                continue;
            }
            if let Some(role) = UserRole::find(*rid).ok().flatten() {
                global_perms.extend(role.permissions);
            }
        }

        if Self::check_global_logic(&global_perms, permission) {
            return true;
        }

        if let Some(aid) = account_id {
            if user.account_role_expired(aid, now) {
                return false;
            }
            if let Some(role_id) = user.account_access_map.get(&aid) {
                if let Some(role) = UserRole::find(*role_id).ok().flatten() {
                    if role.permissions.contains(&permission.to_string())
                        || Self::check_account_logic(&role.permissions, permission)
                    {
                        return true;
                    }
                }
            }
        }

        false
    }

    /// Permissions `system:root` deliberately does **not** imply.
    ///
    /// Root used to pass every check, which made "system administrator" and
    /// "can read every mailbox" the same thing and left no way to run a
    /// server without reading other users' mail (#451). These are the
    /// mail-content permissions: read, download, export, delete and metadata
    /// edits. The built-in Admin role lists every one of them explicitly, so
    /// administrators are unaffected; the split only lets a custom role be a
    /// system administrator without mail access.
    ///
    /// `data:import:batch` and `data:smtp:ingest` are intentionally absent:
    /// writing into a mailbox is not reading it.
    const ROOT_WITHHELD: &'static [&'static str] = &[
        Permission::DATA_READ,
        Permission::DATA_MANAGE,
        Permission::DATA_RAW_DOWNLOAD,
        Permission::DATA_DELETE,
        Permission::DATA_EXPORT_BATCH,
        Permission::DATA_READ_ALL,
        Permission::DATA_MANAGE_ALL,
        Permission::DATA_RAW_DOWNLOAD_ALL,
        Permission::DATA_DELETE_ALL,
        Permission::DATA_EXPORT_BATCH_ALL,
    ];

    /// Whether `system:root` still satisfies `permission` without the role
    /// listing it explicitly.
    fn root_grants(permission: &str) -> bool {
        !Self::ROOT_WITHHELD.contains(&permission)
    }

    pub fn check_has_permission(
        user: &UserModel,
        account_id: Option<u64>,
        permission: &str,
    ) -> bool {
        if user.is_admin() && Self::root_grants(permission) {
            return true;
        }

        Self::permissions_allow(user, account_id, permission)
    }

    pub fn has_permission(&self, account_id: Option<u64>, permission: &str) -> bool {
        if self.user.is_admin() && Self::root_grants(permission) {
            return true;
        }

        Self::permissions_allow(&self.user, account_id, permission)
    }

    /// Like [`has_permission`], but **without** the root bypass: the
    /// permission must be present in the caller's roles (directly, or through
    /// the `:all` implication).
    ///
    /// Used where a root-only privacy administrator must not be treated as
    /// holding a mail-content permission it does not list — for example
    /// deciding whether audit payloads may include subjects.
    pub fn has_explicit_permission(&self, account_id: Option<u64>, permission: &str) -> bool {
        Self::permissions_allow(&self.user, account_id, permission)
    }

    /// Refuse a grant that exceeds what the caller holds.
    ///
    /// Role and user management are themselves a privilege-escalation path:
    /// without this check a privacy administrator (root without mail access)
    /// could mint a role containing `data:read:all` and assign it to
    /// themselves. Global role templates are checked against the caller's
    /// global permissions, including the `:all` → scoped implications.
    pub fn ensure_can_grant_permissions(
        &self,
        permissions: &BTreeSet<String>,
    ) -> BichonResult<()> {
        if let Some(permission) =
            Self::first_ungrantable(permissions.iter(), |p| self.has_permission(None, p))
        {
            return Err(raise_error!(
                format!(
                    "You cannot grant permission '{permission}' because you do not hold it yourself."
                ),
                ErrorCode::Forbidden
            ));
        }
        Ok(())
    }

    /// [`ensure_can_grant_permissions`] for an account-scoped role
    /// assignment: the caller must hold every permission on **that account**.
    ///
    /// `account:manage` needs the extra check because it implies `data:read`
    /// on the account (see `check_account_logic`). A caller who only
    /// administers accounts globally (`account:manage:all`, or root) holds
    /// `account:manage` there without holding `data:read`, so handing out
    /// manage would have silently granted the read it implies.
    pub fn ensure_can_grant_account_permissions(
        &self,
        account_id: u64,
        permissions: &BTreeSet<String>,
    ) -> BichonResult<()> {
        if let Some(permission) = Self::first_ungrantable(permissions.iter(), |p| {
            self.has_permission(Some(account_id), p)
        }) {
            return Err(raise_error!(
                format!(
                    "You cannot grant permission '{permission}' on account {account_id} \
                     because you do not hold it on that account."
                ),
                ErrorCode::Forbidden
            ));
        }
        if permissions.contains(Permission::ACCOUNT_MANAGE)
            && !self.has_permission(Some(account_id), Permission::DATA_READ)
        {
            return Err(raise_error!(
                format!(
                    "You cannot grant 'account:manage' on account {account_id}: it implies \
                     reading that account's mail, which you do not hold."
                ),
                ErrorCode::Forbidden
            ));
        }
        Ok(())
    }

    /// Check every role in a list of **global** role ids against the caller's
    /// own permissions. Missing ids are ignored — payload validation already
    /// rejects those before this runs.
    pub fn ensure_can_grant_global_roles(&self, role_ids: &[u64]) -> BichonResult<()> {
        for role_id in role_ids {
            if let Some(role) = UserRole::find(*role_id)? {
                self.ensure_can_grant_permissions(&role.permissions)?;
            }
        }
        Ok(())
    }

    /// Check every `(account, role)` grant in an account access map.
    pub fn ensure_can_grant_account_roles(
        &self,
        map: &BTreeMap<u64, u64>,
    ) -> BichonResult<()> {
        for (account_id, role_id) in map {
            if let Some(role) = UserRole::find(*role_id)? {
                self.ensure_can_grant_account_permissions(*account_id, &role.permissions)?;
            }
        }
        Ok(())
    }

    /// Refuse to act as another user — mint an API token for them, reset
    /// their password or MFA, edit their sign-in identity — when they hold
    /// permissions the caller does not.
    ///
    /// Acting as another user is equivalent to holding all of their
    /// permissions, so it is held to the same rule as granting a role:
    /// otherwise a privacy administrator (root without mail access) could
    /// mint a token for, or reset the password of, a user who can read mail
    /// and bypass the separation introduced in #451.
    pub fn ensure_can_act_as(&self, target: &UserModel) -> BichonResult<()> {
        if target.id == self.user.id {
            return Ok(());
        }
        // Expired scoped assignments confer nothing, so the caller does not
        // need to hold them either.
        let now = crate::utc_now!();
        let active_scoped: BTreeMap<u64, u64> = target
            .account_access_map
            .iter()
            .filter(|(&account_id, _)| !target.account_role_expired(account_id, now))
            .map(|(&account_id, &role_id)| (account_id, role_id))
            .collect();
        if self
            .ensure_can_grant_global_roles(&target.effective_global_roles())
            .and_then(|_| self.ensure_can_grant_account_roles(&active_scoped))
            .is_err()
        {
            return Err(raise_error!(
                "You cannot act as another user whose permissions you do not hold.".to_string(),
                ErrorCode::Forbidden
            ));
        }
        Ok(())
    }

    fn first_ungrantable<'a>(
        permissions: impl IntoIterator<Item = &'a String>,
        can_grant: impl Fn(&str) -> bool,
    ) -> Option<&'a str> {
        permissions
            .into_iter()
            .map(String::as_str)
            .find(|permission| !can_grant(permission))
    }

    fn check_global_logic(global: &HashSet<String>, perm: &str) -> bool {
        if global.contains(perm) {
            return true;
        }

        match perm {
            Permission::DATA_READ => global.contains(Permission::DATA_READ_ALL),
            // `data:manage:all` is the global counterpart of `data:manage`
            // (repair, tag edits). Without this arm a custom role holding only
            // the `:all` form is refused per-account even though the CLI and
            // the role editor treat the two as equivalent.
            Permission::DATA_MANAGE => global.contains(Permission::DATA_MANAGE_ALL),
            Permission::DATA_DELETE => global.contains(Permission::DATA_DELETE_ALL),
            Permission::DATA_RAW_DOWNLOAD => global.contains(Permission::DATA_RAW_DOWNLOAD_ALL),
            Permission::DATA_EXPORT_BATCH => global.contains(Permission::DATA_EXPORT_BATCH_ALL),
            Permission::ACCOUNT_MANAGE | Permission::ACCOUNT_READ_DETAILS => {
                global.contains(Permission::ACCOUNT_MANAGE_ALL)
            }
            _ => false,
        }
    }

    fn check_account_logic(scoped_perms: &BTreeSet<String>, perm: &str) -> bool {
        if scoped_perms.contains(perm) {
            return true;
        }
        match perm {
            Permission::DATA_READ | Permission::ACCOUNT_READ_DETAILS => {
                scoped_perms.contains(Permission::ACCOUNT_MANAGE)
            }
            _ => false,
        }
    }

    pub fn require_permission(
        &self,
        account_id: Option<u64>,
        permission: &str,
    ) -> BichonResult<()> {
        if self.has_permission(account_id, permission) {
            Ok(())
        } else {
            Err(raise_error!(
                format!("Access Denied: Missing permission '{}'", permission),
                ErrorCode::Forbidden
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn globals(perms: &[&str]) -> HashSet<String> {
        perms.iter().map(|p| p.to_string()).collect()
    }

    /// Every global `X:all` permission must satisfy its scoped form `X`.
    ///
    /// This is written as a convention over the permission table, not as a
    /// list of pairs, so adding a new `X:all` and forgetting the mapping in
    /// `check_global_logic` fails here instead of silently producing a role
    /// that the CLI treats as powerful but every endpoint refuses.
    #[test]
    fn every_global_all_permission_implies_its_scoped_form() {
        for (global, _) in Permission::global_permissions() {
            let Some(scoped) = global.strip_suffix(":all") else {
                continue;
            };
            assert!(
                ClientContext::check_global_logic(&globals(&[global]), scoped),
                "global permission '{global}' must satisfy its scoped form '{scoped}'"
            );
        }
    }

    /// `repair-message` and the tag-edit endpoints check `data:manage` with an
    /// account id. A custom role holding only the global `data:manage:all`
    /// must pass that check, exactly as the CLI and the role editor assume.
    #[test]
    fn data_manage_all_satisfies_the_per_account_permission() {
        assert!(ClientContext::check_global_logic(
            &globals(&[Permission::DATA_MANAGE_ALL]),
            Permission::DATA_MANAGE,
        ));
    }

    /// An unrelated `:all` permission must not leak into `data:manage`.
    #[test]
    fn data_manage_is_not_satisfied_by_other_global_permissions() {
        assert!(!ClientContext::check_global_logic(
            &globals(&[Permission::DATA_DELETE_ALL]),
            Permission::DATA_MANAGE,
        ));
        assert!(!ClientContext::check_global_logic(
            &globals(&[]),
            Permission::DATA_MANAGE,
        ));
    }

    /// Root is a system-administration grant, not a mail-reading grant
    /// (#451): a role holding only `system:root` must list the data
    /// permission explicitly to read, download, export, delete or edit mail.
    #[test]
    fn root_does_not_imply_mail_content_permissions() {
        for permission in [
            Permission::DATA_READ,
            Permission::DATA_MANAGE,
            Permission::DATA_RAW_DOWNLOAD,
            Permission::DATA_DELETE,
            Permission::DATA_EXPORT_BATCH,
            Permission::DATA_READ_ALL,
            Permission::DATA_MANAGE_ALL,
            Permission::DATA_RAW_DOWNLOAD_ALL,
            Permission::DATA_DELETE_ALL,
            Permission::DATA_EXPORT_BATCH_ALL,
        ] {
            assert!(
                !ClientContext::root_grants(permission),
                "root must not imply '{permission}'"
            );
        }
    }

    /// Administration, backup management and mailbox *writes* stay implied by
    /// root, so a custom root-only role keeps its old powers everywhere except
    /// mail content.
    #[test]
    fn root_still_implies_administration_and_mailbox_writes() {
        for permission in [
            Permission::ROOT,
            Permission::USER_MANAGE,
            Permission::TOKEN_MANAGE,
            Permission::ACCOUNT_MANAGE,
            Permission::ACCOUNT_MANAGE_ALL,
            Permission::BACKUP_MANAGE,
            Permission::DATA_IMPORT_BATCH,
            Permission::DATA_SMTP_INGEST,
            Permission::LEGAL_HOLD,
        ] {
            assert!(
                ClientContext::root_grants(permission),
                "root must keep implying '{permission}'"
            );
        }
    }

    /// The compatibility guarantee: the built-in Admin role lists every
    /// withheld permission itself, so the default administrator and every
    /// user holding that role are unaffected by the split. The role's
    /// permissions are immutable (role.rs), so this cannot drift.
    #[test]
    fn the_builtin_admin_role_still_passes_every_withheld_permission() {
        use crate::users::role::BuiltinRole;

        let admin = BuiltinRole::Admin.get_permissions();
        let admin_globals: HashSet<String> = admin.iter().map(|p| p.to_string()).collect();
        for permission in ClientContext::ROOT_WITHHELD {
            assert!(
                admin.contains(permission)
                    || ClientContext::check_global_logic(&admin_globals, permission),
                "the built-in Admin role must keep passing '{permission}'"
            );
        }
    }

    /// The escalation guard: a role's permission list is reduced to the first
    /// entry the caller cannot grant, which is what the API rejects on.
    #[test]
    fn a_grant_is_limited_to_the_callers_own_permissions() {
        let permissions: BTreeSet<String> = ["system:root", "data:read:all"]
            .into_iter()
            .map(str::to_string)
            .collect();

        assert_eq!(
            ClientContext::first_ungrantable(permissions.iter(), |p| p == Permission::ROOT),
            Some(Permission::DATA_READ_ALL),
            "a privacy administrator must not be able to grant data:read:all"
        );
        assert_eq!(
            ClientContext::first_ungrantable(permissions.iter(), |_| true),
            None,
            "a full administrator can grant everything they list"
        );
    }
}
