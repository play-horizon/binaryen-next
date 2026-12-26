#!/usr/bin/env bash
# Moves the crate to the latest release of binaryen-sys-next, so to a newer Binaryen: sets the
# dependency's exact version and the crate's version, in Cargo.toml and Cargo.lock. The crate's major
# version is Binaryen's release: a newer one gives <N>.0.0, and a new version of binaryen-sys-next on
# the same release the crate's next minor version. It builds and commits nothing: the update workflow
# commits the result and runs CI on it.
#
# It needs cargo, curl, jq and GNU coreutils, and network access to crates.io.
#
# Usage: scripts/update-binaryen.sh
#   Prints the release it moved to; nothing when the crate is already on the latest one.
set -euo pipefail

cd "$(dirname "$0")/.."

metadata="$(cargo metadata --no-deps --format-version 1 --locked)"
current="$(jq --raw-output '.packages[0].dependencies[] | select(.name == "binaryen-sys-next") | .req' <<<"$metadata")"
version="$(jq --raw-output '.packages[0].version' <<<"$metadata")"
latest="$(scripts/crates-io-latest.sh binaryen-sys-next)"
if [[ ! "$current" =~ ^=[0-9]+\.[0-9]+\.[0-9]+$ || ! "$version" =~ ^([0-9]+)\.([0-9]+)\.[0-9]+$ ]]; then
	echo "Cargo.toml holds no exact version of binaryen-sys-next ('$current'), or no release version of the crate ('$version')" >&2
	exit 1
fi
if [[ "${latest%%.*}" == "${BASH_REMATCH[1]}" ]]; then
	next="${BASH_REMATCH[1]}.$((BASH_REMATCH[2] + 1)).0"
else
	next="${latest%%.*}.0.0"
fi

if [[ "$(printf '%s\n' "${current#=}" "$latest" | sort --version-sort | tail --lines=1)" == "${current#=}" ]]; then
	echo "already on binaryen-sys-next ${current#=}" >&2
	exit 0
fi

sed --in-place \
	--expression "s/^binaryen-sys-next = \"$current\"$/binaryen-sys-next = \"=$latest\"/" \
	--expression "0,/^version = .*/s//version = \"$next\"/" Cargo.toml
cargo update --workspace --quiet
echo "$latest"
