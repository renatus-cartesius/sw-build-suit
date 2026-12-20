#!/usr/bin/env bash
# Decompiles the functions containing the given RVAs of server64.exe with Ghidra (headless), from
# the project made by the one-time import (see re/README.md). Output: out/gamehost/re/decomp/.
#
#   crates/swb-gamehost/re/decompile.sh 5fe8f0 514910
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
GHIDRA="${GHIDRA_DIR:-$(ls -d "$HOME"/opt/ghidra_*_PUBLIC | tail -1)}"
export JAVA_HOME="${JAVA_HOME:-$(ls -d "$HOME"/opt/jdk-* | tail -1)}"
export GHIDRA_HEADLESS_MAXMEM="${GHIDRA_HEADLESS_MAXMEM:-8G}"
"$GHIDRA/support/analyzeHeadless" "$ROOT/out/gamehost/ghidra" server64 -process server64.exe -noanalysis -readOnly \
    -scriptPath "$ROOT/crates/swb-gamehost/re" -postScript Decompile.java "$ROOT/out/gamehost/re/decomp" "$@" 2>&1 |
    grep -E 'Decompile.java>|ERROR|no function' | sed 's/^INFO  Decompile.java> //; s/ (GhidraScript) *$//'
