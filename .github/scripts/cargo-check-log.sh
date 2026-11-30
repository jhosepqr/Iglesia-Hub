#!/usr/bin/env bash
set -euo pipefail

log=$(mktemp)
trap 'rm -f "$log"' EXIT
export CARGO_TERM_COLOR=never
if "$@" >"$log" 2>&1; then
    cat "$log"
    exit 0
else
    status=$?
fi

cat "$log"
# Put the relevant diagnostics in the run annotations as well as the job log.
# The result is still a failure even if the command did not emit diagnostics.
message=$(awk '
    /^error(\[[^]]+\])?:/ || /panicked at / || / --- FAILED$/ ||
    /^assertion .* failed/ || /^ *left:/ || /^ *right:/ || /^ *--> / {
        print substr($0, 1, 400)
        if (++count == 16) exit
    }
' "$log")
message=${message:-Cargo terminó con código $status.}
message=${message//%/%25}
message=${message//$'\r'/%0D}
message=${message//$'\n'/%0A}
printf '::error::%s\n' "$message"
exit "$status"
