#!/usr/bin/env bash
# Prints the items of Binaryen's C API some Rust sources use that are gone or changed between two
# versions of binaryen-sys-next's bindings, one per line, sorted: the name, the text before and the
# text after, separated by tabs, the text after being empty when the item is gone.
#
# The items are the functions, types and constants of the bindings that the sources name, and the
# types those are made of. They are compared without their attributes, documentation and line
# breaks. A parameter's new name counts: it can be the only sign that two parameters of one type
# changed places.
#
# It needs GNU awk and GNU coreutils.
#
# Usage: scripts/changed-c-api-items.sh <bindings before> <bindings after> <directory of the sources>
set -euo pipefail

work="$(mktemp --directory)"
trap 'rm --recursive --force "$work"' EXIT

# Each item of a bindings file, as `<name><tab><its text>`: from its `pub fn`, `pub type`,
# `pub const`, `pub static`, `pub struct` or `pub union` to the `;` or the `}` that ends it.
items() {
	gawk '
		/^ *pub (fn|type|const|static|struct|union) [A-Za-z_]/ && !item {
			match($0, /pub (const |static |fn |type |struct |union )(mut )?([A-Za-z0-9_]+)/, found)
			item = found[3]
			kind = found[1]
			text = ""
		}
		item {
			line = $0
			gsub(/^ +| +$/, "", line)
			if (line !~ /^(\/\/|#)/) text = text " " line
			if ((kind ~ /^(struct|union)/ && line ~ /^}|;$|\{}$/ && $0 !~ /^    /) || (kind !~ /^(struct|union)/ && line ~ /;$/)) {
				if (kind == "fn ") {
					gsub(/,? *\)/, ")", text)
					gsub(/\( +/, "(", text)
				}
				gsub(/ +/, " ", text)
				sub(/^ /, "", text)
				print item "\t" text
				item = ""
			}
		}' "$1" | LC_ALL=C sort
}
items "$1" >"$work/before"
items "$2" >"$work/after"

# The items the sources name, then, until there are no more, those their texts name.
grep --recursive --no-filename --only-matching --word-regexp --extended-regexp '[A-Za-z_][A-Za-z0-9_]*' "$3" |
	LC_ALL=C sort --unique >"$work/names"
while :; do
	LC_ALL=C join -t $'\t' "$work/names" <(LC_ALL=C sort --merge "$work/before" "$work/after") >"$work/used"
	{
		cat "$work/names"
		cut --fields=2 "$work/used" | tr --complement --squeeze-repeats 'A-Za-z0-9_\n' '\n'
	} | LC_ALL=C sort --unique >"$work/more"
	if cmp --silent "$work/names" "$work/more"; then
		break
	fi
	mv "$work/more" "$work/names"
done
LC_ALL=C join -t $'\t' "$work/names" "$work/before" >"$work/used-before"
LC_ALL=C join -t $'\t' "$work/names" "$work/after" >"$work/used-after"
if [[ ! -s "$work/used-before" ]]; then
	echo "$3 names no item of $1: this script can't read it" >&2
	exit 1
fi
if [[ ! -s "$work/used-after" ]]; then
	echo "$3 names no item of $2: this script can't read it" >&2
	exit 1
fi
LC_ALL=C join -t $'\t' -a 1 -o 0,1.2,2.2 "$work/used-before" "$work/used-after" |
	gawk --field-separator '\t' '$2 != $3'
