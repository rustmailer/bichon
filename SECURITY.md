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
- **GitHub Security Advisory:** if private vulnerability reporting is enabled
  for this repository, use **Security → Report a vulnerability**
  (<https://github.com/rustmailer/bichon/security/advisories/new>). Email
  always works as a fallback.
- **Do not** open a public GitHub issue, pull request, discussion or social
  media post for a suspected vulnerability.
- A machine-readable `security.txt` is published at
  <https://bichon.rustmailer.com/.well-known/security.txt>.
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
- a realistic impact statement — what an attacker gains that they could not do
  before;
- why the issue is not solely dependent on a knowingly unsafe or explicitly
  optional configuration;
- any suggested fix or mitigation, if you have one;
- how you would like to be credited, or whether you prefer to remain
  anonymous.

Reports that are specific, reproducible and grounded in the actual behavior of
the current code are easiest to validate and fix.

### What to expect

This is a small independent project, so response is **best effort**:

- We aim to acknowledge a report within **10 days**.
- We will investigate, ask clarifying questions if needed, and share our
  assessment and fix plan where practical.
- We will coordinate a disclosure date with you and ask that you do not
  publish details before a fix or mitigation is available and both sides have
  agreed on timing.
- **No bug bounty:** there is no monetary reward program. We are happy to
  credit reporters in release notes/advisories if requested.

## Security issues vs product behavior

Please do not use the security channel for a product bug, surprising behavior,
or a request for stricter controls, even if a permission check or API response
looks inconsistent. Use GitHub Issues or Discord for those instead. A valid
bug is not necessarily a vulnerability.

A security report should show concrete, meaningful harm from unauthorized
access, action, or service disruption beyond what existing permissions, prior
sharing, or documented behavior allow. Reports based only on a code-path
difference, a hypothetical attacker, or a hardening preference may be closed
without extended review.

## AI-assisted submissions

AI tools can be useful for security research, but they can also produce
plausible-sounding reports that do not reflect actual vulnerabilities. If you
use AI tools to help draft or investigate a report, please disclose this and
verify the result yourself before submitting. Make sure the report:

- identifies a real code path in this repository;
- includes a real reproduction against a current release, not just a
  theoretical concern;
- demonstrates realistic impact;
- accounts for existing permission checks, configuration requirements and
  documented trust boundaries;
- is about Bichon itself, not a hypothetical deployment, fork, custom build,
  reverse proxy, third-party client or external service, unless you can show a
  direct Bichon vulnerability.

Submitting unverified AI-generated claims creates unnecessary review work and
slows down handling of legitimate reports.

## Common reasons reports are closed

We may close reports that are:

- missing reproduction steps, affected version, or a realistic impact;
- best-practice or hardening recommendations presented as vulnerabilities;
- theoretical claims without a demonstrated exploit path;
- dependent on administrator-controlled, explicitly optional, or documented
  unsafe configuration;
- based on privileges the caller already legitimately holds;
- limited to unsupported versions, forks or modified builds;
- about third-party software, integrations, deployment choices or client
  applications without a demonstrable Bichon vulnerability;
- duplicates;
- UI bugs, feature requests, usability issues or support requests submitted
  through the security channel;
- generic scanner or AI output that has not been confirmed against the
  current codebase and a real deployment scenario.

## Common non-vulnerability categories

The following are not treated as vulnerabilities unless accompanied by a
concrete, reproducible impact:

- **Archive and backup storage are not encrypted at rest.** The message blobs,
  Tantivy indexes, `memdb` metadata and backup payloads are stored in
  plaintext, as documented at <https://bichon.rustmailer.com/security>.
  `BICHON_ENCRYPT_PASSWORD` protects stored IMAP/OAuth/S3 secrets only — not
  the archive. A request to encrypt the archive is a feature request, not a
  vulnerability, unless you show that a secret the documentation says is
  protected (for example an IMAP password or access token) can be recovered
  without the encryption password or running-process access.
- **Information already exposed by the caller's role.** Existence, counts,
  identifiers or metadata that a user's existing account access map or View
  scope already permits, without access to message content they should not
  read or an unintended privileged action.
- **Actions permitted by a trusted role.** System administrators managing
  users, roles and configuration, or account managers managing their accounts,
  are trusted permissions unless you show a documented boundary is crossed —
  for example a `system:root` role without mail-content permission reading
  mail (that is in scope).
- **Documented deployment responsibilities.** Plain HTTP without TLS, an
  exposed reverse proxy, default credentials kept after the forced change,
  unencrypted disk or backups when disk-level encryption was expected, or
  untrusted-proxy header handling when `BICHON_TRUSTED_PROXIES` is not
  configured for your proxy.
- **Administrator-configured external endpoints.** SIEM, TSA, LDAP/OIDC, S3
  backup or IMAP servers supplied by an administrator are a documented trust
  boundary, unless a non-administrator can set or influence them.
- **Missing optional hardening or resource limits** presented without a
  concrete bypass or impact.
- **Code-pattern or library-presence claims** without a working exploit.

## Transparency and expectations

We may publish anonymized examples or categories of rejected reports to clarify
our review standards and help good-faith reporters send actionable findings. A
mistaken report made in good faith is not misconduct; however, repeatedly
submitting low-quality or bad-faith reports may be ignored or restricted.

Please use the security channel only for security vulnerabilities in Bichon.
Do not use it for support questions, general bug reports, feature requests,
browser compatibility issues, or issues in third-party apps, reverse proxies
and deployment tooling unless you can demonstrate a Bichon vulnerability.

We review reports as time permits. Submission does not guarantee that a report
is valid, in scope, or will result in a fix. Reports that do not describe a
reproducible product-level issue may be closed without extended back-and-forth.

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

## Acknowledgements

We thank the following researchers for responsibly reporting security issues:

- **Zackary Loevseth** — reported the long-token trigram search memory
  exhaustion issue fixed after 2.5.0.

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
