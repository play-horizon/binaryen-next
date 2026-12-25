#!/usr/bin/env bash
# Fails when moving to the crate's version of binaryen-sys-next removed or changed an item of
# Binaryen's C API that src/ uses, unless scripts/c-api-changes.txt lists it as reviewed for that
# version. The compiler doesn't find every such change: Binaryen's handles are integers, so a
# parameter that changes from one kind of handle to another still compiles.
#
# It compares (scripts/changed-c-api-items.sh) the bindings of the version Cargo.lock holds with
# those of the version before it, from the git history: the newest commit, going back from HEAD
# along the first parents, whose Cargo.toml names another version. It passes when there is none.
#
# It needs cargo, git, jq, GNU awk and GNU coreutils, the whole git history, and network access to
# crates.io.
#
# Usage: scripts/check-c-api.sh
set -euo pipefail

cd "$(dirname "$0")/.."

work="$(mktemp --directory)"
trap 'rm --recursive --force "$work"' EXIT

# The version of binaryen-sys-next a Cargo.toml (standard input) requires.
required_version() {
	sed --quiet 's/^binaryen-sys-next = "=\(.*\)"$/\1/p'
}

# The path of the bindings of the version a manifest's Cargo.lock holds, which cargo downloads.
bindings_path() {
	cargo metadata --format-version 1 --locked --manifest-path "$1" |
		jq --raw-output '.packages[] | select(.name == "binaryen-sys-next") | .manifest_path | sub("Cargo.toml$"; "src/bindings.rs")'
}

current="$(required_version <Cargo.toml)"
if [[ -z "$current" ]]; then
	echo "Cargo.toml names no exact version of binaryen-sys-next" >&2
	exit 1
fi

git log --first-parent --format=%H -- Cargo.toml >"$work/commits"
previous=""
while read -r commit; do
	version="$(git show "$commit:Cargo.toml" | required_version)"
	if [[ -n "$version" && "$version" != "$current" ]]; then
		previous="$version"
		break
	fi
done <"$work/commits"
if [[ -z "$previous" ]]; then
	echo "The crate has had no other version of binaryen-sys-next than $current."
	exit 0
fi

mkdir --parents "$work/previous/src" "$work/previous/tests"
git show "$commit:Cargo.toml" >"$work/previous/Cargo.toml"
git show "$commit:Cargo.lock" >"$work/previous/Cargo.lock"
touch "$work/previous/src/lib.rs" "$work/previous/tests/main.rs"
before="$(bindings_path "$work/previous/Cargo.toml")"
after="$(bindings_path Cargo.toml)"

# The reviewed items of this version.
gawk -v version="$current" '
	/^#/ || /^$/ { next }
	$1 == "release" { reviewed = $2 == version; next }
	reviewed { print $1 }' scripts/c-api-changes.txt | LC_ALL=C sort --unique >"$work/reviewed"

scripts/changed-c-api-items.sh "$before" "$after" src >"$work/changed"
LC_ALL=C join -t $'\t' -v 1 "$work/changed" "$work/reviewed" >"$work/unreviewed"
if [[ -s "$work/unreviewed" ]]; then
	{
		echo "Items of Binaryen's C API the crate uses that binaryen-sys-next $current removed or changed since $previous (CONTRIBUTING.md, \"When the C API changes\"):"
		gawk --field-separator '\t' '{ print $1 "\n  before: " $2 "\n  after:  " $3 }' "$work/unreviewed"
	} >&2
	exit 1
fi
echo "The items of the C API the crate uses are the same in binaryen-sys-next $previous and $current, or reviewed."
