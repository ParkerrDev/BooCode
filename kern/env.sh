# Source this file to find the Kern compiler and checkout.
# Order: $KERN, then kern on PATH, then the local Kern checkout.

if [ -z "${KERN:-}" ]; then
  if command -v kern >/dev/null 2>&1; then
    KERN=$(command -v kern)
  else
    KERN="$HOME/.t3/scratch/2026-12-12-build-this-language-extremely-hard-96aab769/kern"
  fi
fi
if [ ! -x "$KERN" ]; then
  echo "kern: compiler not found; set KERN to the kern binary" >&2
  return 1 2>/dev/null || exit 1
fi
KERN_TREE=${KERN_TREE:-$(cd "$(dirname "$KERN")" && pwd)}
P3_KERN=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
export KERN KERN_TREE P3_KERN
