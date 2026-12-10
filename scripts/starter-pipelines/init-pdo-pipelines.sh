#!/usr/bin/env bash
# Set up a project's starter pipelines in PDO.
#
# Imports the `setup-starter-pipelines` pipeline and its `pdo-starter-pipelines`
# skill into the PDO the `pdo` CLI talks to (PDO_DAEMON_URL, http://localhost:5172
# by default), then launches it on the repository: the team follows the Run in
# PDO, where an agent builds their pipelines with them.
#
# Usage: init-pdo-pipelines.sh <repository-path>
#
# Running it again replaces the setup pipeline and the skill with this copy;
# the pipelines a previous Run created stay.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
die() { echo "init-pdo-pipelines: $*" >&2; exit 1; }

[ $# -eq 1 ] || die "usage: init-pdo-pipelines.sh <repository-path>"
repo=$(cd "$1" 2>/dev/null && pwd) || die "no such directory: $1"
git -C "$repo" rev-parse --git-dir >/dev/null 2>&1 || die "$repo is not a git repository"
command -v pdo >/dev/null || die "the pdo CLI is not on PATH: install PDO first"
command -v zip >/dev/null || die "zip is not installed"
pdo pipeline list >/dev/null || die "PDO does not answer: start it with \`pdo daemon\`"

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# The skill travels in the pipeline's sidecar: <pipeline>.skills/<skill id>/...
mkdir -p "$tmp/setup-starter-pipelines.skills"
cp -R "$here/skill/pdo-starter-pipelines" "$tmp/setup-starter-pipelines.skills/"
(cd "$tmp" && zip -qr skills.zip setup-starter-pipelines.skills)

# An import keeps a skill the bank already holds: remove the previous copy so
# this one lands, and the previous setup pipeline with it.
pdo pipeline list | awk -F'\t' '$2 == "setup-starter-pipelines" { print $1 }' |
  while read -r id; do pdo pipeline delete "$id" >/dev/null; done
if pdo skill show pdo-starter-pipelines >/dev/null 2>&1; then
  pdo skill remove pdo-starter-pipelines >/dev/null
fi

pdo pipeline import "$here/setup-starter-pipelines.yaml" --skills "$tmp/skills.zip" >/dev/null
id=$(pdo pipeline list | awk -F'\t' '$2 == "setup-starter-pipelines" { print $1; exit }')
[ -n "$id" ] || die "the setup pipeline was not imported"
pdo pipeline validate "$id" >/dev/null

# Start from the branch checked out in the repository: PDSF writes its setup on
# `develop`, while a Run started without a branch starts from the remote's default one.
branch=$(git -C "$repo" rev-parse --abbrev-ref HEAD)
[ "$branch" != HEAD ] || die "$repo is on a detached HEAD: check out the branch to read"
git -C "$repo" ls-remote --exit-code --heads origin "$branch" >/dev/null 2>&1 ||
  die "branch $branch is not on origin: push it first, the Run reads the remote"
run=$(pdo run create "$id" --target-repo "$repo" --source-branch "$branch" --name "Set up starter pipelines")
echo "$run"
echo
echo "Open PDO and select the Run « Set up starter pipelines »: the agent is waiting for you in its node."
