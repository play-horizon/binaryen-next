#!/usr/bin/env bash
# Prints the latest release of a crate on crates.io, yanked ones and pre-releases left out, from
# the crates.io index (https://doc.rust-lang.org/cargo/reference/registry-index.html), and fails
# when there is none.
#
# It needs curl, jq and GNU coreutils, and network access to index.crates.io.
#
# Usage: scripts/crates-io-latest.sh <crate>
set -euo pipefail

name="${1,,}"
case "${#name}" in
1) path="1/$name" ;;
2) path="2/$name" ;;
3) path="3/${name:0:1}/$name" ;;
*) path="${name:0:2}/${name:2:2}/$name" ;;
esac

index="$(curl --silent --show-error --fail --retry 3 "https://index.crates.io/$path")"
latest="$(jq --raw-output 'select((.yanked | not) and (.vers | contains("-") | not)) | .vers' <<<"$index" |
	sort --version-sort | tail --lines=1)"
if [[ -z "$latest" ]]; then
	echo "crates.io lists no release of $name" >&2
	exit 1
fi
echo "$latest"
