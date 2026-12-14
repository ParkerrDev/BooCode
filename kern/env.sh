# Source before changing directories. Keep the private build variable names
# while either public compiler spelling is in use.
p3_find_compiler() {
  local compiler=${SLOP:-${KERN:-}} tree=${SLOP_TREE:-${KERN_TREE:-}}
  local name candidate directory
  if [[ -z $compiler && -z $tree ]]; then
    for name in slop kern; do
      candidate=$(type -P "$name") || continue
      # An unrelated screen selection utility is also called slop.
      if [[ $name == slop && ! -d $(dirname "$candidate")/rune ]]; then continue; fi
      compiler=$candidate
      break
    done
    if [[ -z $compiler ]]; then
      tree="$HOME/.t3/scratch/2026-12-12-build-this-language-extremely-hard-96aab769"
    fi
  fi
  if [[ -z $compiler ]]; then
    for name in slop kern; do
      if [[ -f $tree/$name && -x $tree/$name ]]; then
        compiler=$tree/$name
        break
      fi
    done
  fi
  if [[ ! -f $compiler || ! -x $compiler ]]; then
    echo "P3 Code needs a compiler. Set SLOP or KERN to the executable." >&2
    return 1
  fi
  directory=$(cd "$(dirname "$compiler")" && pwd) || return 1
  KERN_TREE=$(cd "${tree:-$directory}" && pwd) || return 1
  KERN="$directory/${compiler##*/}"
  SLOP=$KERN
  SLOP_TREE=$KERN_TREE
  P3_KERN=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd) || return 1
  export SLOP SLOP_TREE KERN KERN_TREE P3_KERN
}

p3_find_compiler || return 1
unset -f p3_find_compiler
