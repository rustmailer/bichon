<p align="center">
    <img width="200" height="175" alt="Bichon Logo" src="https://github.com/user-attachments/assets/06dc3b67-7d55-4a93-a3de-8b90951c575b" />
</p>

<H1 align="center">BICHON</H1>

<p align="center">
  <a href="https://github.com/rustmailer/bichon/stargazers">
    <img src="https://img.shields.io/github/stars/rustmailer/bichon?style=for-the-badge&color=gold&label=STARS" alt="GitHub Stars">
  </a>
  <a href="https://hub.docker.com/r/rustmailer/bichon">
    <img src="https://img.shields.io/docker/pulls/rustmailer/bichon?style=for-the-badge&color=2496ED&label=DOCKER%20PULLS" alt="Docker Pulls">
  </a>
  <a href="https://bichon.rustmailer.com">
    <img src="https://img.shields.io/badge/WEBSITE-bichon.rustmailer.com-blue?style=for-the-badge" alt="Website">
  </a>
</p>

<p align="center">
  <a href="https://github.com/rustmailer/bichon/releases">
    <img src="https://img.shields.io/github/v/release/rustmailer/bichon" alt="Release">
  </a>
  <a href="https://hub.docker.com/r/rustmailer/bichon">
    <img src="https://img.shields.io/docker/v/rustmailer/bichon?label=docker" alt="Docker">
  </a>
  <a href="LICENSE">
    <img src="https://img.shields.io/badge/license-AGPLv3-blue.svg" alt="License">
  </a>
  <a href="https://discord.gg/Bq4M2cDmF4">
    <img src="https://img.shields.io/badge/Discord-Join%20Server-7289DA?logo=discord&logoColor=white" alt="Discord">
  </a>
  <a href="https://x.com/rustmailer">
    <img src="https://img.shields.io/twitter/follow/rustmailer?style=social" alt="Follow on X">
  </a>
</p>

<p align="center">A self-hosted email archiving server built in Rust. Download emails from IMAP accounts, builds a full-text search index, and serves a REST API with an embedded WebUI. Purpose-built for long-term preservation, unified cross-account search, and programmatic access to archived email. The same archiving core also ships as <strong>Bichon Desktop</strong>, a free single-user app for Windows and macOS.</p>

<p align="center">
  <img src="assets/readme-pro-demo.gif" alt="Bichon Pro quick tour: dashboard with 10 accounts and 5,000 emails, account list, mailbox, search, attachments, document library with e-invoices, invoice details and analytics" width="900"/>
  <br/>
  <em>Bichon Pro quick tour — 10 accounts, 5,000 archived emails (search, document library, e-invoice details and analytics)</em>
</p>

## Videos

<table>
  <tr>
    <td width="50%" align="center">
      <a href="https://youtu.be/MNULtqsrIBk">
        <img src="https://img.youtube.com/vi/MNULtqsrIBk/maxresdefault.jpg" alt="Bichon product tour" width="420"/>
      </a><br/>
      <strong>Bichon product tour</strong><br/>
      <sub>Dashboard, mailbox, search, analytics, integrity, governance and backup</sub>
    </td>
    <td width="50%" align="center">
      <a href="https://youtu.be/NhR-22T5ycU">
        <img src="https://img.youtube.com/vi/NhR-22T5ycU/maxresdefault.jpg" alt="Built-in IMAP server" width="420"/>
      </a><br/>
      <strong>Built-in IMAP server</strong><br/>
      <sub>Use Thunderbird or any IMAP client, Access Token auth and virtual top-level folders</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <a href="https://youtu.be/sw5JLue49LY">
        <img src="https://img.youtube.com/vi/sw5JLue49LY/maxresdefault.jpg" alt="Document library and e-invoices" width="420"/>
      </a><br/>
      <strong>Document library &amp; e-invoices</strong><br/>
      <sub>Automatic e-invoice extraction, filters, tags and ZIP/CSV export</sub>
    </td>
    <td width="50%" align="center">
      <a href="https://youtu.be/19x3FN3G1w0">
        <img src="https://img.youtube.com/vi/19x3FN3G1w0/maxresdefault.jpg" alt="AI access for your archive (MCP)" width="420"/>
      </a><br/>
      <strong>AI access for your archive (MCP)</strong><br/>
      <sub>Scoped, read-only MCP access from Claude Desktop, Cursor and other clients</sub>
    </td>
  </tr>
</table>

<p align="center">
  <a href="https://bichon.rustmailer.com/videos"><strong>▶ Watch all videos</strong></a>
</p>

<p align="center">
  <sub>More: <a href="https://youtu.be/4wto1sdc65w">Attachment search</a> · <a href="https://youtu.be/CDJddC3fsmE">Keycloak</a> · <a href="https://youtu.be/cSPf-kF4w9w">Authentik</a> · <a href="https://youtu.be/MBme_YptKUs">Zitadel</a> · <a href="https://youtu.be/RBciys7ZSuM">Kanidm</a> · <a href="https://youtu.be/eeFaU35AhBI">LDAP</a></sub>
</p>

> [!NOTE]
> Bichon is an **archiver**, not an email client. It does not send, compose, forward, or reply to emails. Its optional SMTP server is for **receiving** emails only.

<p align="center">
  <a href="https://bichon.rustmailer.com"><strong>Website</strong></a> ·
  <a href="https://bichon.rustmailer.com/docs"><strong>Documentation</strong></a> ·
  <a href="https://bichon.rustmailer.com/docs/quick-start"><strong>Quick Start</strong></a> ·
  <a href="https://bichon.rustmailer.com/docs/api-reference"><strong>API Reference</strong></a> ·
  <a href="https://bichon.rustmailer.com/desktop"><strong>Bichon Desktop</strong></a> ·
  <a href="SECURITY.md"><strong>Security</strong></a>
</p>

## Features

- **IMAP archiving** — multiple accounts with password or OAuth 2.0 (XOAUTH2) login, incremental UID sync, gap-fill repair, UIDVALIDITY rebuilds, per-account schedules, archive scoping and SOCKS5 routing.
- **Full-text search** — search subject, body, senders, recipients and attachment metadata; filter by date, size, folder and tags; reconstruct threads; browse an aggregated contact list.
- **Attachment search** — attachment metadata in the Community edition; full attachment **content** indexing on Pro.
- **Document library (Pro/Enterprise, Desktop Pro)** — automatically detects e-invoices in archived attachments (EN 16931 UBL/CII, ZUGFeRD/Factur-X PDF and NF-e XML), extracts supplier, VAT IDs, dates and totals, and supports tags, batch updates and ZIP/CSV/manifest export. See the [document library guide](https://bichon.rustmailer.com/docs/pro/documents).
- **Embedded storage** — Tantivy for search, bichon-blob for content-addressed blobs and memdb for metadata. Zstd compression, BLAKE3 deduplication, zero external dependencies.
- **Import & export** — EML, MBOX (including the Gmail variant), Thunderbird profiles and Outlook PST; MBOX export; WebUI upload; bulk restore back to the source IMAP server.
- **SMTP receiver** — receive mail at delivery time into local accounts, including mail deleted from the source before the first sync. Tenant-wide journaling is Enterprise.
- **Message lifecycle** — tags, remote-content blocking, message repair, source-mailbox cleanup, retention and background batch deletion.
- **Backup & restore** — incremental, content-addressed backups to S3-compatible storage or a local directory, with per-restore-point manifests and retention.
- **Access control** — RBAC with custom roles, account-level isolation, MFA/TOTP and scoped API tokens.
- **Compliance** — audit trail, legal hold, retention locks, GDPR erasure and dual control (Pro/Enterprise).
- **Interfaces** — WebUI in 21 languages, OpenAPI 3.0 at `/api-docs`, plus `bichon-cli` and `bichon-admin`.
- **Deployment** — a single Rust binary or Docker image; no external database, search engine or message queue.

## Bichon Desktop (Windows & macOS)

Bichon Desktop is a separate single-user desktop application built on the same archiving core — no server, no account needed, with the archive stored locally on your computer. It is **free by default** for personal and commercial use; an optional one-time **Desktop Pro** licence unlocks MCP, attachment text search, the document library and integrity checks, and every new install includes an opt-in 14-day Pro trial. When Pro is inactive the app keeps syncing and working, and existing Pro data stays readable and exportable. Desktop licences are separate from the Bichon Pro / Enterprise server licences.

Downloads (`.msi` for Windows, `.dmg` for macOS Apple Silicon / Intel) are published on [`rustmailer/bichon-pro-release`](https://github.com/rustmailer/bichon-pro-release/releases/latest); more on the [Bichon Desktop page](https://bichon.rustmailer.com/desktop).

## Editions and Product Philosophy

> **Bichon Server ships in three editions built on one shared core. Bichon Desktop is a separate Windows & macOS app built on the same core.**

**Community** is the open-source AGPL-3.0 build — powered by the full archiving engine, not a reduced demo. It is a complete, usable, and actively maintained open-source product in its own right.

> [!IMPORTANT]
> Community is not a trial of Pro, nor does it imply that every Pro feature will eventually be released for free.

**Pro** and **Enterprise** add commercial capabilities on top of Community. All three editions share the same underlying architecture and data format. Switching between editions is a binary replacement against the same data root, not a data migration.

| Feature | Community | Pro | Enterprise |
|---|:---:|:---:|:---:|
| **Core archiving** — IMAP sync, full-text search, storage, backup, import/export, WebUI, REST API | ✓ | ✓ | ✓ |
| Storage accounts | Unlimited | By account tier | By account tier |
| Attachment metadata search | ✓ | ✓ | ✓ |
| PDF / Word attachment full-text search | — | ✓ | ✓ |
| Document library & e-invoice extraction (UBL, CII, ZUGFeRD, NF-e) | — | ✓ | ✓ |
| Tamper-evident audit log | — | ✓ | ✓ |
| Email integrity checks & compliance export verification | — | ✓ | ✓ |
| Audit backup, integrity snapshots & restore drills | — | ✓ | ✓ |
| Cross-account analytics with saved views | — | ✓ | ✓ |
| OIDC single sign-on, with custom CA trust (2.5.0) | — | ✓ | ✓ |
| LDAP / Active Directory sign-in | — | ✓ | ✓ |
| Built-in read-only IMAP server | — | ✓ | ✓ |
| View accounts (read-only, filter-scoped access) | — | ✓ | ✓ |
| MCP server for AI assistants (Streamable HTTP) | — | ✓ | ✓ |
| White-label branding | — | ✓ | ✓ |
| **Compliance suite** — legal hold, retention locks, GDPR erasure, evidence pack, RFC 3161 anchoring, SIEM forwarding, compliance dashboard | — | — | ✓ |
| Dual-control approvals, break-glass & compliance officer role | — | — | ✓ |
| SMTP journaling | — | — | ✓ |

The full per-feature comparison is in [Editions](https://bichon.rustmailer.com/docs/editions). Pro and Enterprise licenses are tiered by account count — 1–10 up to 200–299 accounts, with larger deployments quoted individually; storage and archived message volume are not metered in any edition. Prices are on the [pricing page](https://bichon.rustmailer.com/pricing).

> [!NOTE]
> **Trying Pro or Enterprise?** The commercial binaries are published as GitHub Release assets on [`rustmailer/bichon-pro-release`](https://github.com/rustmailer/bichon-pro-release/releases/latest) (Windows, Linux x64/arm64, macOS), and as the [`rustmailer/bichon-pro`](https://hub.docker.com/r/rustmailer/bichon-pro) and [`rustmailer/bichon-enterprise`](https://hub.docker.com/r/rustmailer/bichon-enterprise) Docker images. Both start a 30-day trial with no license required.

## Quick Start

```bash
docker pull rustmailer/bichon:latest

mkdir -p ./bichon-data

docker run -d \
  --name bichon \
  --restart unless-stopped \
  -p 15630:15630 \
  -v $(pwd)/bichon-data:/data \
  --user 1000:1000 \
  -e BICHON_ROOT_DIR=/data \
  -e BICHON_ENCRYPT_PASSWORD=your-secure-password-here \
  rustmailer/bichon:latest
```

Open **[http://localhost:15630](http://localhost:15630)**.

> [!IMPORTANT]
> Default login: username `admin`, password `admin@bichon`. On the first local sign-in the default password grants no session: the WebUI requires you to set a new administrator password before it opens. If you are locked out, reset it with `bichon-admin`.

Docker Compose, binary installation, source builds and the full setup guide are in **[Quick Start](https://bichon.rustmailer.com/docs/quick-start)**.

## Documentation

Full documentation lives at **[bichon.rustmailer.com/docs](https://bichon.rustmailer.com/docs)**.

| Topic | Guides |
|---|---|
| Install & configure | [Quick Start](https://bichon.rustmailer.com/docs/quick-start) · [Configuration](https://bichon.rustmailer.com/docs/configuration) |
| Accounts & sync | [Account Setup](https://bichon.rustmailer.com/docs/account-setup) · [Accounts](https://bichon.rustmailer.com/docs/accounts) · [Archive Filters](https://bichon.rustmailer.com/docs/archive-filters) · [Source Cleanup](https://bichon.rustmailer.com/docs/source-cleanup) |
| Search & messages | [Search](https://bichon.rustmailer.com/docs/search) · [Batch Deletion](https://bichon.rustmailer.com/docs/batch-delete) · [Message Repair](https://bichon.rustmailer.com/docs/message-repair) |
| Users & security | [Authentication](https://bichon.rustmailer.com/docs/authentication) · [Users & Access](https://bichon.rustmailer.com/docs/users-access) · [Security Policy](SECURITY.md) |
| Security & trust | [Security overview](https://bichon.rustmailer.com/security) · [Vulnerability disclosure](https://bichon.rustmailer.com/docs/trust/disclosure) · [Trust & assurance](https://bichon.rustmailer.com/docs/trust) |
| Import, export & CLI | [Import & Export](https://bichon.rustmailer.com/docs/import-export) · [CLI Tools](https://bichon.rustmailer.com/docs/cli-tools) · [SMTP Receiver](https://bichon.rustmailer.com/docs/smtp-receiver) |
| Operations | [Storage & Backup](https://bichon.rustmailer.com/docs/storage-backup) · [Monitoring](https://bichon.rustmailer.com/docs/monitoring) · [Migration](https://bichon.rustmailer.com/docs/migration) · [FAQ](https://bichon.rustmailer.com/docs/faq) |
| Architecture & API | [Architecture](https://bichon.rustmailer.com/docs/architecture) · [Content Deduplication](https://bichon.rustmailer.com/docs/content-deduplication) · [API Reference](https://bichon.rustmailer.com/docs/api-reference) |
| Editions & licensing | [Editions](https://bichon.rustmailer.com/docs/editions) · [Licensing](https://bichon.rustmailer.com/docs/licensing) |
| Pro & Enterprise | [Analytics](https://bichon.rustmailer.com/docs/pro/analytics) · [Document Library](https://bichon.rustmailer.com/docs/pro/documents) · [SSO](https://bichon.rustmailer.com/docs/pro/sso) · [MCP](https://bichon.rustmailer.com/docs/pro/mcp) · [Legal Hold](https://bichon.rustmailer.com/docs/enterprise/legal-hold) · [Dual Control](https://bichon.rustmailer.com/docs/enterprise/dual-control) |
| Desktop | [Bichon Desktop](https://bichon.rustmailer.com/desktop) · [Document Library](https://bichon.rustmailer.com/docs/pro/documents) |
| Contributing | [Contributing](https://bichon.rustmailer.com/docs/contributing) |

## Tech Stack

Rust (Tokio, Poem, Tantivy, bichon-blob, memdb) on the backend; React, TypeScript and Vite in the WebUI. See [Architecture](https://bichon.rustmailer.com/docs/architecture) for the design.

## Roadmap

Planned work is tracked in [GitHub Issues](https://github.com/rustmailer/bichon/issues). Community interest — 👍 reactions and comments on an issue — helps us prioritize it.

## Security

We welcome good-faith security research, but please report suspected vulnerabilities **privately** — do not open a public issue, pull request or discussion. Read the full [Security Policy](SECURITY.md) for supported versions, scope, what makes a helpful report, common non-vulnerability categories and safe harbor, or email `rustmailer.git@gmail.com`. The security overview and trust documentation are at [bichon.rustmailer.com/security](https://bichon.rustmailer.com/security). There is no paid bug bounty.

## Contributing

Contributions of all kinds are welcome. Read the [Contributing guide](https://bichon.rustmailer.com/docs/contributing) first; by submitting a Pull Request you agree to the terms of the [Contributor License Agreement](CLA.md).

- Open an issue before starting a new feature or a large fix.
- Keep each PR to one logical change, and include tests for new or fixed behavior.
- Join the [Discord](https://discord.gg/Bq4M2cDmF4) for questions and design discussions.

## Support Bichon

Bichon is an open-source project built together with its community. If Bichon is useful to you, here are three free ways to support the project, plus a way to back it financially:

- **Star the repository** — a [star on GitHub](https://github.com/rustmailer/bichon) is free, takes a second, and helps other people discover the project.
- **Submit issues and share your experience** — report bugs and request features on [GitHub Issues](https://github.com/rustmailer/bichon/issues), and share how you use Bichon in the community. Feedback shapes what gets built next.
- **Share it with someone who needs it** — if you know someone looking for a self-hosted email archive, point them to Bichon.
- **Sponsor the project** — direct financial support via [GitHub Sponsors](https://github.com/sponsors/rustmailer) or [Buy Me a Coffee](https://buymeacoffee.com/rustmailer) helps cover development and maintenance time.

## License

Bichon is licensed under the [GNU Affero General Public License v3.0](LICENSE).
Copyright &copy; 2025–2026 [rustmailer.com](https://rustmailer.com)

## Star History

[![Star History Chart](https://api.star-history.com/svg?repos=rustmailer/bichon&type=Date)](https://star-history.com/#rustmailer/bichon&Date)

## Contributors

Thanks to everyone who has contributed to Bichon.

[![Contributors](https://contrib.rocks/image?repo=rustmailer/bichon&max=100)](https://github.com/rustmailer/bichon/graphs/contributors)
