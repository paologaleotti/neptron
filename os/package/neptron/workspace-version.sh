#!/bin/sh
# Prints the version of the NEPTRON workspace: the `version` key of the
# [workspace.package] table of the root Cargo.toml ($1). This key is the
# one source of the version. The Buildroot packages of the workspace
# (external.mk) and the notes of the image (install-licences.sh) read it
# here, so no other file holds a copy that can differ.
#
# The script reads only the form that the root Cargo.toml uses: LF line
# ends, the header `[workspace.package]` as written, the key on its own
# line and a value in double quotes. It fails on any other form, on a
# missing or second key, and on a value that is not a version, so a
# change of the form stops the build and never gives a wrong version.
#
# The patterns list the characters one by one: a range such as a-z
# follows the locale, and in a UTF-8 locale it can hold accented letters.

set -eu

manifest=$1

fail() {
	echo "workspace-version: $manifest: $*" >&2
	exit 1
}

[ -r "$manifest" ] || fail "cannot read the file"
cr=$(printf '\r')
if grep -q "$cr" "$manifest"; then
	fail "has CR LF line ends; write it with LF line ends"
fi

version=$(awk '
	/^[ \t]*\[/ { table = $0; sub(/[ \t]*(#.*)?$/, "", table); next }
	table == "[workspace.package]" && /^[ \t]*version[ \t]*=/ {
		value = $0
		if (sub(/^[ \t]*version[ \t]*=[ \t]*"/, "", value) == 0) {
			print "!"
			next
		}
		sub(/".*$/, "", value)
		print value
	}' "$manifest")

case $version in
'')
	fail "no line version = \"X.Y.Z\" in a table [workspace.package]"
	;;
*"
"*)
	fail "more than one version in [workspace.package]"
	;;
'!')
	fail "the version in [workspace.package] is not in double quotes"
	;;
esac

digits=0123456789
pre=0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz.-
core=${version%%-*}
rest=${version#"$core"}
major=${core%%.*}
minor=${core#*.}
minor=${minor%%.*}
patch=${core#*.*.}
bad=no
case $core in
*.*.*.*) bad=yes ;;
*.*.*) ;;
*) bad=yes ;;
esac
for part in "$major" "$minor" "$patch"; do
	case $part in
	'' | *[!$digits]*) bad=yes ;;
	esac
done
case $rest in
'') ;;
-) bad=yes ;;
-*)
	case ${rest#-} in
	*[!$pre]*) bad=yes ;;
	esac
	;;
esac
if [ $bad = yes ]; then
	fail "$version is not a version (X.Y.Z or X.Y.Z-PRE)"
fi
printf '%s\n' "$version"
