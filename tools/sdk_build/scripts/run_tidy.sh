#!/bin/bash
# Run clang-tidy over the SDK build's compile_commands.json.
# Usage:
#   run_tidy.sh <build-dir> [--fix] [file...]
# With no files, checks all TUs under CryEngine/ and Crysis/ (vendored
# trees are filtered out by .clang-tidy's HeaderFilterRegex, diagnostics
# for vendored .cpp files are dropped by the -header-filter default in
# this script via --header-filter).
set -euo pipefail
HERE=$(cd "$(dirname "$0")/.." && pwd)
BUILD_DIR=${1:?usage: run_tidy.sh <build-dir> [--fix] [file...]}
shift
EXTRA=()
if [ "${1:-}" = "--fix" ]; then EXTRA+=(--fix); shift; fi
if [ $# -gt 0 ]; then
  FILES=("$@")
else
  SDK_CODE=${SDK_CODE:-/mnt/hdd/Games/ce2sdk-work/SDK/CryENGINE2/Main/Code}
  mapfile -t FILES < <(python3 - "$BUILD_DIR/compile_commands.json" "$SDK_CODE" <<'PY'
import json, sys
cmds = json.load(open(sys.argv[1]))
root = sys.argv[2]
for e in cmds:
    f = e["file"]
    if "/CryEngine/" in f or "/Crysis/" in f:
        if "/SDKs/" in f or "/Tools/" in f or "/FreeType2/" in f or "/GameSpy/" in f:
            continue
        print(f)
PY
)
fi
exec clang-tidy -p "$BUILD_DIR" --config-file="$HERE/.clang-tidy" \
  --header-filter="$HERE/.*" "${EXTRA[@]}" "${FILES[@]}"
