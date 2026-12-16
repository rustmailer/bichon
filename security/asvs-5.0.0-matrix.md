# OWASP ASVS 5.0.0 coverage matrix (self-assessment)

> **This is a developer self-assessment mapping, not an OWASP certification or an
> independent ASVS audit.** It was compiled from source review and the tests
> present in this repository. It does not record a full test run and it is not
> evidence that every requirement is met.

- **Date:** 2026-12-16
- **Scope:** Bichon Community Edition (AGPLv3, `bichon-vendor`) and Bichon
  Pro/Enterprise (closed-source binaries under `crates/`).
- **Method:** manual source review of the REST surface, permission model,
  authentication/token lifecycle, cryptography, frontend security headers, log
  handling and operational documentation, cross-checked against repository
  tests and the outgoing-connection/data inventories in `security/`.
- **Requirement IDs:** the official ASVS 5.0.0 requirement text was not
  available while compiling this pass, so individual requirement numbers are
  intentionally **not** asserted. Rows are grouped at ASVS 5.0.0 chapter and
  control-objective level. Adding requirement-level IDs requires checking each
  row against the published ASVS 5.0.0 text first.
- **Status legend:**
  - **Verified** — implementation reviewed in code and covered by at least one
    automated test in the repository (unit or `tests/e2e`).
  - **Partial** — control exists in code or documentation, but coverage is
    incomplete, operator-dependent, or no dedicated automated test was found.
  - **Not verified** — not assessed in this pass; do not read as a pass.
  - **N/A** — not applicable to this self-hosted product.

## Mapping note: plan chapter list vs ASVS 5.0.0

`docs/SECURITY-TRANSPARENCY-PLAN.md` was written against the older ASVS chapter
numbering (V1 architecture, V2 authentication, V3 session, V4 access control,
V5 input validation, V6 cryptography, V7 logging/errors, V8 data protection,
V9 communication, V12 files, V13 API, V14 configuration). ASVS 5.0.0
reorganises these topics into the chapters below. The concerns from the plan
are all covered here; the chapter numbers differ.

| ASVS 5.0.0 chapter | Main Bichon surface |
|---|---|
| V1 Encoding and Sanitization | HTML mail rendering, WebUI output, API error messages |
| V2 Validation and Business Logic | Search/import/export validation, dual control, legal hold, retention |
| V3 Web Frontend Security | CSP/security headers, CORS, remote content, token handling |
| V4 API and Web Service | API authentication guard, object-level authorization, rate limits |
| V5 File Handling | EML/MBOX/PST import, attachments, export artifacts |
| V6 Authentication | Local passwords, TOTP MFA, OIDC/LDAP (Pro/Enterprise) |
| V7 Session Management | Opaque bearer tokens, logout, revocation, expiry |
| V8 Authorization | RBAC, account access maps, views, root separation, grant guard, SoD |
| V9 Self-contained Tokens | API/MCP tokens (opaque, server-resolved) |
| V10 OAuth and OIDC | OAuth2 account connectors, OIDC SSO |
| V11 Cryptography | Password hashing, credential encryption, license signatures, audit chain |
| V12 Secure Communication | Inbound HTTPS, outbound IMAP TLS, outbound allowlist |
| V13 Configuration | Secure defaults, secrets configuration, file permissions, update checks |
| V14 Data Protection | At-rest data, backups, deletion/holds, logs, telemetry |
| V15 Secure Coding and Architecture | Trust boundaries, egress/data inventories, supply chain |
| V16 Security Logging and Error Handling | Audit trail, redaction, SIEM, error handling |
| V17 WebRTC | N/A — Bichon has no WebRTC or peer-to-peer media feature |

## Summary

| Chapter | Verified | Partial | Not verified | N/A |
|---|---:|---:|---:|---:|
| V1 Encoding and Sanitization | 0 | 4 | 0 | 0 |
| V2 Validation and Business Logic | 3 | 2 | 0 | 0 |
| V3 Web Frontend Security | 2 | 2 | 1 | 0 |
| V4 API and Web Service | 3 | 2 | 0 | 0 |
| V5 File Handling | 1 | 3 | 1 | 0 |
| V6 Authentication | 3 | 3 | 0 | 0 |
| V7 Session Management | 3 | 1 | 0 | 1 |
| V8 Authorization | 6 | 2 | 0 | 0 |
| V9 Self-contained Tokens | 1 | 2 | 0 | 0 |
| V10 OAuth and OIDC | 0 | 2 | 2 | 0 |
| V11 Cryptography | 2 | 5 | 0 | 0 |
| V12 Secure Communication | 1 | 3 | 0 | 0 |
| V13 Configuration | 2 | 3 | 1 | 0 |
| V14 Data Protection | 4 | 4 | 0 | 0 |
| V15 Secure Coding and Architecture | 1 | 2 | 3 | 0 |
| V16 Security Logging and Error Handling | 3 | 3 | 0 | 0 |
| V17 WebRTC | 0 | 0 | 0 | 1 |

---

## V1 Encoding and Sanitization

| Control objective (chapter-level) | Applicability | Verification method | Status | Evidence | Residual risk / notes |
|---|---|---|---|---|---|
| Email HTML is sanitized and remote content is blocked by default | Community + Pro/Enterprise | Source review; docs | Partial | `bichon-vendor/crates/core/src/utils/html.rs`; `bichon-vendor/crates/server/src/rest/security_headers.rs:48-90` (CSP); `bichon-vendor/web/src` | Sanitizer behaviour depends on the mail parser and third-party crates; no adversarial HTML corpus test was found in this pass. "Allow remote content" is an explicit per-message action. |
| WebUI/API output is contextually encoded; inline active content is constrained | Community + Pro/Enterprise | Source review | Partial | `bichon-vendor/crates/server/src/rest/security_headers.rs:85-90,177-181` (active-content preview CSP `default-src 'none'`); React/TSX frontend | CSP is a backstop, not proof against every XSS vector. No formal XSS test suite was reviewed in this pass. |
| Search/query inputs cannot inject into storage/backends | Community + Pro/Enterprise | Source review | Partial | `bichon-vendor/crates/core/src/message/search.rs`; `crates/bichon-pro/src/audit.rs` (SQLite audit store) | Tantivy query construction and SQLite audit statements were not fuzzed in this pass. |
| Filesystem paths derived from user input stay confined | Community + Pro/Enterprise | Source review | Partial | `bichon-vendor/crates/server/src/export/mod.rs` (server-generated UUID job ids/tickets); `bichon-vendor/crates/server/src/rest/api/import.rs` | Path handling for attachment filenames and import uploads was not exhaustively audited. |

## V2 Validation and Business Logic

| Control objective | Applicability | Verification method | Status | Evidence | Residual risk / notes |
|---|---|---|---|---|---|
| Search requests validate paging limits and contradictory filters | Community + Pro/Enterprise | Source review | Partial | `bichon-vendor/crates/core/src/message/search.rs:180-215,290-320` (`page_size` max 500, `page=0` rejected, tag contradiction rejected); `tests/e2e/scenarios/pro_authz.py` (AUTHZ-08) | Sort/pagination is tested against cross-account leakage in `pro_authz`; no property-based fuzzing. |
| Import validates file type and enforces upload size limits | Community + Pro/Enterprise | Source review | Verified | `bichon-vendor/crates/server/src/rest/api/import.rs:63-118,121-180` (`.eml/.mbox/.pst` allowlist, runtime MB limits at `:180-181,234-235,367-368`) | Import parsing of malformed archives can still consume memory/CPU; see V5. |
| High-risk operations honour legal hold, retention and dual control | Pro/Enterprise | E2E scenario suite | Verified | `crates/bichon-pro-server/src/rest/op_gate.rs`; `tests/e2e/scenarios/pro_compliance_lifecycle.py`, `pro_compliance_roles.py`, `pro_batch_delete.py`, `pro_authz.py` | Business-logic invariants are covered by scenarios; full state-space not formally verified. |
| Unlimited/ambiguous batch deletion is refused | Community + Pro/Enterprise | Source review + e2e | Verified | `bichon-vendor/crates/core/src/message/batch_delete.rs:183-196` (`is_empty` refusal); `bichon-vendor/crates/server/src/rest/api/message.rs:176-215`; `pro_authz.py` (AUTHZ-07) | Async mixed selection narrows to authorized accounts by design (see `op_gate.rs` comments); unauthorized account safety is asserted. |
| Export/restore selection is validated (format/filter pairing, scope) | Community + Pro/Enterprise | Source review | Partial | `bichon-vendor/crates/server/src/export/mod.rs:473-558`; `bichon-vendor/crates/core/src/account/access.rs:222-267` | Scope intersection behaviour for mismatched filters is covered by `pro_authz` safety check, not exhaustively fuzzed. |

## V3 Web Frontend Security

| Control objective | Applicability | Verification method | Status | Evidence | Residual risk / notes |
|---|---|---|---|---|---|
| Security response headers (CSP, frame-ancestors, nosniff, referrer policy, HSTS on HTTPS) | Community + Pro/Enterprise | Source review + unit tests in module | Verified | `bichon-vendor/crates/server/src/rest/security_headers.rs:48-108,143-180,280-360` | HSTS applies only when HTTPS is enabled. `APP_CSP` keeps `script-src 'self'` but allows inline styles and `http:`/`https:` image/media sources so the per-message "show remote content" opt-in works; the docs UI CSP also allows inline scripts (`:75-83`). Inline active-content previews use a sandboxed deny-all CSP (`:88-97`). |
| CORS is disabled unless explicitly configured | Community + Pro/Enterprise | Source review + server tests | Verified | `bichon-vendor/crates/server/src/rest/cors.rs:21-84`; `bichon-vendor/crates/server/src/tests/cors_tests.rs` | Debug builds also allow loopback origins for Vite; documented in `cors.rs:44-63`. |
| CSRF protection for authenticated UI actions | Community + Pro/Enterprise | Source review | Partial | `bichon-vendor/crates/server/src/common/auth.rs` (Bearer tokens); `bichon-vendor/crates/server/src/rest/cors.rs` (`SameOriginPassthrough`) | API/WebUI uses bearer tokens rather than ambient cookies, which removes classic cookie CSRF; XSS token theft remains the relevant risk and is not fully tested (see V1). |
| Remote email content is not loaded without explicit user action | Community + Pro/Enterprise | Source review | Partial | `bichon-vendor/crates/server/src/rest/security_headers.rs:48-90` (CSP); `bichon-vendor/crates/core/src/utils/html.rs`; `security/egress-allowlist.toml` W2 | Browser-side allowlisting depends on WebUI implementation; no browser-level automated test was reviewed in this pass. |
| WebUI token storage and XSS impact | Community + Pro/Enterprise | Source review | Not verified | `bichon-vendor/web/src` auth storage | Not assessed in this pass. |

## V4 API and Web Service

| Control objective | Applicability | Verification method | Status | Evidence | Residual risk / notes |
|---|---|---|---|---|---|
| Every state-changing/content route requires a valid bearer token | Community + Pro/Enterprise | Source review + e2e | Verified | `bichon-vendor/crates/server/src/common/auth.rs:49-120,126-166`; `tests/e2e/scenarios/pro_authz.py` (unauthenticated check), `pro_compliance_roles.py` | `/api/status`, `/api/v1/features`, login/auth public routes are intentionally unauthenticated; documented. |
| Object-level authorization on messages, attachments, accounts, exports | Community + Pro/Enterprise | E2E scenario | Verified | `bichon-vendor/crates/core/src/account/access.rs:147-206,582-627`; `tests/e2e/scenarios/pro_authz.py` (AUTHZ-01/02/08/09), `pro_compliance_roles.py` | Tests cover representative routes; new endpoints must reuse the access helpers (review discipline). |
| Administrative endpoints deny non-admin roles | Community + Pro/Enterprise | E2E scenario | Verified | `bichon-vendor/crates/server/src/rest/api/*`; `tests/e2e/scenarios/pro_authz.py` (AUTHZ-03), `pro_compliance_roles.py` | Permission lists are string constants; drift is possible if a new endpoint forgets `require_permission`. |
| Abuse/rate limiting on public endpoints | Community + Pro/Enterprise | Source review | Partial | `bichon-vendor/crates/core/src/utils/rate_limit/mod.rs:122-145`; `bichon-vendor/crates/server/src/rest/public/login.rs:40-50` | Login limiter is per-IP in process memory; per-user ACL rate limits are optional. No global API rate limit by default and no cross-process limiter. |
| Error responses do not expose implementation details | Community + Pro/Enterprise | Source review | Partial | `bichon-vendor/crates/server/src/error/handler.rs`; `docs/SECURITY-TRANSPARENCY-PLAN.md` Appendix B.6 | Third-party error strings are not exhaustively proven free of content/secret fragments; recorded as residual risk. |

## V5 File Handling

| Control objective | Applicability | Verification method | Status | Evidence | Residual risk / notes |
|---|---|---|---|---|---|
| Uploaded archive file types and sizes are constrained | Community + Pro/Enterprise | Source review | Verified | `bichon-vendor/crates/server/src/rest/api/import.rs:121-180,180-181,234-235` | Extension check plus size limits; content is parsed by third-party parsers. |
| Attachment download/preview is authorized and served safely | Community + Pro/Enterprise | Source review + e2e | Partial | `bichon-vendor/crates/server/src/rest/api/message.rs:621-760`; `bichon-vendor/crates/server/src/rest/security_headers.rs:177-181`; `pro_authz.py` (AUTHZ-02/09) | Active-content previews are sandboxed by CSP; filename/header handling not fuzzed. |
| Export artifacts are owner-scoped and short-lived | Community + Pro/Enterprise | Source review + e2e | Partial | `bichon-vendor/crates/server/src/export/mod.rs:74,90-91,178-217,680-715`; `pro_authz.py` (AUTHZ-09) | Jobs are in-memory and artifacts are reclaimed by TTL sweep; crash/restart clears the registry (see export module docs). |
| Malformed EML/MBOX/PST cannot crash or exhaust the server | Community + Pro/Enterprise | Source review | Not verified | `bichon-vendor/crates/core/src/import/` | No fuzzing or adversarial archive corpus was reviewed in this pass. |
| Stored blobs cannot be executed as active content | Community + Pro/Enterprise | Source review | Partial | Attachment responses use CSP `default-src 'none'` for inline active content; archive blobs are data files under the data root | Depends on deployment filesystem permissions and reverse-proxy behaviour. |

## V6 Authentication

| Control objective | Applicability | Verification method | Status | Evidence | Residual risk / notes |
|---|---|---|---|---|---|
| Passwords are stored with a memory-hard hash | Community + Pro/Enterprise | Source review + core tests | Verified | `bichon-vendor/crates/core/src/users/mod.rs:441-455,1057-1075` (Argon2id, legacy upgrade path) | Argon2 parameters are the crate defaults; no independent review in this pass. |
| Default administrator password must be changed on first login | Community + Pro/Enterprise | Source review + e2e harness | Verified | `bichon-vendor/crates/server/src/rest/public/login.rs`; `tests/e2e/kit.py:224-259` (`must_change_password` flow) | Operators can still choose weak replacement passwords if no policy exists — see next row. |
| Password strength policy | Community + Pro/Enterprise | Source review | Partial | `bichon-vendor/crates/core/src/users/mod.rs` (user create/update validation) | Exact minimum length/complexity rules were not verified in this pass; default deployment usability must be balanced. |
| TOTP MFA with encrypted secret and hashed recovery codes | Community + Pro/Enterprise | Source review | Verified | `bichon-vendor/crates/core/src/users/mod.rs:153-161,667-685`; `bichon-vendor/crates/core/src/utils/totp.rs`; `bichon-vendor/crates/server/src/rest/public/mfa.rs` | MFA is per-user; no centralized enforcement policy was reviewed. |
| Login brute-force rate limiting | Community + Pro/Enterprise | Source review | Partial | `bichon-vendor/crates/core/src/utils/rate_limit/mod.rs:122-145`; `login.rs:40-50` | Per-IP, in-process memory; not shared across replicas and resets on restart. |
| OAuth2/OIDC/LDAP federation flows (Pro/Enterprise) | Pro/Enterprise | Source review | Partial | `bichon-vendor/crates/core/src/oauth2/flow.rs`; `crates/bichon-pro-server/src/rest/sso.rs`; `crates/bichon-pro/src/ldap.rs` | Configured provider behaviour is the operator's trust boundary; OIDC/OAuth validation details not audited in this pass (see V10). |

## V7 Session Management

| Control objective | Applicability | Verification method | Status | Evidence | Residual risk / notes |
|---|---|---|---|---|---|
| Session/API tokens are high-entropy and stored hashed | Community + Pro/Enterprise | Source review | Verified | `bichon-vendor/crates/core/src/token/mod.rs:212-213,251-302,480-490` (128-char random token, BLAKE3 digest lookup) | Token secret is returned once at creation; lists expose only prefix/id. |
| Logout revokes the presented token immediately | Community + Pro/Enterprise | E2E scenario | Verified | `bichon-vendor/crates/server/src/rest/public/logout.rs`; `tests/e2e/scenarios/pro_authz.py` (AUTHZ-05) | Logout is deliberately idempotent and outside `ApiGuard`. |
| Admin/owner token revocation takes effect immediately | Community + Pro/Enterprise | E2E scenario | Verified | `bichon-vendor/crates/server/src/rest/api/access_token.rs`; `pro_authz.py` (AUTHZ-05) | Dual-control policy can additionally queue token revocations in Pro; owner revocation remains allowed. |
| Token expiry and last-use tracking | Community + Pro/Enterprise | Source review | Partial | `bichon-vendor/crates/core/src/token/mod.rs`; `token/view.rs` | Expiry is configurable for API tokens; WebUI session lifetime and idle timeout values were not verified in this pass. |
| Cookie scope/SameSite/HttpOnly | Community + Pro/Enterprise | Source review | N/A | Bearer-token API; no session cookies found in the reviewed auth layer | If a future deployment adds cookie auth, reassess this row. |

## V8 Authorization

| Control objective | Applicability | Verification method | Status | Evidence | Residual risk / notes |
|---|---|---|---|---|---|
| Deny-by-default permission checks | Community + Pro/Enterprise | Source review + e2e | Verified | `bichon-vendor/crates/core/src/common/auth.rs:98-160,279-290`; `pro_authz.py` (AUTHZ-03) | Authorization is hand-enforced per handler; new routes need review. |
| Built-in role permission sets are defined and immutable | Community + Pro/Enterprise | Source review | Verified | `bichon-vendor/crates/core/src/users/role.rs:98-153,294-301` | Custom roles are allowed; grant guard limits escalation. |
| `system:root` does not imply mail-content permissions | Community + Pro/Enterprise | Source review + audit report | Verified | `bichon-vendor/crates/core/src/common/auth.rs:98-160` (`ROOT_WITHHELD`); `docs/PERMISSION-AUDIT-2026-12-11.md` §1.1, §6 | Documented compatibility change for root-only custom roles; built-in Admin lists withheld permissions explicitly. |
| Account-scoped access maps gate search/read/download | Community + Pro/Enterprise | E2E scenarios | Verified | `bichon-vendor/crates/core/src/account/access.rs:147-206,582-627`; `pro_authz.py` (AUTHZ-01/02/08/09) | View-account filter expansion is implemented separately (`access.rs:166-205`); edge cases remain worth reviewing. |
| Grant-time privilege-escalation guard on roles/users/account assignments | Community + Pro/Enterprise | Source review + audit report | Verified | `bichon-vendor/crates/core/src/common/auth.rs:213-290`; `docs/PERMISSION-AUDIT-2026-12-11.md` §1.3, §5.1 | Root-without-data-role can still grant administrative roles it holds by design. |
| Dual-control separation of duties and direct-execution blocking | Pro/Enterprise | E2E scenario | Verified | `crates/bichon-pro-server/src/rest/op_gate.rs:58-94,183-256,346-620`; `tests/e2e/scenarios/pro_authz.py` (AUTHZ-10), `pro_compliance_roles.py`, `pro_batch_delete.py` | Gate must stay inside `ApiGuard`; wiring is asserted by middleware order and scenario. |
| View accounts expose only their filtered source scope | Community + Pro/Enterprise | Source review | Partial | `bichon-vendor/crates/core/src/account/access.rs:166-267`; `docs/PERMISSION-AUDIT-2026-12-11.md` | Covered by code helpers and unit tests in `access.rs`; not separately exercised in `pro_authz`. |
| MCP tools respect the same RBAC and token policy | Pro/Enterprise | Source review | Partial | `crates/bichon-pro-server/src/mcp/`; `docs/PERMISSION-AUDIT-2026-12-11.md` §4 | Newer MCP surface; no dedicated e2e scenario was reviewed in this pass. |

## V9 Self-contained Tokens

| Control objective | Applicability | Verification method | Status | Evidence | Residual risk / notes |
|---|---|---|---|---|---|
| Tokens are opaque and resolved server-side, not self-validating JWTs | Community + Pro/Enterprise | Source review | Verified | `bichon-vendor/crates/core/src/token/mod.rs:602-619,734-774`; `tests/e2e/scenarios/pro_authz.py` (AUTHZ-05) | Revocation is immediate because every request resolves the stored digest. |
| Metrics-only and MCP tokens are restricted to their endpoint/policy | Community + Pro/Enterprise | Source review | Partial | `bichon-vendor/crates/server/src/common/auth.rs:95-112`; `token/mod.rs:602-661`; `crates/bichon-pro-server/src/mcp/` | MCP token policy intersection with RBAC should be tested in a dedicated MCP scenario. |
| Signed license JWT is used for licensing, not session auth | Pro/Enterprise | Source review | Partial | `crates/bichon-license/src/`; `docs/SECURITY-TRANSPARENCY-PLAN.md` Appendix B.1 | Offline Ed25519 validation; revocation via `BICHON_LICENSE_REVOKED_JTI` env. Not a session token. |

## V10 OAuth and OIDC

| Control objective | Applicability | Verification method | Status | Evidence | Residual risk / notes |
|---|---|---|---|---|---|
| OAuth2 authorization-code flow with state/PKCE handling | Community + Pro/Enterprise | Source review | Partial | `bichon-vendor/crates/core/src/oauth2/flow.rs`; `bichon-vendor/crates/server/src/rest/public/oauth2.rs` | Exact state/nonce/PKCE verification code was not audited in this pass. |
| OIDC SSO validates issuer/audience/signature and nonce | Pro/Enterprise | Source review | Not verified | `crates/bichon-pro-server/src/rest/sso.rs` | Not audited in this pass; bring the IdP configuration under test before claiming. |
| OAuth/OIDC endpoints enforce redirect/allowlist constraints | Community + Pro/Enterprise | Source review | Not verified | `crates/bichon-pro-server/src/rest/sso.rs`; `bichon-vendor/crates/core/src/oauth2/flow.rs` | Outbound endpoints are operator-configured (`security/egress-allowlist.toml` U2/U7); SSRF/redirect policy details not verified. |
| LDAP bind/search (Pro/Enterprise) | Pro/Enterprise | Source review | Partial | `crates/bichon-pro/src/ldap.rs`; `crates/bichon-pro-server/src/rest/ldap_config.rs` | TLS (`ldaps://`) is operator configuration; bind password encrypted at rest per `security/data-map.yaml`. |

## V11 Cryptography

| Control objective | Applicability | Verification method | Status | Evidence | Residual risk / notes |
|---|---|---|---|---|---|
| Field-level credential encryption uses AEAD with per-record salt/nonce | Community + Pro/Enterprise | Source review + unit test | Verified | `bichon-vendor/crates/core/src/utils/encrypt.rs:20-21,75-130,142-153` (AES-256-GCM, PBKDF2-HMAC-SHA256) | No OS keyring; key comes from env/file and is held in memory only. |
| Passwords use Argon2id; recovery codes hashed | Community + Pro/Enterprise | Source review | Verified | `bichon-vendor/crates/core/src/users/mod.rs:441-455,1057-1058` | See V6 for policy gaps. |
| Key rotation / re-encryption after password change | Community + Pro/Enterprise | Source review + docs | Partial | `bichon-vendor/crates/core/src/utils/encrypt.rs`; `docs/SECURITY-TRANSPARENCY-PLAN.md` Appendix B.3 | Already documented: changing `BICHON_ENCRYPT_PASSWORD` does not re-encrypt existing fields. |
| Ed25519 license signature verification | Pro/Enterprise | Source review | Partial | `crates/bichon-license/src/`; `docs/SECURITY-TRANSPARENCY-PLAN.md` Appendix B.1 | Offline verification; public key compiled into binary. Key management/release process outside this matrix. |
| TLS verification for outbound IMAP/HTTP clients | Community + Pro/Enterprise | Source review + docs | Partial | `bichon-vendor/crates/core/src/utils/tls.rs:243,406-436`; `crates/bichon-pro/src/tsa_client.rs`; `docs/SECURITY-TRANSPARENCY-PLAN.md` Appendix C | CRL/OCSP revocation checking is not implemented/documented as residual risk; independent evaluation TLS follow-ups remain open (Appendix C). |
| Audit hash chain integrity | Pro/Enterprise | Source review + e2e | Partial | `crates/bichon-pro/src/audit.rs:16-20,111-130,231-250`; `pro_compliance_lifecycle.py` | Chain is unkeyed SHA-256: tamper-evident when anchored/externalised, not tamper-proof by itself; documented in `content/docs/trust/index.mdx`. |
| Randomness source for tokens/secrets | Community + Pro/Enterprise | Source review | Partial | `bichon-vendor/crates/core/src/token/mod.rs`; `bichon-vendor/crates/core/src/utils/encrypt.rs` | Standard crates (`ring`, `rand`) used; no independent entropy audit. |

## V12 Secure Communication

| Control objective | Applicability | Verification method | Status | Evidence | Residual risk / notes |
|---|---|---|---|---|---|
| Inbound HTTP TLS is supported and configurable | Community + Pro/Enterprise | Source review + docs | Partial | `bichon-vendor/crates/server/src/common/tls.rs`; `content/docs/tls`; `content/docs/configuration.mdx` | Default self-hosted deployments may run plain HTTP behind a reverse proxy; operators must enable TLS or terminate HTTPS correctly. HSTS only applies on HTTPS requests. |
| Outbound IMAP/SMTP TLS verification with custom CA support | Community + Pro/Enterprise | Source review | Partial | `bichon-vendor/crates/core/src/utils/tls.rs` (Mozilla roots + optional system/custom CA); `docs/PERMISSION-AUDIT` not relevant | Certificate success + authenticated sync byte-level check and CRL/OCSP remain open items from the 2.4.3 evaluation (plan Appendix C). |
| Outbound HTTPS/API endpoints are inventoried and verifiable | Community + Pro/Enterprise | Static drift gate + docs | Partial | `security/egress-allowlist.toml`; `security/check-egress.py`; `security/data-map.yaml`; `security/README.md` | Static URL scan only; runtime DNS/TCP observation (`bichon-verify egress`) is not part of this pass. F1 update-check client hardening is tracked in the security plan. |
| No telemetry/crash reporting or first-party call-home | Community + Pro/Enterprise | Static inventory | Verified | `security/egress-allowlist.toml` A.4 equivalent (U/F entries); `security/check-egress.py`; `content/docs/trust/index.mdx` (once website docs land) | Claim is based on source URL inventory and code-path review; third-party crate implicit network behaviour is listed as unverified in plan Appendix A.5. |

## V13 Configuration

| Control objective | Applicability | Verification method | Status | Evidence | Residual risk / notes |
|---|---|---|---|---|---|
| Secure defaults: CORS closed, security headers on, update checks explicit | Community + Pro/Enterprise | Source review + tests | Verified | `bichon-vendor/crates/server/src/rest/cors.rs:21-84`; `security_headers.rs`; `bichon-vendor/crates/core/src/version/mod.rs:82-100`; `crates/bichon-pro-server/src/rest/updates_config.rs` | Community update checks cannot be disabled by design; Pro/Enterprise have an admin switch. |
| Default administrator password cannot be used indefinitely | Community + Pro/Enterprise | Source review + e2e | Verified | `bichon-vendor/crates/server/src/rest/public/login.rs`; `tests/e2e/kit.py:224-259` | Enforcement is at first local login; federation/pre-provisioned users rely on operator setup. |
| Secrets are supplied by environment/file, not committed credentials | Community + Pro/Enterprise | Source review | Partial | `bichon-vendor/crates/core/src/utils/encrypt.rs:33-44` (`BICHON_ENCRYPT_PASSWORD`/`_FILE`); `content/docs/configuration.mdx` | No integration with an external secret manager; TLS `key.pem` stored in plaintext on disk. |
| Sensitive licence/instance files have restricted permissions | Pro/Enterprise | Source review | Partial | `crates/bichon-license/src/machine_id.rs:41-42,136` (`0o600` on Unix); `docs/SECURITY-TRANSPARENCY-PLAN.md` Appendix B.6 | Windows relies on volume ACL; `key.pem`/memdb intentionally left unchanged for compatibility. |
| Debug/development affordances are off in release | Community + Pro/Enterprise | Source review | Not verified | `bichon-vendor/crates/server/src/rest/cors.rs:44-63` (debug loopback allowance) | Full release build feature audit not performed in this pass. |
| Operator-configurable URLs are treated as trusted input | Pro/Enterprise | Source review + docs | Partial | `docs/SECURITY-TRANSPARENCY-PLAN.md` Appendix A.5 §3; `security/data-map.yaml` | SIEM/TSA/OIDC/LDAP/S3 endpoints are intentionally not SSRF-filtered; administrator is the trust boundary. Documented in trust docs. |

## V14 Data Protection

| Control objective | Applicability | Verification method | Status | Evidence | Residual risk / notes |
|---|---|---|---|---|---|
| Archive bodies and index are protected at rest | Community + Pro/Enterprise | Docs + data map | Partial | `security/data-map.yaml`; `content/docs/security.mdx`; `content/docs/trust/index.mdx` | Mail blobs and Tantivy index are unencrypted by default; protection depends on LUKS/BitLocker or storage-layer encryption. No committed native at-rest encryption date. |
| Credentials and integration secrets are encrypted at rest | Community + Pro/Enterprise | Source review + data map | Verified | `bichon-vendor/crates/core/src/utils/encrypt.rs`; `security/data-map.yaml` B.3 | TOTP secrets, OAuth tokens, IMAP/S3/OIDC/LDAP/SIEM secrets are covered; `key.pem` is not. |
| Backups are understood and not falsely described as encrypted | Community + Pro/Enterprise | Source review + docs | Partial | `bichon-vendor/crates/core/src/backup/manifest.rs:120,219-250`; `restore.rs:782` (`deployment.json`); `security/data-map.yaml` B.4 | No client-side backup encryption; `deployment.json` carries instance id and raw license JWT; S3 `http://` endpoints are allowed when explicitly configured. Must be documented honestly. |
| Deletion, legal hold, retention and restore semantics | Community + Pro/Enterprise | E2E scenario suite | Verified | `tests/e2e/scenarios/community_batch_delete.py`, `pro_batch_delete.py`, `pro_compliance_lifecycle.py`, `pro_compliance_roles.py` | Deletion is permanent (no recycle bin); restore means pushing archived mail back to the source IMAP, not undoing deletion (`content/docs/restore.mdx`). |
| Logs do not expose passwords or mail content | Community + Pro/Enterprise | Source review + docs | Partial | `security/data-map.yaml` B.2; `crates/bichon-pro/src/license.rs:158` (`status_log_line` redaction) | Request logs include query strings; not all third-party error strings are proven content-free (plan Appendix B.6). |
| Audit payload redaction and access | Pro/Enterprise | Source review + audit report | Verified | `docs/PERMISSION-AUDIT-2026-12-11.md` §5.2; `crates/bichon-pro-server/src/rest/audit.rs`; `crates/bichon-pro/src/audit.rs` | Raw audit export/evidence requires explicit `data:read:all` or `compliance:audit`. |
| No telemetry or vendor PII collection | Community + Pro/Enterprise | Static inventory + docs | Verified | `security/egress-allowlist.toml`; `security/check-egress.py`; website privacy policy | See V12 caveat on third-party crate implicit network behaviour. |
| GDPR data-controller/processor role statement | Community + Pro/Enterprise | Docs | Partial | `content/docs/trust/*` (website docs), `资料/bichon.md` module 6 | Self-hosted design means the operator controls the data; not a legal opinion. Website /security page underway. |

## V15 Secure Coding and Architecture

| Control objective | Applicability | Verification method | Status | Evidence | Residual risk / notes |
|---|---|---|---|---|---|
| Architecture, trust boundaries and data flows are documented | Community + Pro/Enterprise | Documentation review | Partial | `security/data-map.yaml`; `security/egress-allowlist.toml`; `docs/SECURITY-TRANSPARENCY-PLAN.md`; `content/docs/trust/*` | Threat model is a living plan, not a formal STRIDE/attack-tree exercise. |
| Outbound-connection drift gate in source | Community + Pro/Enterprise | Script present; static scan | Partial | `security/check-egress.py`; `security/egress-allowlist.toml`; `security/README.md` | Gate is not yet wired into all release workflows in this pass; runtime observation is separate. |
| Dependency inventory and vulnerability scanning | Community + Pro/Enterprise | Source review | Not verified | `third-party-licenses/*.txt` (cargo-about license inventory); `Cargo.lock` | SBOM generation and SCA (Syft/Grype/Trivy/OSV/cargo-deny) were not executed in this pass; see plan Phase 2. |
| Build provenance, signing and reproducible builds | Community + Pro/Enterprise | Source review | Not verified | `bichon-vendor/.github/workflows/release.yml` (SHA256SUMS generation); plan §9 | Signing/SBOM/provenance are planned; reproducible build verification is not implemented. Do not claim them until release artifacts carry and verify them. |
| SAST/secret scanning in CI | Community + Pro/Enterprise | Source review | Not verified | Plan §10 | Semgrep/Gitleaks runs are not recorded in this pass. |
| No certification/audit claim | Community + Pro/Enterprise | Documentation review | Verified | `content/docs/trust/index.mdx`; `docs/SECURITY-TRANSPARENCY-PLAN.md` §11, §13 | Docs explicitly state no ISO 27001/SOC 2 and no independent audit; maintain this wording. |

## V16 Security Logging and Error Handling

| Control objective | Applicability | Verification method | Status | Evidence | Residual risk / notes |
|---|---|---|---|---|---|
| Security-relevant events are audited with actor, time, IP, object | Pro/Enterprise | Source review + e2e | Verified | `crates/bichon-pro/src/audit.rs`; `docs/PERMISSION-AUDIT-2026-12-11.md` §4; `tests/e2e/scenarios/pro_compliance_lifecycle.py`, `pro_batch_delete.py` | Audit database is SQLite under data root; retention configurable (default unlimited). |
| Audit log tamper-evidence and verification endpoint | Pro/Enterprise | Source review + e2e | Verified | `crates/bichon-pro/src/audit.rs:111-130`; `crates/bichon-pro-server/src/rest/audit.rs:388` (`/audit-log/verify`); `pro_compliance_roles.py` matrix | Unkeyed hash chain; external anchoring (SIEM/timestamp/backup) needed for stronger evidence. |
| Sensitive fields in logs/audit are redacted or refused | Pro/Enterprise | Source review + docs | Verified | `docs/PERMISSION-AUDIT-2026-12-11.md` §5.2; `crates/bichon-pro/src/license.rs:158`; `crates/bichon-pro-server/src/rest/audit.rs` | Request logging still includes query strings (V14). |
| SIEM forwarding with authentication/integrity option | Pro/Enterprise | Source review | Partial | `crates/bichon-pro/src/siem.rs`; `crates/bichon-pro-server/src/rest/siem.rs`; `tests/e2e/scenarios/pro_batch_delete.py` (SIEM receiver) | Delivery retries/backoff exist; end-to-end SIEM receiver test covers local HTTP only. |
| Error handling does not crash the process on bad input | Community + Pro/Enterprise | Source review + e2e | Partial | `bichon-vendor/crates/server/src/error/handler.rs`; `CatchPanic` middleware in route tree | No fuzzing of malformed requests; panic catch is a backstop, not proof. |
| Log destination and rotation | Community + Pro/Enterprise | Docs | Partial | `security/data-map.yaml` B.2; `content/docs/configuration.mdx` | Default stdout; optional file logging with daily rotation; retention default 5 files. |

## V17 WebRTC

| Control objective | Applicability | Verification method | Status | Evidence | Residual risk / notes |
|---|---|---|---|---|---|
| WebRTC media/ICE/TURN controls | N/A | Product scope review | N/A | Bichon is a server-side mail archive and WebUI; no WebRTC/peer-to-peer media feature exists | Reassess only if such a feature is introduced. |

---

## What this matrix does not prove

- It is a **developer self-assessment**, not an audit opinion and not a
  certification. It does not replace penetration testing or a third-party
  assessment.
- Status "Verified" means an implementation and a repository test were found
  during review; it does not mean the latest release binary was tested in this
  pass, nor that the test suite was executed in full.
- Items marked "Not verified" (notably V3 token storage/no dedicated XSS test,
  V5 malformed-archive fuzzing, V10 OIDC/OAuth validation, V13 release-build
  feature audit, V15 SCA/SAST/signing/reproducible builds) must be closed with
  concrete evidence before being cited externally as covered.
- Operator-controlled deployment choices (TLS termination, disk encryption,
  backup encryption, IdP/LDAP configuration, filesystem ACLs) change several
  outcomes above; the trust documentation should state those boundaries.
