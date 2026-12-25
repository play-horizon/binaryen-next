#!/usr/bin/env bash
# Prints the commit a version of the crate was published from, as its package records it, for the
# tag of a version crates.io already has: main can have moved since, and a tag never changes. It
# fails when the package names no commit, or one that isn't in the history of HEAD.
#
# It needs curl, git, jq, tar and the whole git history, and network access to static.crates.io.
#
# Usage: scripts/published-commit.sh <version>
set -euo pipefail

cd "$(dirname "$0")/.."

package="binaryen-next-$1"
commit="$(curl --silent --show-error --fail --retry 3 "https://static.crates.io/crates/binaryen-next/$package.crate" |
	tar --extract --gzip --to-stdout "$package/.cargo_vcs_info.json" | jq --raw-output '.git.sha1')"
if ! git merge-base --is-ancestor "$commit" HEAD; then
	echo "$package was published from '$commit', which isn't in the history of HEAD" >&2
	exit 1
fi
echo "$commit"
