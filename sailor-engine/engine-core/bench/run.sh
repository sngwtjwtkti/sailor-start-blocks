#!/bin/bash
# Judge every spec in bench/specs with the real engine; prints PASS/FAIL and the failing checks.
cd "$(dirname "$0")/.."
pass=0; n=0
for f in bench/specs/*.json; do n=$((n+1)); b=${f%.json}
  out=$(timeout 300 ./target/release/engine-core --judge-game "$f" --prompt "$(cat $b.prompt)" 2>&1)
  if echo "$out" | head -1 | grep -q PASS; then pass=$((pass+1)); echo "$out" | head -1; else echo "$out" | grep -E "FAIL|error|—" ; fi
done
echo "PASSED $pass / $n"
