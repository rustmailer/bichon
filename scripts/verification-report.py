#!/usr/bin/env python3
"""Build the per-release Bichon Security Verification Report (HTML + JSON).

This is a *developer self-assessment* report: it aggregates the output of the
tools listed in docs/SECURITY-TRANSPARENCY-PLAN.md. It is not a certification,
an audit opinion or an independent assessment, and the rendered report says so
on every page.

Inputs are plain files in `--inputs` (all optional; missing sections are
reported as "not collected" rather than guessed):

    sbom.cdx.json          CycloneDX SBOM (Syft)
    grype.json             Grype JSON output on the SBOM
    trivy.json             Trivy JSON output (filesystem or SBOM)
    semgrep.json           Semgrep JSON output
    gitleaks.json          Gitleaks JSON output
    authz.json             {"checks": [{"id", "status", "detail"}]}
    airgap.json            {"checks": [{"id", "status", "detail"}]}
    egress.json            observed egress comparison (optional)
    egress-allowlist.json  declared egress list (generated egress.json)
    tool-versions.txt      tool name + version lines
    asvs-matrix.md         OWASP ASVS 5.0.0 self-assessment matrix

Usage:
    python -I bichon-vendor/scripts/verification-report.py \
        --version 2.4.9 --commit <sha> --edition pro+enterprise \
        --inputs out --out out
"""

from __future__ import annotations

import argparse
import datetime as dt
import html
import json
import sys
from pathlib import Path

DISCLAIMER = (
    "Developer self-test — not a certification, an audit opinion, or an independent "
    "assessment. Results describe the artifacts and tools used at generation time."
)

SEVERITIES = ["critical", "high", "medium", "low", "unknown"]


def read_json(path: Path):
    with path.open(encoding="utf-8") as fh:
        return json.load(fh)


def read_text(path: Path) -> str | None:
    if path.exists():
        return path.read_text(encoding="utf-8", errors="replace")
    return None


def summarize_sbom(data) -> dict:
    components = data.get("components", []) if isinstance(data, dict) else []
    return {
        "format": data.get("bomFormat", "unknown") if isinstance(data, dict) else "unknown",
        "spec_version": data.get("specVersion", "unknown") if isinstance(data, dict) else "unknown",
        "components": len(components),
        "has_metadata": bool(isinstance(data, dict) and data.get("metadata")),
    }


def count_severities(items) -> dict:
    counts = {s: 0 for s in SEVERITIES}
    for item in items:
        sev = str(item or "unknown").lower()
        counts[sev if sev in counts else "unknown"] += 1
    return counts


def summarize_grype(data) -> dict:
    matches = data.get("matches", []) if isinstance(data, dict) else []
    sevs = [
        (m.get("vulnerability") or {}).get("severity")
        for m in matches
        if isinstance(m, dict)
    ]
    return {
        "matches": len(matches),
        "by_severity": count_severities(sevs),
        "database": (
            (data.get("descriptor") or {}).get("configuration")
            if isinstance(data, dict)
            else None
        ),
    }


def summarize_trivy(data) -> dict:
    vulns = []
    if isinstance(data, dict):
        for result in data.get("Results", []) or []:
            vulns.extend(result.get("Vulnerabilities") or [])
    return {
        "vulnerabilities": len(vulns),
        "by_severity": count_severities(
            [v.get("Severity") for v in vulns if isinstance(v, dict)]
        ),
    }


def summarize_semgrep(data) -> dict:
    results = data.get("results", []) if isinstance(data, dict) else []
    by_sev = count_severities(
        [
            ((r.get("extra") or {}).get("severity") if isinstance(r, dict) else None)
            for r in results
        ]
    )
    errors = data.get("errors", []) if isinstance(data, dict) else []
    return {"findings": len(results), "by_severity": by_sev, "errors": len(errors)}


def summarize_gitleaks(data) -> dict:
    findings = data if isinstance(data, list) else []
    return {
        "findings": len(findings),
        "rules": sorted(
            {
                str(f.get("RuleID"))
                for f in findings
                if isinstance(f, dict) and f.get("RuleID")
            }
        ),
    }


def summarize_checks(data) -> dict:
    checks = data.get("checks", []) if isinstance(data, dict) else []
    counts = {"PASS": 0, "FAIL": 0, "SKIP": 0}
    rows = []
    for check in checks:
        if not isinstance(check, dict):
            continue
        status = str(check.get("status", "SKIP")).upper()
        if status not in counts:
            status = "SKIP"
        counts[status] += 1
        rows.append(
            {
                "id": str(check.get("id", "")),
                "status": status,
                "detail": str(check.get("detail", "")),
            }
        )
    return {"checks": rows, "counts": counts}


def summarize_egress(data) -> dict:
    if not isinstance(data, dict):
        return {}
    counts = {"PASS": 0, "FAIL": 0, "SKIP": 0}
    for check in data.get("checks", []) or []:
        if isinstance(check, dict):
            status = str(check.get("status", "SKIP")).upper()
            if status in counts:
                counts[status] += 1
    return {
        "observed_checked": data.get("observed_checked", False),
        "counts": counts,
        "unexpected_hosts": data.get("unexpected_hosts", []),
        "notes": data.get("notes", []),
    }


def collect(inputs: Path, version: str, commit: str, edition: str, generated_at: str) -> dict:
    report: dict = {
        "schema": "bichon.security-verification/v1",
        "version": version,
        "commit": commit,
        "edition": edition,
        "generated_at": generated_at,
        "disclaimer": DISCLAIMER,
        "sections": {},
    }

    sbom_files = sorted(inputs.glob("sbom*.cdx.json"))
    if sbom_files:
        report["sections"]["sbom"] = {
            "files": [
                {"name": p.name, **summarize_sbom(read_json(p))} for p in sbom_files
            ]
        }

    for name, key, func in [
        ("grype.json", "grype", summarize_grype),
        ("trivy.json", "trivy", summarize_trivy),
        ("semgrep.json", "semgrep", summarize_semgrep),
        ("gitleaks.json", "gitleaks", summarize_gitleaks),
    ]:
        path = inputs / name
        if path.exists():
            report["sections"][key] = func(read_json(path))

    for name, key in [("authz.json", "authz"), ("airgap.json", "airgap")]:
        path = inputs / name
        if path.exists():
            report["sections"][key] = summarize_checks(read_json(path))

    egress_path = inputs / "egress.json"
    if egress_path.exists():
        data = read_json(egress_path)
        section = summarize_egress(data)
        if isinstance(data, dict) and "egress" in data:
            section["declared_entries"] = len(data.get("egress", []))
            section["declared_scope"] = data.get("scope")
        report["sections"]["egress"] = section

    allowlist_path = inputs / "egress-allowlist.json"
    if allowlist_path.exists():
        data = read_json(allowlist_path)
        if isinstance(data, dict):
            report["sections"].setdefault("egress", {})[
                "declared_entries"
            ] = len(data.get("egress", []))
            report["sections"]["egress"].setdefault(
                "declared_scope", data.get("scope")
            )

    versions = read_text(inputs / "tool-versions.txt")
    report["tool_versions"] = versions.splitlines() if versions else []
    asvs = read_text(inputs / "asvs-matrix.md")
    report["asvs_matrix_available"] = bool(asvs)
    report["asvs_matrix_excerpt"] = asvs[:4000] if asvs else None
    return report


def e(value) -> str:
    return html.escape(str(value), quote=True)


def render_severity_table(counts: dict) -> str:
    cells = "".join(f"<td>{e(counts.get(s, 0))}</td>" for s in SEVERITIES)
    return (
        "<table><thead><tr>"
        + "".join(f"<th>{s.title()}</th>" for s in SEVERITIES)
        + f"</tr></thead><tbody><tr>{cells}</tr></tbody></table>"
    )


def render_checks(checks: dict) -> str:
    if not checks.get("checks"):
        return "<p>Not collected for this report.</p>"
    rows = "".join(
        f"<tr><td>{e(c['id'])}</td><td class=\"st-{e(c['status'])}\">{e(c['status'])}</td>"
        f"<td>{e(c['detail'])}</td></tr>"
        for c in checks["checks"]
    )
    return (
        "<table><thead><tr><th>ID</th><th>Status</th><th>Detail</th></tr></thead>"
        f"<tbody>{rows}</tbody></table>"
    )


def render_html(report: dict) -> str:
    s = report["sections"]
    parts: list[str] = []
    parts.append(
        f"<h1>Bichon Security Verification Report — {e(report['version'])}</h1>"
        f"<div class=\"disclaimer\">{e(report['disclaimer'])}</div>"
        "<table class=\"meta\">"
        f"<tr><th>Version</th><td>{e(report['version'])}</td></tr>"
        f"<tr><th>Commit</th><td>{e(report['commit'] or 'not provided')}</td></tr>"
        f"<tr><th>Edition</th><td>{e(report['edition'])}</td></tr>"
        f"<tr><th>Generated</th><td>{e(report['generated_at'])}</td></tr>"
        "</table>"
    )

    parts.append("<h2>Tool versions</h2>")
    if report["tool_versions"]:
        parts.append(
            "<pre>" + e("\n".join(report["tool_versions"])) + "</pre>"
        )
    else:
        parts.append("<p>Not collected for this report.</p>")

    parts.append("<h2>SBOM</h2>")
    sbom = s.get("sbom")
    if sbom:
        rows = "".join(
            f"<tr><td>{e(f['name'])}</td><td>{e(f['format'])} {e(f['spec_version'])}</td>"
            f"<td>{e(f['components'])}</td></tr>"
            for f in sbom["files"]
        )
        parts.append(
            "<table><thead><tr><th>File</th><th>Format</th><th>Components</th></tr></thead>"
            f"<tbody>{rows}</tbody></table>"
        )
    else:
        parts.append("<p>Not collected for this report.</p>")

    parts.append("<h2>Static analysis</h2>")
    semgrep = s.get("semgrep")
    if semgrep:
        parts.append(
            f"<p>Semgrep findings: <strong>{e(semgrep['findings'])}</strong> "
            f"(parser/tool errors: {e(semgrep['errors'])}). "
            "\"No findings\" means the configured rules did not match, not that the code is free of bugs.</p>"
            + render_severity_table(semgrep["by_severity"])
        )
    else:
        parts.append("<p>Semgrep: not collected for this report.</p>")
    gitleaks = s.get("gitleaks")
    if gitleaks:
        parts.append(
            f"<p>Gitleaks findings: <strong>{e(gitleaks['findings'])}</strong>.</p>"
        )
    else:
        parts.append("<p>Gitleaks: not collected for this report.</p>")

    parts.append("<h2>Dependency and filesystem vulnerabilities</h2>")
    grype = s.get("grype")
    if grype:
        parts.append(
            f"<p>Grype matches: <strong>{e(grype['matches'])}</strong></p>"
            + render_severity_table(grype["by_severity"])
        )
    else:
        parts.append("<p>Grype: not collected for this report.</p>")
    trivy = s.get("trivy")
    if trivy:
        parts.append(
            f"<p>Trivy vulnerabilities: <strong>{e(trivy['vulnerabilities'])}</strong></p>"
            + render_severity_table(trivy["by_severity"])
        )
    else:
        parts.append("<p>Trivy: not collected for this report.</p>")

    parts.append("<h2>Authorization tests (AUTHZ-01…10)</h2>")
    parts.append(render_checks(s.get("authz", {})))

    parts.append("<h2>Air-gap checks</h2>")
    parts.append(render_checks(s.get("airgap", {})))

    parts.append("<h2>Outbound connections (declared vs observed)</h2>")
    egress = s.get("egress")
    if egress:
        parts.append(
            f"<p>Declared entries: <strong>{e(egress.get('declared_entries', 'n/a'))}</strong>"
            f" (scope {e(egress.get('declared_scope', 'n/a'))}). "
            f"Runtime observation collected: {e(egress.get('observed_checked', False))}.</p>"
        )
        if egress.get("checks"):
            parts.append(render_checks(egress))
        if egress.get("unexpected_hosts"):
            parts.append(
                "<p>Unexpected hosts: "
                + e(", ".join(str(h) for h in egress["unexpected_hosts"]))
                + "</p>"
            )
        if egress.get("notes"):
            parts.append("<ul>" + "".join(f"<li>{e(n)}</li>" for n in egress["notes"]) + "</ul>")
    else:
        parts.append("<p>Not collected for this report.</p>")

    parts.append("<h2>OWASP ASVS 5.0.0 self-assessment mapping</h2>")
    if report.get("asvs_matrix_excerpt"):
        parts.append(
            "<p>Self-assessment mapping, not an OWASP certification or independent ASVS audit. "
            "Excerpt below; the full matrix ships with the source report inputs.</p>"
            "<pre>" + e(report["asvs_matrix_excerpt"]) + "</pre>"
        )
    else:
        parts.append("<p>Not collected for this report.</p>")

    parts.append(
        "<h2>Known limits and out-of-scope items</h2><ul>"
        "<li>No ISO 27001 / SOC 2 certification and no independent third-party audit of the software.</li>"
        "<li>Generic scanners report known patterns/IDs; absence of findings is not proof of security.</li>"
        "<li>Closed-source Pro/Enterprise binaries are assessed through artifacts, scans and black-box tests, not source review.</li>"
        "<li>Unresolved dependency findings are tracked through the private security response process and are not enumerated in this report.</li>"
        "<li>Archive content and search indexes are not encrypted at rest by the product; volume/object-store encryption is the operator's control.</li>"
        "<li>Administrator-supplied endpoints (SIEM, TSA, OIDC, LDAP, S3, IMAP) are the operator's trust boundary.</li>"
        "<li>Transitive crate behaviour such as DNS resolution and TLS OCSP/CRL is not statically provable and may not be covered by runtime capture in this report.</li>"
        "</ul>"
        "<h2>Reproduce</h2><pre>"
        "python -I security/check-egress.py --verbose\n"
        "python -I security/gen-egress.py --check\n"
        "bichon-verify doctor\n"
        "bichon-verify run --image &lt;image@digest&gt; --profile airgap,egress,authz --out report\n"
        "python -I bichon-vendor/scripts/verification-report.py --version &lt;ver&gt; --commit &lt;sha&gt; --edition &lt;edition&gt; --inputs &lt;dir&gt; --out &lt;dir&gt;"
        "</pre>"
    )

    css = (
        "body{font:15px/1.5 -apple-system,BlinkMacSystemFont,'Segoe UI',sans-serif;"
        "max-width:960px;margin:2rem auto;padding:0 1rem;color:#1c1917}"
        "h1{font-size:1.6rem}h2{font-size:1.15rem;margin-top:2rem;border-top:1px solid #e7e5e4;padding-top:1rem}"
        ".disclaimer{background:#fef3c7;border:1px solid #f59e0b;padding:.75rem 1rem;margin:1rem 0;font-weight:600}"
        "table{border-collapse:collapse;width:100%;margin:.75rem 0}"
        "th,td{border:1px solid #d6d3d1;padding:.35rem .5rem;text-align:left}"
        "th{background:#f5f5f4}pre{background:#f5f5f4;padding:.75rem;overflow:auto;font-size:13px}"
        ".st-PASS{color:#15803d;font-weight:600}.st-FAIL{color:#b91c1c;font-weight:600}.st-SKIP{color:#78716c}"
    )
    return (
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">"
        f"<title>Bichon Security Verification — {e(report['version'])}</title>"
        f"<style>{css}</style></head><body>"
        + "\n".join(parts)
        + "</body></html>\n"
    )


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--version", required=True)
    parser.add_argument("--commit", default="")
    parser.add_argument("--edition", default="all")
    parser.add_argument("--inputs", default=".")
    parser.add_argument("--out", default=".")
    parser.add_argument("--generated-at", default=None)
    args = parser.parse_args(argv)

    inputs = Path(args.inputs)
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    generated_at = args.generated_at or dt.datetime.now(dt.timezone.utc).strftime(
        "%Y-%m-%dT%H:%M:%SZ"
    )
    try:
        report = collect(inputs, args.version, args.commit, args.edition, generated_at)
    except (OSError, json.JSONDecodeError) as exc:
        print(f"error: cannot read report inputs: {exc}", file=sys.stderr)
        return 2
    html_text = render_html(report)
    stem = f"security-verification-{args.version}"
    (out / f"{stem}.json").write_text(
        json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )
    (out / f"{stem}.html").write_text(html_text, encoding="utf-8")
    print(f"wrote {out / (stem + '.json')} and {out / (stem + '.html')}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
