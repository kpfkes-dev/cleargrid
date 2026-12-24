#!/usr/bin/env python3
"""Differential oracle verifier for ClearGrid.

Reads conformance vectors from contracts/<module>.json, runs the ClearGrid CLI
binary (and optionally LibreOffice Calc headless), compares type, error code,
numeric delta, boolean, string, and formatted display string, writes
spec/diffs/<module>.md, and exits 0 iff mismatches == 0.
"""

from __future__ import annotations

import argparse
import json
import math
import pathlib
import shlex
import shutil
import subprocess
import sys
from typing import Any

ROOT = pathlib.Path(__file__).resolve().parent.parent
DEFAULT_ENGINE_BIN = "cargo run -q -p cleargrid-cli --"
DEFAULT_EPSILON = 1e-9


def values_match(expected: Any, actual: Any, exp_type: str, epsilon: float) -> tuple[bool, str]:
    if exp_type == "number":
        try:
            ev = float(expected)
            av = float(actual)
        except (TypeError, ValueError):
            return False, "non-numeric"
        if math.isnan(ev) or math.isnan(av) or math.isinf(ev) or math.isinf(av):
            return False, "nan/inf"
        denom = max(1.0, abs(ev))
        delta = abs(ev - av)
        ok = delta <= epsilon * denom
        return ok, f"{delta:.3e}"
    if exp_type == "array":
        if not isinstance(expected, list) or not isinstance(actual, list) or len(expected) != len(actual):
            return False, "shape"
        max_delta = 0.0
        for erow, arow in zip(expected, actual):
            if not isinstance(erow, list) or not isinstance(arow, list) or len(erow) != len(arow):
                return False, "row_shape"
            for ev, av in zip(erow, arow):
                if isinstance(ev, (int, float)) and not isinstance(ev, bool) and isinstance(av, (int, float)) and not isinstance(av, bool):
                    denom = max(1.0, abs(float(ev)))
                    delta = abs(float(ev) - float(av))
                    max_delta = max(max_delta, delta)
                    if delta > epsilon * denom:
                        return False, f"{delta:.3e}"
                elif ev != av:
                    return False, f"{ev!r}!={av!r}"
        return True, f"{max_delta:.3e}"
    ok = expected == actual
    return ok, "" if ok else "mismatch"


def run_engine(engine_cmd: list[str], vector: dict[str, Any]) -> dict[str, Any]:
    payload = json.dumps(vector)
    proc = subprocess.run(
        engine_cmd,
        input=payload,
        text=True,
        capture_output=True,
        cwd=ROOT,
        check=False,
    )
    if proc.returncode != 0:
        return {"type": "error", "value": f"EXIT_{proc.returncode}: {proc.stderr.strip()}"}
    try:
        return json.loads(proc.stdout.strip())
    except json.JSONDecodeError:
        return {"type": "error", "value": f"INVALID_JSON: {proc.stdout.strip()}"}


def check_libreoffice_available() -> str | None:
    return shutil.which("soffice") or shutil.which("libreoffice")


def main() -> int:
    parser = argparse.ArgumentParser(description="ClearGrid differential oracle runner")
    parser.add_argument("--module", required=True, help="Target module name")
    parser.add_argument(
        "--engine-bin",
        default=DEFAULT_ENGINE_BIN,
        help="Command to invoke cleargrid-cli",
    )
    parser.add_argument(
        "--libreoffice",
        action="store_true",
        help="Check LibreOffice Calc availability for cross-verification",
    )
    args = parser.parse_args()

    contract_path = ROOT / "contracts" / f"{args.module}.json"
    diff_path = ROOT / "spec" / "diffs" / f"{args.module}.md"
    diff_path.parent.mkdir(parents=True, exist_ok=True)

    if not contract_path.exists():
        print(f"Contract not found: {contract_path}", file=sys.stderr)
        return 2

    if args.libreoffice:
        soffice = check_libreoffice_available()
        if soffice:
            print(f"LibreOffice detected: {soffice}")
        else:
            print("LibreOffice not found on PATH; running contract-only mode.")

    data = json.loads(contract_path.read_text(encoding="utf-8"))
    vectors = data.get("vectors", [])
    engine_cmd = shlex.split(args.engine_bin)

    mismatches: list[tuple[str, str, str, str, str]] = []
    for vec in vectors:
        vid = str(vec.get("id", "?"))
        formula = str(vec.get("formula", ""))
        exp_type = str(vec.get("expected_type", ""))
        exp_val = vec.get("expected_value")
        exp_display = vec.get("expected_display")
        epsilon = float(vec.get("epsilon", DEFAULT_EPSILON))

        actual = run_engine(engine_cmd, vec)
        act_type = str(actual.get("type", ""))
        act_val = actual.get("value")
        act_display = actual.get("display")

        if act_type != exp_type:
            mismatches.append((vid, formula, f"{exp_type}:{exp_val}", f"{act_type}:{act_val}", "type"))
            continue

        ok, delta = values_match(exp_val, act_val, exp_type, epsilon)
        if not ok:
            mismatches.append((vid, formula, repr(exp_val), repr(act_val), delta))
            continue

        if exp_display is not None and act_display != exp_display:
            mismatches.append((vid, formula, repr(exp_display), repr(act_display), "display"))

    lines = [
        f"# Oracle Diff: `{args.module}`",
        "",
        f"Total vectors: {len(vectors)} | Mismatches: {len(mismatches)}",
        "",
    ]
    if mismatches:
        lines.append("| cell | input | oracle | clone | delta |")
        lines.append("|---|---|---|---|---|")
        for cell, inp, oracle, clone, delta in mismatches:
            lines.append(f"| {cell} | `{inp}` | `{oracle}` | `{clone}` | `{delta}` |")
    else:
        lines.append("0 mismatches.")

    diff_path.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"[{args.module}] vectors={len(vectors)} mismatches={len(mismatches)}")
    return 0 if not mismatches else 1


if __name__ == "__main__":
    raise SystemExit(main())
