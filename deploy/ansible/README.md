# Bichon Ansible deployment

Deploy **Bichon Community**, **Bichon Pro** or **Bichon Enterprise** as Docker
Compose with one Ansible role. The role targets a Debian/Ubuntu LXC container
(or VM/bare-metal host); it was written against the customer workflow of
Proxmox + Debian LXC + Docker Compose + ansible-core 2.22 and validates on
ansible-core 2.16.

> **Status:** validated against server 2.4.10 through its documented REST API.
> The role only writes `BICHON_*` variables that the Bichon process actually
> consumes; OIDC and the administrator bootstrap password are applied through
> the REST API. See [Proposed server follow-ups](#proposed-server-follow-ups)
> for the server-side improvements that would make convergence fully
> idempotent.

## Layout

```text
deploy/ansible/
├── ansible.cfg
├── inventory/
│   ├── hosts.example.yml          # copy to inventory/hosts.yml
│   └── group_vars/
│       └── all.example.yml        # copy to inventory/group_vars/all.yml
├── playbooks/
│   └── site.yml                   # deploy / converge
└── roles/bichon/
    ├── defaults/main.yml          # every tunable
    ├── tasks/
    │   ├── main.yml
    │   ├── docker.yml             # detect Docker; optional Docker CE install
    │   ├── directories.yml        # dirs + 0600 secret files
    │   ├── deploy.yml             # env + compose + readiness wait
    │   ├── provision.yml          # API auth, license, OIDC, resources
    │   ├── provision_role.yml
    │   ├── provision_account.yml
    │   └── provision_user.yml
    └── templates/
        ├── bichon.env.j2
        └── docker-compose.yml.j2
```

`group_vars` must live next to the inventory file (`inventory/group_vars/`).
A top-level `group_vars/` directory is **not** loaded when the playbook is
`playbooks/site.yml`, so the role would silently see empty defaults and fail
the input validation.

## Prerequisites

### Controller (the machine where you run `ansible-playbook`)

- **ansible-core >= 2.16** (tested with 2.16.3; Ansible 2.16 needs Python 3.10+
  on the controller). Only `ansible.builtin` modules are used — no Galaxy
  collections need to be installed. `ansible-vault` is included.
  - Debian/Ubuntu: `sudo apt-get install ansible-core`
  - or in a venv: `pip install ansible-core`
  - verify: `ansible --version`
- **OpenSSH client** (`ssh`) and an SSH key authorized for the target user.
- The target host key must be in `known_hosts` (`ansible.cfg` enables
  `host_key_checking`). Run `ssh <user>@<host>` once, or `ssh-keyscan -H <host> >> ~/.ssh/known_hosts`.
- Optional: a vault password file (for `--vault-password-file`) if you encrypt
  `inventory/group_vars/all.yml` or individual secrets.
- Run commands from `deploy/ansible/` (or pass `ANSIBLE_CONFIG=deploy/ansible/ansible.cfg`),
  otherwise `ansible.cfg` (inventory path, roles path, become settings) is not
  picked up.

### Target host (Debian/Ubuntu LXC, VM or bare metal)

- **Debian 12 (bookworm) / 13 (trixie)** or **Ubuntu 22.04 (jammy) / 24.04
  (noble)**. Automatic Docker installation supports these distributions on
  `x86_64` or `aarch64`; other platforms are supported only with
  `bichon_manage_docker: false`.
- **SSH server** reachable from the controller.
- **Python 3** on the target (used by Ansible modules).
- **`python3-apt`** if Ansible needs to manage `apt` / `apt_repository`
  (i.e. when `bichon_manage_docker: true` and Docker is not already installed).
  Debian/Ubuntu minimal images often omit it: `apt-get install -y python3-apt`.
- **Privilege escalation**:
  - A non-root user in `sudo` with passwordless sudo (`sudo -n true` succeeds),
    or run with `--ask-become-pass`.
  - If you log in as `root`, the example inventory sets `ansible_become: false`
    so `sudo` is not needed (minimal Debian LXC images often do not ship
    `sudo`). If you omit that setting, install `sudo` on the target.
- **Docker Engine and Compose v2**:
  - Either let the role install Docker CE + `docker-compose-plugin` from
    Docker's apt repository when Docker is absent (`bichon_manage_docker: true`,
    the default). This requires apt/network access to `download.docker.com` and
    the distribution mirror, and `systemd`.
  - Or preinstall Docker manually and set `bichon_manage_docker: false`. The
    role then checks that `docker --version`, `docker compose version` and
    `docker info` succeed.
  - **Compose v2 is required** — the legacy standalone `docker-compose` (v1)
    binary is not used. Verify with `docker compose version` (not
    `docker-compose --version`). On Ubuntu, `docker-compose-v2` provides it;
    from Docker's repository it is `docker-compose-plugin`.
  - The role leaves an existing Docker + Compose v2 installation untouched. If
    Docker is present but `docker compose` is missing, the role stops with an
    explicit error rather than replacing the existing Docker packages.
  - The Docker daemon must be running (`systemctl enable --now docker`); the
    role only starts/enables it when it installed Docker itself.
- **Disk space** for the image (~200 MB compressed/layer data) plus
  `/var/lib/bichon/data` (mail archive, search indices — size depends on the
  archived mailboxes). Back up `/var/lib/bichon/data`.
- **Network**:
  - Target must reach Docker Hub (`registry-1.docker.io`) to pull
    `rustmailer/bichon*:<tag>`, unless you preload the image locally.
  - Target needs apt access to `download.docker.com` / its distribution mirror
    only when the role installs Docker CE.
  - Air-gapped target: preinstall Docker + Compose v2 with
    `bichon_manage_docker: false`, load the image with `docker load`, pin
    `bichon_image_tag` to that tag, and keep `bichon_pull_image: false`.
- **Ports**: `bichon_http_port` (default `15630`) published on
  `bichon_publish_address`; optionally SMTP (`2525`) and, on Pro/Enterprise,
  the read-only IMAP listener (`10143` / `10993`). Open the chosen port(s) in
  the host/LXC firewall. Terminate TLS at a reverse proxy in front of the
  container; only the HTTP port is exposed by default.
- **Proxmox unprivileged LXC**: enable container features `nesting=1` and
  `keyctl=1` (`features: nesting=1,keyctl=1` in the LXC config) before letting
  Docker run; otherwise Docker CE fails to start. Alternatively use a
  privileged container/VM.

Quick prerequisite check on the target:

```bash
python3 --version
# when Docker is preinstalled / bichon_manage_docker: false:
docker --version && docker compose version && sudo docker info >/dev/null
# only needed when the role installs Docker with apt:
dpkg -s python3-apt >/dev/null && echo python3-apt-ok
```

## Quick start

```bash
cd deploy/ansible
cp inventory/hosts.example.yml inventory/hosts.yml
cp inventory/group_vars/all.example.yml inventory/group_vars/all.yml
$EDITOR inventory/hosts.yml
$EDITOR inventory/group_vars/all.yml
```

Set at least:

- `bichon_edition` (`community`, `pro`, `enterprise`), `bichon_image_tag`
  (pin a release tag in production).
- `bichon_public_url` and, if you use a sub-path, `bichon_base_url`.
- `bichon_encrypt_password` (required, >= 8 chars; treat as immutable for a
  data root) and `bichon_admin_password` (>= 8 chars, different from the
  factory password `admin@bichon`).

Vault the secrets (either encrypt the whole file or individual strings):

```bash
# whole file (then run with --ask-vault-pass or --vault-password-file):
ansible-vault encrypt inventory/group_vars/all.yml
# or individual values:
ansible-vault encrypt_string --name 'bichon_encrypt_password' '...'
ansible-vault encrypt_string --name 'bichon_admin_password' '...'
```

Deploy:

```bash
ansible-playbook playbooks/site.yml
# with a vault password file:
ansible-playbook playbooks/site.yml --vault-password-file ~/.vault-pass
# if sudo needs a password (non-root user without NOPASSWD):
ansible-playbook playbooks/site.yml --ask-become-pass
# pick the edition from the command line:
ansible-playbook playbooks/site.yml -e bichon_edition=pro

# preview local file/directory changes without starting Docker or calling the
# REST API (REST provisioning is intentionally skipped in check mode):
ansible-playbook playbooks/site.yml --check --diff
```

`--check` only previews local changes (rendered config, directories, secret
files). It does **not** start the container or call the provisioning API; run
without `--check` to converge the server.

Images (`bichon_image_tag`, default `latest`):

| `bichon_edition` | Image |
|---|---|
| `community` | `rustmailer/bichon:<tag>` |
| `pro` | `rustmailer/bichon-pro:<tag>` |
| `enterprise` | `rustmailer/bichon-enterprise:<tag>` |

Pin a release tag in production (`-e bichon_image_tag=2.4.10`). Set
`bichon_pull_image: true` (or `-e bichon_pull_image=true`) when bumping the tag
so the role runs `docker compose pull` first.

### First login

On a fresh data directory Bichon creates the built-in administrator `admin`
with the factory password `admin@bichon` and forces a password change on first
login. With `bichon_provision: true` (the default) the role logs in, consumes
the forced-change ticket and sets `bichon_admin_password` through the REST
API. With `bichon_provision: false` the role does not touch the administrator
password — sign in in the WebUI as `admin` / `admin@bichon` and change it
manually. If you later enable MFA on the administrator account, create an API
token (Profile → API tokens) and set `bichon_api_token`, because password
login returns an MFA challenge instead of a usable session token.

## What the role creates

On the target host:

| Path | Purpose |
|---|---|
| `/opt/bichon/docker-compose.yml` | generated compose file (0640) |
| `/opt/bichon/bichon.env` | generated env file, no inline secrets (0600) |
| `/opt/bichon/secrets/encrypt_password` | `BICHON_ENCRYPT_PASSWORD_FILE` (0600) |
| `/opt/bichon/certs/oidc-ca.pem` | optional OIDC custom CA bundle (used by `PUT /api/v1/sso`) |
| `/var/lib/bichon/data` | data root, mounted at `/data` in the container |

The secrets directory is mounted read-only at `/run/secrets`, and the certs
directory at `/etc/bichon/certs`. Only the HTTP port (plus SMTP/IMAP listeners
when enabled) is published. Put a reverse proxy in front for TLS; set
`bichon_trusted_proxies` when the proxy is not on loopback.

`bichon_base_url` is handled in the role's readiness check and API calls
(`<base>/api/status`), not just in the env file — a sub-path deployment starts
and provisions correctly. If you put SMTP TLS certificates or an OIDC CA
directory on disk, place them under `/opt/bichon/certs/` and reference
`/etc/bichon/certs/...` inside the container (`bichon_oidc_ca_path`,
`bichon_smtp_tls_cert_path`, `bichon_smtp_tls_key_path`); no other host path
is mounted. `bichon_enable_rest_https: true` requires you to place `cert.pem`
and `key.pem` in `bichon_data_dir` yourself (the role does not manage them);
the role then talks to the local API over HTTPS (certificate validation is
off by default for the self-signed loopback case — set
`bichon_api_validate_certs: true` if the certificate is trusted).

## Declarative settings

All settings live in `roles/bichon/defaults/main.yml`; `inventory/group_vars/all.example.yml`
shows a complete example. Highlights:

- **Server/network**: `bichon_http_port`, `bichon_publish_address`,
  `bichon_public_url`, `bichon_base_url`, logging, SMTP, Pro/Enterprise IMAP
  listener, `bichon_extra_env` for any remaining `BICHON_*` variable.
- **Docker**: `bichon_manage_docker` (auto-detect existing Docker + Compose v2,
  install Docker CE when absent), `bichon_pull_image`, `bichon_image_tag`.
- **Secrets**: `bichon_encrypt_password`, `bichon_admin_password` (vault them).
  These are Ansible inputs; only `BICHON_ENCRYPT_PASSWORD_FILE` is passed to the
  process, the rest are used through the REST API.
- **OIDC**: `bichon_oidc_enabled`, `bichon_oidc_issuer_url`,
  `bichon_oidc_client_id`, `bichon_oidc_client_secret`,
  `bichon_oidc_redirect_uri`, `bichon_oidc_allowed_email_domains`,
  `bichon_oidc_ca_cert` (PEM content) or `bichon_oidc_ca_path` (container path
  under `/etc/bichon/certs`), `bichon_oidc_use_system_ca`.
  OIDC is applied whenever `bichon_oidc_enabled` is true or
  `bichon_oidc_issuer_url` is non-empty. To disable SSO declaratively set
  `bichon_oidc_enabled: false` while keeping `issuer_url`; removing every OIDC
  variable leaves an existing WebUI-configured SSO untouched.
- **Declarative resources**: `bichon_roles`, `bichon_accounts` (IMAP server,
  credentials, `sync_folders`, `download_interval_min`, …) and `bichon_users`
  (global roles by name, `account_access` list keyed by account email).
- `bichon_api_token`: optional long-lived API token. When empty the role logs
  in as `bichon_admin_username` with `bichon_admin_password`; on a fresh
  instance it completes the forced change from the factory password.
- `bichon_provision: false` skips all REST API calls (useful when you manage
  users/accounts in the WebUI or only want to render/start the container).

### Idempotency on the current server

| Resource | How the role converges | Notes |
|---|---|---|
| Roles | `GET /api/v1/list-roles`; create when absent; `POST /roles/:id` only when permissions/description drift | Built-in roles are never modified. Creates/updates report `changed`. |
| Accounts | `GET /api/v1/minimal-account-list`; create when absent; `POST /account/:id` on every run | `sync_folders` is applied through update after create. Field set is the update schema (`login_name`/`account_type` only on create; retention uses the dedicated dual-control endpoint). Update reports `changed` on every run. |
| Users | `GET /api/v1/list-users`; create when absent; update only when roles/access/email/description drift | Password is set on create only; set `update_password: true` on an entry to rotate it (revokes WebUI sessions and reports `changed` on every run while the flag stays set). |
| OIDC | `PUT /api/v1/sso` on every run | Server has no conditional update or secret comparison yet, so this always reports changed. |
| License | `POST /api/v1/license/upload` when `bichon_license` is set | Always reports changed. |

`bichon_roles`, `bichon_accounts` and `bichon_users` express complete desired
state: an omitted `account_access`/`global_roles` resets those assignments on
an existing user. Unknown role/account references fail before creating the
user.

The role renders `bichon.env` and `docker-compose.yml` and then runs
`docker compose up -d --remove-orphans`; Compose detects env/compose changes
and recreates the container **before** the readiness check, so no end-of-play
handler restart is needed and the play does not finish while the service is
still restarting.

## Security notes

- Use `ansible-vault` (or `--vault-password-file`) for `bichon_encrypt_password`,
  `bichon_admin_password`, IMAP passwords, `bichon_oidc_client_secret`,
  `bichon_license` and `bichon_api_token`. The at-rest secret file is written
  with mode `0600` under a `0700` directory; API tasks use `no_log: true`, and
  secret-bearing `set_fact` tasks are masked too.
- Changing `bichon_encrypt_password` after first start does not re-encrypt
  existing secrets — treat it as immutable for a data root.
- Docker requires privileges; on Proxmox unprivileged LXC enable `nesting`
  and usually `keyctl` before installing Docker.
- Back up `/var/lib/bichon/data` (ask the server for a consistent backup via the
  WebUI/Settings backup feature when possible). The license is bound to
  `<data>/instance-id`.
- Keep `bichon_public_url` and `bichon_oidc_redirect_uri` reachable by browsers
  and the IdP respectively; the redirect URI path is
  `<public-url>/api/auth/oidc/callback` (respecting `bichon_base_url`).
- Terminate TLS at a reverse proxy and restrict `bichon_publish_address`
  (e.g. `127.0.0.1`) when the proxy runs on the same host.

## Troubleshooting

- **No group_vars loaded / empty-password validation failure** — make sure
  `all.yml` is at `inventory/group_vars/all.yml` (not `group_vars/all.yml`) and
  run from `deploy/ansible/`.
- **`docker compose` not found** — the legacy `docker-compose` v1 binary is
  not accepted. Install Compose v2 (`docker-compose-v2` on Ubuntu or
  `docker-compose-plugin` from Docker's repo). If Docker is already installed
  the role refuses to replace it and prints this guidance.
- **Can't authenticate to the API** — check `bichon_admin_password` is the
  *current* password; or create an API token and set `bichon_api_token`. If
  MFA is enabled on `admin`, an API token is required. Repeated failed logins
  can hit the server's login rate limit (20 attempts per 10 minutes per IP).
- **Container name conflict** — the default container name is `bichon`. If a
  container with that name already exists (from another compose project),
  remove it or set `bichon_container_name`/`bichon_install_dir` accordingly.
- **Container not healthy / API not ready** — inspect `docker logs bichon`
  (`bichon_container_name`) and check the published port, `bichon_base_url`
  and firewall. For a sub-path deployment the readiness URL is
  `<base>/api/status`.
- **WebUI not reachable behind reverse proxy** — set `bichon_trusted_proxies`
  to the proxy IP/CIDR; set `bichon_public_url` to the browser-visible URL.

## Proposed server follow-ups

The role exposes gaps found while matching the customer's preferred workflow
(declarative, repeat-safe automation). It deliberately does not invent any
process-side `BICHON_*` environment variables — those are part of the Bichon
process contract:

1. **Idempotent upsert endpoints.** Add documented, token-authenticated single
   calls that are safe to repeat, e.g. `PUT /api/v1/account` keyed by email,
   `PUT /api/v1/users/by-username/{username}` and
   `PUT /api/v1/roles/by-name/{name}`, returning the resulting object. A
   repeat-safe way to provision a named API token (or a bootstrap token) would
   also let automation avoid the admin password entirely. The role currently
   does GET-then-POST/PUT to converge on the existing endpoints.
2. **Startup-seeded settings.** OIDC (including its CA) and the initial admin
   password are currently configurable only via REST/WebUI. If the server adds
   a process-level startup override mechanism, the role can stop calling the
   API for those two. The Ansible inputs (`bichon_oidc_*`,
   `bichon_admin_password`) are already isolated so only the delivery changes.
3. **Default roles and account access for OIDC users.** JIT-provisioned OIDC
   users currently get only `member` and no account access, and pre-creating
   local users with mail access blocks e-mail auto-linking by design (#451).
   SSO config needs default global roles and default account access applied
   when a user is JIT-provisioned.

## Validation performed

Tested locally with ansible-core 2.16.3 (controller/target Ubuntu 22.04,
Docker 24 with Compose v2.40) against the community server built from this
repository and the Pro server built from the workspace:

- `ansible-playbook --syntax-check`.
- Fresh community deployment: directories and 0600/0640/0750 permissions,
  rendered `bichon.env`/`docker-compose.yml`, container start without handler,
  readiness wait, forced admin password rotation, SMTP port publish, extra env,
  custom Global + Account roles, IMAP account with `sync_folders`, user with
  roles and account access; verified with REST queries, user login/access, and
  served WebUI/assets.
- Repeat run (account update is the only changed task), drift correction for
  roles and users (now reported as `changed`), API-token authentication with an
  empty admin password, password rotation (`update_password: true`), input
  validation failures, `--check` with no server-side mutation, preinstalled
  Docker/Compose detection when `bichon_manage_docker: true`, sub-path
  `bichon_base_url=/bichon`, and REST HTTPS mode with operator-supplied
  `cert.pem`/`key.pem`.
- Pro deployment with a local image: OIDC enabled with a custom CA written to
  `/opt/bichon/certs/oidc-ca.pem` and reported as `ca_certificates: 1`,
  OIDC disable/re-enable, and IMAP port publishing.
- Not exercised in this environment: installing Docker CE on a host that has
  no Docker (network access to `download.docker.com` was unavailable), pulling
  from Docker Hub, a real OIDC login against an IdP, and license upload with a
  real license.
