#!/usr/bin/env bash
# publish-formula.sh <dir of the release's files> <tag> <clone of the tap>
# Puts the release's archives in the tap's formula and pushes it. A Linux and a Mac
# publication may meet here: the refused push starts again from the tap's new state.
set -euo pipefail
files=$1 tag=$2 tap=$3 here=$(cd "$(dirname "$0")" && pwd)
for _ in 1 2 3 4 5; do
  git -C "$tap" fetch -q origin
  git -C "$tap" reset -q --hard '@{upstream}'
  node "$here/platforms.mjs" formula "$files" "$tag" "$tap/Formula/pdo.rb"
  git -C "$tap" add Formula/pdo.rb
  if git -C "$tap" diff --cached --quiet; then
    echo "The formula already has these archives, or newer ones: nothing to push."
    exit 0
  fi
  git -C "$tap" commit -q -m "pdo ${tag#v}"
  if git -C "$tap" push -q; then exit 0; fi
  sleep 3
done
echo "::error::The formula of $tag could not be pushed to the tap." >&2
exit 1
