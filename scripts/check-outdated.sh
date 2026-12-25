#!/usr/bin/env bash
# Fails when a direct dependency of the crate (normal, build or development) has a newer release
# on crates.io than the version Cargo.lock holds, and lists each one with both versions, also in
# the job summary when it runs in GitHub Actions. Yanked releases and pre-releases don't count, nor
# does binaryen-sys-next, which the update workflow moves (.github/workflows/update.yml).
#
# It needs cargo, curl, jq and GNU coreutils, and network access to index.crates.io.
#
# Usage: scripts/check-outdated.sh
set -euo pipefail

cd "$(dirname "$0")/.."

work="$(mktemp --directory)"
trap 'rm --recursive --force "$work"' EXIT

# The root package's direct dependencies but that one, each with its locked version.
cargo metadata --format-version 1 --locked >"$work/metadata.json"
jq --raw-output '
	(.packages | map({key: .id, value: .}) | from_entries) as $packages |
	.resolve.root as $root |
	.resolve.nodes[] | select(.id == $root) | .deps[] |
	$packages[.pkg] | select(.name != "binaryen-sys-next") | "\(.name) \(.version)"' "$work/metadata.json" | LC_ALL=C sort --unique >"$work/direct"

outdated=()
while read -r name locked; do
	latest="$(scripts/crates-io-latest.sh "$name")"
	if [[ "$latest" != "$locked" && "$(printf '%s\n' "$locked" "$latest" | sort --version-sort | tail --lines=1)" == "$latest" ]]; then
		outdated+=("| \`$name\` | $locked | $latest |")
	fi
done <"$work/direct"

if ((${#outdated[@]} == 0)); then
	echo "Every direct dependency but binaryen-sys-next is on its latest release: $(awk '{printf "%s%s %s", sep, $1, $2; sep=", "}' "$work/direct")."
	exit 0
fi
{
	echo '## Outdated direct dependencies'
	echo
	echo '| Dependency | In Cargo.lock | Latest |'
	echo '|---|---|---|'
	printf '%s\n' "${outdated[@]}"
	echo
	echo 'Raise the requirement in Cargo.toml to the latest release, run `cargo update`, and check that CI passes (CONTRIBUTING.md, "Dependencies").'
} >"$work/summary"
cat "$work/summary" >&2
if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
	cat "$work/summary" >>"$GITHUB_STEP_SUMMARY"
fi
exit 1
