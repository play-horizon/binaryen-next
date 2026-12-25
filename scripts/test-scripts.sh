#!/usr/bin/env bash
# Tests scripts/changed-c-api-items.sh, on which the C API check relies (scripts/check-c-api.sh): on
# the two bindings files and the sources of scripts/tests/c-api, which reach some of the types only
# through the functions they use, it must print expected.txt, written by hand; and on bindings it
# can't read, before or after, it must fail and name the file.
#
# It needs diffutils, and what that script needs.
#
# Usage: scripts/test-scripts.sh
set -euo pipefail

cd "$(dirname "$0")/.."

cases=scripts/tests/c-api
scripts/changed-c-api-items.sh "$cases/before.rs" "$cases/after.rs" "$cases/src" | diff --unified "$cases/expected.txt" -
for bindings in "/dev/null $cases/after.rs" "$cases/before.rs /dev/null"; do
	read -r before after <<<"$bindings"
	if message="$(scripts/changed-c-api-items.sh "$before" "$after" "$cases/src" 2>&1)" ||
		[[ "$message" != *"names no item of /dev/null"* ]]; then
		echo "from $before to $after, changed-c-api-items.sh passed or didn't name the file it can't read: '$message'" >&2
		exit 1
	fi
done
echo "The scripts' tests pass."
