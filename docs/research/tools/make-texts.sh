#!/usr/bin/env bash
# Rebuild the plain-text copies of docs/refBooks/ that the research notes cite by line number
# (afml-notes, factor-ml-notes, allocation-theory-notes). Output goes to a scratch folder, never the repo:
# the books are copyrighted. Needs: unzip, uv (for a throwaway venv with pypdf 7.4.2).
#   usage: [REFBOOKS=/path/to/refBooks] docs/research/tools/make-texts.sh <scratch-dir>
set -euo pipefail
OUT=${1:?scratch dir}; SRC="${REFBOOKS:-$(cd "$(dirname "$0")/../../refBooks" && pwd)}"; TOOL="$(cd "$(dirname "$0")" && pwd)/book2txt.py"
mkdir -p "$OUT/books" "$OUT/text" "$OUT/index"
uv venv -q "$OUT/venv" && uv pip install -q --python "$OUT/venv/bin/python" pypdf==7.4.2
PY="$OUT/venv/bin/python"
conv() { # slug, file name, IMG flag (1 = keep equation image paths: AFML and MLFI only)
  local d="$OUT/books/$1"; mkdir "$d"
  case "$2" in
    *.epub) unzip -q -d "$d" "$SRC/$2"; IMG="$3" "$PY" -I "$TOOL" epub "$d" "$OUT/text/$1.txt" ;;
    *.pdf)  "$PY" -I "$TOOL" pdf "$SRC/$2" "$OUT/text/$1.txt" 2>/dev/null ;;
  esac
}
conv afml          "Advances in Financial Machine Learning.epub" 1
conv eap-bali      "Empirical Asset Pricing The Cross Section of Stock Returns.epub" ""
conv mlfi-coqueret "Machine Learning for Factor Investing.epub" 1
conv nagel         "Machine Learning in Asset Pricing.pdf" ""
T="$OUT/text"; I="$OUT/index"
awk 'NR>760 && /^[0-9]{1,2}\.[0-9]+(\.[0-9]+)? [A-Z]/ {print NR": "substr($0,1,90)}' "$T/afml.txt" > "$I/afml.idx"
grep -n -E '^## ([0-9]+(\.[0-9]+)*|Part [IVX]+|Chapter)' "$T/eap-bali.txt" | cut -c1-100 > "$I/eap-bali.idx"
grep -n -E '^## [0-9]+(\.[0-9]+)* ' "$T/mlfi-coqueret.txt" | cut -c1-100 > "$I/mlfi-coqueret.idx"
awk '/^\[p\. [0-9]+\]/{pg=$0} /^[0-9]\.[0-9]*\.? [A-Z][A-Z ,:\-]+ [0-9]+$/ || /^CHAPTER|^Chapter [0-9]/ { key=$0; sub(/ [0-9]+$/,"",key); if(!(key in s)){s[key]=1; print NR": "pg" "substr($0,1,80)} }' "$T/nagel.txt" > "$I/nagel.idx"
wc -l "$T"/*.txt
