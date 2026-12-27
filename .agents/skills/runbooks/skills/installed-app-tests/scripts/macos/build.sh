#!/bin/zsh
# Builds the Swift tools into $FENMARK_TEST_DIR/bin (or into the folder of argument 1).
set -e
here=${0:A:h}; out=${1:-${FENMARK_TEST_DIR:?set FENMARK_TEST_DIR}/bin}; mkdir -p "$out"
for t in ax windows notify browser pdfpages; do (swiftc -O "$here/$t.swift" -o "$out/$t" && echo "built $t") & done
wait
for t in ax windows notify browser pdfpages; do [[ -x "$out/$t" ]] || { echo "MISSING $t"; exit 1; }; done
