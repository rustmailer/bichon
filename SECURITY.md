# Security Policy — Bichon Community Edition

Bichon Community Edition is the open-source (AGPLv3) self-hosted email
archiver. This policy covers the community server, core engine, WebUI, CLI and
admin tools in this repository.

Bichon **Pro** and **Enterprise** are paid, closed-source editions built on
this same core engine. If you find an issue that affects Pro/Enterprise (or
is in shared code), please report it privately to the same address; we will
route it appropriately.

## Supported versions

Security fixes are issued for the **latest published release**. The current
release line is **2.4.x**. We do not maintain a separate long-term-support
(LTS) branch; upgrade to the latest release for security fixes.

## Reporting a vulnerability

- **Email:** `rustmailer.git@gmail.com` (private security inbox)
- **Do not** open a public GitHub issue, pull request, discussion or social
  media post for a suspected vulnerability.
- A machine-readable `security.txt` will be published at
  <https://bichon.rustmailer.com/.well-known/security.txt> as part of the
  website deployment.
- Encryption: a PGP key for sensitive reports is available on request; email
  us a short note and we will send the key/fingerprint. Do not fabricate or
  assume a key fingerprint from this file.

### What to include

Please include as much of the following as you can:

- affected version/build and deployment mode (single binary, Docker,
  reverse proxy, etc.);
- affected component or endpoint (IMAP sync, search, import/export,
  attachments, backup/restore, WebUI, authentication, RBAC, MCP if enabled,
  CLI/admin);
- a clear description of the issue and its security impact;
- prerequisites/configuration (roles involved, account access map, proxy/TLS
  settings, optional integrations);
- step-by-step reproduction or a minimal proof of concept without real
  third-party mail data;
- any suggested fix or mitigation, if you have one;
- how you would like to be credited, or whether you prefer to remain
  anonymous.

### What to expect

This is a small independent project, so response is **best effort**:

- We aim to acknowledge a report within **3 business days**.
- We will investigate, ask clarifying questions if needed, and share our
  assessment and fix plan where practical.
- We will coordinate a disclosure date with you and ask that you do not
  publish details before a fix or mitigation is available and both sides have
  agreed on timing.
- **No bug bounty:** there is no monetary reward program. We are happy to
  credit reporters in release notes/advisories if requested.

## Scope

**In scope** (when it could affect other deployments):

- the community server, core engine, WebUI, CLI and admin tools;
- authentication, session/API token lifecycle and token revocation;
- RBAC, account access maps, view-account scoping and role/account grant
  checks, including cross-account read/download/delete/export boundaries;
- import/export parsing of untrusted EML, MBOX, PST and attachments;
- backup and restore handling;
- cryptographic and TLS handling, including inbound HTTPS and outbound
  IMAP/S3/OAuth TLS;
- release-integrity issues affecting published binaries or checksums.

**Out of scope** (unless you are pointing out that product documentation or
defaults are misleading):

- attacks requiring host/root/OS access, physical access, or a compromised
  administrator workstation;
- social engineering, phishing, spam or volumetric denial-of-service against
  a particular deployment;
- vulnerabilities in third-party systems you configured (IMAP provider, S3
  provider, OIDC IdP, webhook receiver, etc.);
- your own deployment misconfiguration (exposed reverse proxy, plain HTTP
  without TLS, default credentials kept after the forced change, unencrypted
  disk/backups when disk-level encryption was expected);
- issues in Pro/Enterprise-only closed-source modules should still be sent to
  the same private address rather than posted publicly.

Please do **not** test against deployments or mail archives you do not own or
have explicit permission to assess, and do not access, modify or exfiltrate
another person's data.

## Safe harbor

We will not pursue legal action or ask platform providers to remove activity
for good-faith security research conducted in accordance with this policy,
provided you:

- only test accounts/systems you own or are authorized to test;
- avoid privacy violations, data destruction, service disruption and
  persistence on systems you do not own;
- give us a reasonable opportunity to fix the issue before public disclosure;
- stop testing and report promptly if you encounter real user data.

This safe-harbor statement is limited to the extent permitted by applicable
law and does not authorize testing of third-party systems or services.

## Transparency

Bichon's trust documentation — outbound connection inventory, data handling,
offline/air-gap guidance and verification steps — is published at:

- <https://bichon.rustmailer.com/docs/trust>
- <https://bichon.rustmailer.com/security>

Bichon ships no telemetry, no crash reporting and no first-party call-home or
license activation server; license verification is offline. We do not hold
ISO 27001, SOC 2 or an independent audit of the software, and we state what
our controls can and cannot prove rather than implying certification. The
Community Edition source is available in this repository for review; the
Pro/Enterprise modules are closed-source.
