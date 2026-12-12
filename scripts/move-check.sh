#!/usr/bin/env bash
# Compare moved lines as multisets, ignoring imports, module declarations and visibility.
set -euo pipefail

base=$(git merge-base "${1:-main}" HEAD)
git diff --no-ext-diff --no-textconv --no-color --unified=0 "$base" -- |
  LC_ALL=C awk '
    /^diff --git / { hunk = 0 }
    /^@@ / { hunk = 1; next }
    hunk && /^[+-]/ {
      sign = substr($0, 1, 1)
      line = substr($0, 2)
      gsub(/^[[:space:]]+|[[:space:]]+$/, "", line)
      if (line == "" || line ~ /^(use |pub use |mod |pub mod |pub\(crate\) mod |\/\/!)/) next
      sub(/^pub(\(crate\)|\(super\))? /, "", line)
      net[line] += (sign == "+" ? 1 : -1)
    }
    END {
      for (line in net) {
        count = net[line]
        for (i = 0; i < count; i++) print "+ " line
        for (i = 0; i < -count; i++) print "- " line
      }
    }' |
  LC_ALL=C sort |
  awk '
    /^\+/ && !added++ { print "Added without a matching removal:" }
    /^-/ && !removed++ { print "Removed without a matching addition:" }
    { print }'
