#!/usr/bin/env bash
# Prints what is left to release of the version Cargo.toml holds, as the outputs of a workflow's
# step: `version=<version>`, then `state=` and one of
#   released         it has its GitHub release, made last: nothing is left;
#   unreleased       crates.io has it, and its GitHub release is missing, with or without its tag;
#   unpublished      crates.io doesn't have it;
#   never-published  crates.io has no version of the crate: the first one is published by hand
#                    (CONTRIBUTING.md, "The first version").
#
# It needs cargo, curl, gh (signed in, or with GH_TOKEN) and jq, and network access to
# index.crates.io and to GitHub.
#
# Usage: scripts/release-state.sh >> "$GITHUB_OUTPUT"
set -euo pipefail

cd "$(dirname "$0")/.."

metadata="$(cargo metadata --no-deps --format-version 1 --locked)"
version="$(jq --raw-output '.packages[0].version' <<<"$metadata")"
releases="$(gh api --paginate 'repos/{owner}/{repo}/releases?per_page=100' --jq '.[].tag_name')"
versions="$(scripts/crates-io-versions.sh)"

if grep --quiet --fixed-strings --line-regexp "v$version" <<<"$releases"; then
	state=released
elif [[ -z "$versions" ]]; then
	state=never-published
elif grep --quiet --fixed-strings --line-regexp "$version" <<<"$versions"; then
	state=unreleased
else
	state=unpublished
fi
echo "version=$version"
echo "state=$state"
