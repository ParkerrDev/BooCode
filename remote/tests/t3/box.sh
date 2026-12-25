#!/bin/bash
# box.sh DIR CMD...: a throwaway T3 Code whose home is DIR, without network,
# then CMD beside it. T3_APP is where T3 Code's app is unpacked or mounted.
set -eu
export D=$1 M=${T3_APP:?Say where T3 Code is unpacked}
shift
exec unshare -rn bash -c '
ip link set lo up
t3() { env -i HOME="$D" T3CODE_HOME="$D/.t3" PATH="/usr/bin:/bin" LANG=C.UTF-8 ELECTRON_RUN_AS_NODE=1 T3CODE_TELEMETRY_DISABLED=1 "$M/t3code" "$M/resources/app.asar/apps/server/dist/bin.mjs" "$@"; }
export -f t3
"$@"' _ "$@"
