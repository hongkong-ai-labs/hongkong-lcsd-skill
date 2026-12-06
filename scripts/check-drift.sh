#!/usr/bin/env bash
# Detect drift in the LCSD, EPD and SmartPLAY endpoints this tool reads.
#
# Every command is run and its output shape compared against a committed snapshot.
# Drift is expected here: the pool-occupancy table and the SmartPLAY feeds are
# undocumented, so a silent layout change is the realistic failure mode.
#
#   scripts/check-drift.sh            # compare against snapshots/, exit 1 on drift
#   scripts/check-drift.sh --update   # re-record snapshots deliberately
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo_root="$(dirname "$script_dir")"
snapshot_dir="$repo_root/snapshots"
bin="${HKLCSD_BIN:-$repo_root/target/release/hklcsd}"
update=0
[[ "${1:-}" == "--update" ]] && update=1

if [[ ! -x "$bin" ]]; then
  printf 'check-drift: %s is not executable; run just build-release first\n' "$bin" >&2
  exit 1
fi

mkdir -p "$snapshot_dir"
status=0

# probe NAME COMMAND... — record the stable shape of one command's JSON output.
#
# The shape is the sorted top-level keys of the first element plus the element
# count, not the values: bather counts and free courts change every minute and
# must not trip the check.
probe() {
  local name="$1"
  shift
  local out="$snapshot_dir/$name.json"
  local json
  if ! json="$("$@" 2>/dev/null)"; then
    printf 'FAIL %-22s command failed: %s\n' "$name" "$*" >&2
    status=1
    return 0
  fi

  local shape
  shape="$(printf '%s' "$json" | python3 -c '
import json, sys
try:
    data = json.load(sys.stdin)
except Exception as error:
    print("unparseable:", error)
    sys.exit(0)
if isinstance(data, list):
    keys = sorted(data[0].keys()) if data and isinstance(data[0], dict) else []
    joined = ",".join(keys)
    print("list n=%d keys=%s" % (len(data), joined))
elif isinstance(data, dict):
    print("object keys=" + ",".join(sorted(data.keys())))
else:
    print(type(data).__name__)
')"

  if [[ "$update" == "1" ]]; then
    printf '%s\n' "$shape" > "$out"
    printf 'recorded %-20s %s\n' "$name" "$shape"
    return 0
  fi

  if [[ ! -f "$out" ]]; then
    printf 'FAIL %-22s no snapshot; run with --update once\n' "$name" >&2
    status=1
    return 0
  fi

  local expected
  expected="$(cat "$out")"
  if [[ "$expected" == "$shape" ]]; then
    printf 'ok   %-22s %s\n' "$name" "$shape"
  else
    printf 'DRIFT %-21s\n  expected: %s\n  actual:   %s\n' "$name" "$expected" "$shape" >&2
    status=1
  fi
}

# Text commands: assert on the stable wordings, not on live numbers.
probe_text() {
  local name="$1" needle="$2"
  shift 2
  local out="$snapshot_dir/$name.txt"
  local text
  if ! text="$("$@" 2>/dev/null)"; then
    printf 'FAIL %-22s command failed: %s\n' "$name" "$*" >&2
    status=1
    return 0
  fi
  if ! printf '%s' "$text" | grep -qF -- "$needle"; then
    printf 'DRIFT %-21s output no longer contains %q\n' "$name" "$needle" >&2
    status=1
    return 0
  fi
  if [[ "$update" == "1" ]]; then
    printf '%s\n' "$text" > "$out"
  fi
  printf 'ok   %-22s contains %q\n' "$name" "$needle"
}

probe beaches            "$bin" beaches --json
probe pools              "$bin" pools --json
probe beach_attendance   "$bin" attendance --json --limit 5
probe bookings_tennis    "$bin" bookings tennis --json --limit 5
probe programmes         "$bin" programmes --district "Sha Tin" --json --limit 5
probe venues             "$bin" venues "Golden Beach" --json
probe facilities_beaches "$bin" facilities --layer beaches --json --limit 5
probe facilities_parks   "$bin" facilities --layer parks --json --limit 5
probe pool_detail        "$bin" pool-detail "Kennedy Town" --json

probe_text layers_water   "beaches"            "$bin" layers --group water
probe_text beaches_text   "GRADE"              "$bin" beaches
probe_text pools_text     "pools"              "$bin" pools

if [[ "$status" != "0" ]]; then
  printf '\nDrift detected. If the change is intended, re-record with:\n  scripts/check-drift.sh --update\n' >&2
fi
exit "$status"
