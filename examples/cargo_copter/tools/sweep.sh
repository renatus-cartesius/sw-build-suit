#!/bin/bash
# Sweeps chip properties over a few scenario tests and prints each setting's failure count.
# Run from examples/cargo_copter. Restores the chip file afterwards.
#
#   tools/sweep.sh mc/mixer.swmc "Tilt P,Tilt D,Lead" "0.1 0.25 0.4" "0.12 0.3 0.3"
#   TESTS="16_ 17_ 22_" tools/sweep.sh mc/flight.swmc "Lift P,Lift D" "0.05 0.04"
#
# Remember to change the Lua fallback defaults too when you keep a setting.
set -e
file=$1; props=$2; shift 2
bak=$(mktemp)
cp "$file" "$bak"
trap 'cp "$bak" "$file"; rm -f "$bak"' EXIT
IFS=',' read -ra names <<< "$props"
for cfg in "$@"; do
  read -ra vals <<< "$cfg"
  cp "$bak" "$file"
  for k in "${!names[@]}"; do
    sed -i "s/\"${names[$k]}\" = [-0-9.]*/\"${names[$k]}\" = ${vals[$k]}/" "$file"
  done
  r=""
  for t in ${TESTS:-06_ 12_ 16_ 17_ 22_ 23_ 03_}; do
    n=$(../../target/release/swb test -f "$t" 2>&1 | grep -c "FAILED\|broken" || true)
    r="$r $t$n"
  done
  echo "$cfg:$r"
done
