#!/usr/bin/env bash
# Copies the built engine and, for dynamic-backend builds, its shared libraries and ggml backend
# modules (CPU variants, Metal/Vulkan) into a staging directory.
#   scripts/stage-engine.sh <target-dir>/<triple-or-empty>/release <dest>
set -euo pipefail
shopt -s nullglob
src="$1"; dest="$2"
mkdir -p "$dest"
exe=sayzap-engine; [[ -f "$src/sayzap-engine.exe" ]] && exe=sayzap-engine.exe
cp "$src/$exe" "$dest/"
outs=("$src"/build/llama-cpp-sys-2-*/out)
out=""
for o in "${outs[@]}"; do [[ -d "$o/backends" ]] && out="$o"; done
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
else
  echo "staged static engine"
fi
