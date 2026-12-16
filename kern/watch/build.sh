#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
source "$here/../env.sh"
out=${1:?provide an output directory}
mkdir -p "$out"
provider=$here/../provider
python3 -B "$here/../branch/build.py" "$out/store"
"$KERN" --json build "$here/preview.kn" --include "$here" --io --opt -o "$out/preview-wire"
"$KERN" --json build "$here/watch.kn" --include "$here" --io --spawn --files -o "$out/watch"
"$KERN" --json build "$provider/provider.kn" --include "$provider" --io --spawn -o "$out/provider"
"$KERN" --json build "$provider/receipt.kn" --include "$provider" --io -o "$out/receipt"
