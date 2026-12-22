#!/usr/bin/env python3
"""Generate the CycloneDX SBOM shipped inside the Bichon release archive.

The release build runs on several platforms, but the dependency graph from
Cargo.lock is platform-independent. Generating the SBOM once from the lockfile
(instead of per target scanning the whole checkout) keeps the output
reproducible and free of build-machine paths or binaries:

* Cargo.lock is the only scanner input, so every crate appears once;
* metadata.component names the product and version;
* serialNumber is derived deterministically from edition and version;
* the timestamp comes from SOURCE_DATE_EPOCH (the release commit time);
* a single `sbom-<edition>-<version>.cdx.json` is written to --out-dir.
"""

from __future__ import annotations

import argparse
import copy
import datetime as dt
import json
import os
import pathlib
import subprocess
import sys
import tempfile
import tomllib
import uuid

DEFAULT_EDITION = "bichon"


def normalize_components(raw: dict) -> tuple[list[dict], dict[str, str]]:
    components: list[dict] = []
    seen: set[tuple] = set()
    ref_map: dict[str, str] = {}
    for comp in raw.get("components", []):
        # Only the resolved crate graph from the lockfile is kept; any binary
        # or file entry emitted by other catalogers is dropped.
        if comp.get("type") != "library":
            continue
        key = (comp.get("name"), comp.get("version"), comp.get("purl"))
        if key in seen:
            continue
        seen.add(key)
        normalized = copy.deepcopy(comp)
        properties = []
        for prop in normalized.get("properties", []):
            name = prop.get("name", "")
            if name.startswith("syft:location:") and name.endswith(":path"):
                prop = {**prop, "value": "Cargo.lock"}
            properties.append(prop)
        normalized["properties"] = properties
        old_ref = comp.get("bom-ref")
        if old_ref:
            ref_map[old_ref] = normalized.get("bom-ref")
        components.append(normalized)
    components.sort(
        key=lambda c: (
            c.get("name", "").lower(),
            c.get("name", ""),
            c.get("version", ""),
            c.get("purl", ""),
        )
    )
    return components, ref_map


def normalize_dependencies(raw: dict, valid_refs: set[str], ref_map: dict[str, str]) -> list[dict]:
    by_ref: dict[str, set[str]] = {}
    for dep in raw.get("dependencies", []):
        ref = ref_map.get(dep.get("ref"), dep.get("ref"))
        if ref not in valid_refs:
            continue
        targets = by_ref.setdefault(ref, set())
        for target in dep.get("dependsOn", []):
            mapped = ref_map.get(target, target)
            if mapped in valid_refs:
                targets.add(mapped)
    return [
        {"ref": ref, "dependsOn": sorted(by_ref[ref])}
        for ref in sorted(by_ref)
        if by_ref[ref]
    ]


def iso_timestamp() -> str:
    raw = os.environ.get("SOURCE_DATE_EPOCH")
    if raw:
        try:
            moment = dt.datetime.fromtimestamp(int(raw), tz=dt.timezone.utc)
        except ValueError as exc:
            raise SystemExit(f"invalid SOURCE_DATE_EPOCH={raw!r}: {exc}")
    else:
        moment = dt.datetime.now(tz=dt.timezone.utc)
    return moment.strftime("%Y-%m-%dT%H:%M:%SZ")


def build_document(
    raw: dict,
    edition: str,
    version: str,
    timestamp: str,
    components: list[dict],
    dependencies: list[dict],
) -> dict:
    serial = uuid.uuid5(
        uuid.NAMESPACE_URL,
        f"https://github.com/rustmailer/bichon/sbom/{edition}/{version}",
    )
    raw_metadata = raw.get("metadata", {})
    metadata: dict = {
        "component": {
            "type": "application",
            "bom-ref": f"{edition}-{version}",
            "name": edition,
            "version": version,
        }
    }
    if timestamp:
        metadata["timestamp"] = timestamp
    if raw_metadata.get("tools"):
        metadata["tools"] = raw_metadata["tools"]
    return {
        "$schema": raw.get("$schema", "http://cyclonedx.org/schema/bom-1.5.schema.json"),
        "bomFormat": "CycloneDX",
        "specVersion": raw.get("specVersion", "1.5"),
        "serialNumber": f"urn:uuid:{serial}",
        "version": 1,
        "metadata": metadata,
        "components": components,
        "dependencies": dependencies,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--lock",
        required=True,
        type=pathlib.Path,
        help="Cargo.lock to catalogue",
    )
    parser.add_argument("--version", required=True, help="Release version")
    parser.add_argument("--out-dir", required=True, type=pathlib.Path)
    parser.add_argument(
        "--edition",
        default=DEFAULT_EDITION,
        help=f"Edition / product name (default: {DEFAULT_EDITION})",
    )
    parser.add_argument("--syft", default="syft", help="Path to the syft binary")
    args = parser.parse_args()

    lock_data = tomllib.loads(args.lock.read_text(encoding="utf-8"))
    if not lock_data.get("package"):
        raise SystemExit(f"no packages found in {args.lock}")
    args.out_dir.mkdir(parents=True, exist_ok=True)
    timestamp = iso_timestamp()

    with tempfile.TemporaryDirectory() as tmp:
        tmp_dir = pathlib.Path(tmp)
        lock_copy = tmp_dir / "Cargo.lock"
        lock_copy.write_bytes(args.lock.read_bytes())
        raw_sbom = tmp_dir / "raw.cdx.json"
        cmd = [
            args.syft,
            f"dir:{tmp_dir}",
            "-q",
            "-o",
            f"cyclonedx-json={raw_sbom}",
        ]
        proc = subprocess.run(cmd, capture_output=True, text=True)
        if proc.returncode != 0:
            sys.stderr.write(proc.stdout)
            sys.stderr.write(proc.stderr)
            raise SystemExit(f"syft failed with exit code {proc.returncode}")
        raw = json.loads(raw_sbom.read_text(encoding="utf-8"))

    components, ref_map = normalize_components(raw)
    valid_refs = {c["bom-ref"] for c in components if c.get("bom-ref")}
    dependencies = normalize_dependencies(raw, valid_refs, ref_map)
    doc = build_document(
        raw, args.edition, args.version, timestamp, components, dependencies
    )
    target = args.out_dir / f"sbom-{args.edition}-{args.version}.cdx.json"
    target.write_text(json.dumps(doc, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"wrote {target} ({len(components)} components)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
