#!/bin/sh
# Collects the texts from the source into boomlet.pot and merges them into each translation.
#   po/update.sh            update the files
#   po/update.sh --check    fail if they are out of date or a translation is incomplete
set -eu
cd "$(dirname "$0")/.."
new=$(mktemp)
trap 'rm -f "$new"' EXIT
xgettext --language=Rust --keyword=gettext --keyword=fill --from-code=UTF-8 --package-name=boomlet --add-comments=TRANSLATORS \
    --msgid-bugs-address=https://github.com/SaladinSetyo/boomlet/issues --sort-by-file -o "$new" src/cli.rs src/i18n.rs src/ui/*.rs src/ui/*/*.rs
sed -i 's/charset=CHARSET/charset=UTF-8/' "$new"
# xgettext does not look inside Rust macros, so a text there would be missed without a word. Compare with a plain search.
msgcat --no-wrap "$new" | python3 -I -c '
import re, sys
known = sys.stdin.read()
missed = []
for path in sys.argv[1:]:
    for text in re.findall(r"\b(?:gettext|fill)\(\s*\"((?:[^\"\\\\]|\\\\.)*)\"", open(path).read()):
        if "\n" not in text and "msgid \"%s\"" % text not in known:
            missed.append(path + ": " + text)
sys.exit("xgettext missed these; move them out of the macro:\n" + "\n".join(missed) if missed else 0)
' src/cli.rs src/i18n.rs src/ui/*.rs src/ui/*/*.rs
plain() { grep -v -e '^"POT-Creation-Date' -e '^#' "$1"; }
if [ "${1:-}" = --check ]; then
    [ "$(plain "$new")" = "$(plain po/boomlet.pot)" ] || { echo "po/boomlet.pot is out of date: run po/update.sh"; exit 1; }
    for po in po/*.po; do
        left=$(msgattrib --untranslated "$po"; msgattrib --only-fuzzy "$po")
        [ -z "$left" ] || { echo "$po is incomplete"; exit 1; }
        msgfmt --check -o /dev/null "$po"
    done
    exit 0
fi
cp "$new" po/boomlet.pot
for po in po/*.po; do [ -e "$po" ] || continue; msgmerge --quiet --update --backup=none "$po" po/boomlet.pot; done
