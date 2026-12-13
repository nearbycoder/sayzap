#!/usr/bin/env bash
# Copies the built engine and, for dynamic-backend builds, its shared libraries and ggml backend
# modules (CPU variants, Metal/Vulkan) into a staging directory.
#   scripts/stage-engine.sh [--require-dynamic] <target-dir>/<triple-or-empty>/release <dest>
set -euo pipefail
shopt -s nullglob
require_dynamic=0
args=()
for arg in "$@"; do
  case "$arg" in
    --require-dynamic) require_dynamic=1 ;;
    *) args+=("$arg") ;;
  esac
done
if (( ${#args[@]} != 2 )); then
  echo "usage: scripts/stage-engine.sh [--require-dynamic] <release-dir> <dest>" >&2
  exit 2
fi
src="${args[0]}"; dest="${args[1]}"
mkdir -p "$dest"
exe=sayzap-engine; [[ -f "$src/sayzap-engine.exe" ]] && exe=sayzap-engine.exe
cp "$src/$exe" "$dest/"
outs=("$src"/build/llama-cpp-sys-2-*/out)
out=""
best_ref=""
if (( ${#outs[@]} > 0 )); then
  for o in "${outs[@]}"; do
    [[ -d "$o/backends" ]] || continue
    backend_files=("$o/backends"/*)
    (( ${#backend_files[@]} > 0 )) || continue
    # Compare by newest backend artifact rather than out/ or backends/ directory inode mtime.
    ref=""
    for bf in "${backend_files[@]}"; do
      if [[ -z "$ref" || "$bf" -nt "$ref" ]]; then
        ref="$bf"
      fi
    done
    if [[ -z "$best_ref" || "$ref" -nt "$best_ref" ]]; then
      out="$o"
      best_ref="$ref"
    fi
  done
fi
if [[ -n "$out" ]]; then
  libs=()
  for dir in "$out/lib" "$out/bin" "$out/build/bin" "$out/build/bin/Release"; do
    for f in "$dir"/libggml*.dylib "$dir"/libllama*.dylib "$dir"/libggml*.so* "$dir"/libllama*.so* "$dir"/*.dll; do
      case "$(basename "$f")" in
        *ggml-cpu*|*ggml-metal*|*ggml-vulkan*) ;;  # backend modules come from backends/
        *) cp -a "$f" "$dest/"; libs+=("$(basename "$f")") ;;
      esac
    done
  done
  cp -a "$out/backends/"* "$dest/"
  echo "staged dynamic engine; libraries: ${libs[*]:-none}; backends: $(cd "$out/backends" && ls | tr '\n' ' ')"
elif (( require_dynamic )); then
  echo "FAIL: --require-dynamic was set, but no llama-cpp-sys-2-*/out/backends directory with backend modules was found under $src/build" >&2
  exit 1
else
  echo "staged static engine"
fi
