#!/bin/sh
# SPDX-License-Identifier: LicenseRef-MOL-1.0
# The start menu entry (grub/15_sanctuary) and the kernel hook
# (grub/kernel-hook) against fake GRUB helpers and a fake /boot.
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
t=$(mktemp -d)
trap 'rm -rf "$t"' EXIT
fail=0
ok() { echo "ok   $1"; }
bad() { echo "FAIL $1"; fail=1; }

# grub-mkconfig_lib stand-in: just what 15_sanctuary uses.
mkdir -p "$t/lib" "$t/boot/sanctuary"
cat >"$t/lib/grub-mkconfig_lib" <<'LIB'
grub_quote() { sed "s/'/'\\\\''/g"; }
make_system_path_relative_to_its_root() { echo "/sanctuary"; }
prepare_grub_to_access_device() { echo "search --no-floppy --fs-uuid --set=root 1234-ABCD"; }
LIB
printf '#!/bin/sh\necho /dev/vda2\n' >"$t/lib/probe"
chmod 755 "$t/lib/probe"
entry() { SANCTUARY_GRUB_DEFAULTS=${SANCTUARY_GRUB_DEFAULTS:-/nonexistent} pkgdatadir=$t/lib grub_probe=$t/lib/probe SANCTUARY_BOOT_DIR=$t/boot/sanctuary sh "$here/grub/15_sanctuary" 2>/dev/null; }

out=$(entry)
[ -z "$out" ] && ok "no entry without /boot/sanctuary" || bad "entry without image: $out"

: >"$t/boot/sanctuary/linux"
: >"$t/boot/sanctuary/initrd"
out=$(SANCTUARY_LANG=de entry)
echo "$out" | grep -q "^menuentry 'Sanctuary Recovery' --class sanctuary --class recovery --id sanctuary-recovery {" && ok "entry with icon classes" || bad "menuentry line: $out"
echo "$out" | grep -q "search --no-floppy --fs-uuid --set=root 1234-ABCD" && ok "finds its partition" || bad "no search line"
echo "$out" | grep -q "linux /sanctuary/linux quiet loglevel=3 console=tty0$" && ok "German: no sanctuary.en" || bad "German linux line: $out"
echo "$out" | grep -q "initrd /sanctuary/initrd" && ok "initrd line" || bad "initrd line"
out=$(SANCTUARY_LANG=en entry)
echo "$out" | grep -q "console=tty0 sanctuary.en$" && ok "English: sanctuary.en" || bad "English linux line: $out"
out=$(GRUB_DISABLE_SANCTUARY=true entry)
[ -z "$out" ] && ok "GRUB_DISABLE_SANCTUARY=true hides it" || bad "not disabled: $out"
printf 'GRUB_TIMEOUT=5\nGRUB_DISABLE_SANCTUARY="true"\n' >"$t/grub"
out=$(SANCTUARY_GRUB_DEFAULTS=$t/grub entry)
[ -z "$out" ] && ok "GRUB_DISABLE_SANCTUARY in /etc/default/grub hides it" || bad "not disabled from file: $out"
printf 'GRUB_DISABLE_SANCTUARY=true\n' >"$t/a.cfg"
printf 'GRUB_DISABLE_SANCTUARY=false\n' >"$t/b.cfg"
out=$(SANCTUARY_GRUB_DEFAULTS="$t/a.cfg $t/b.cfg" entry)
[ -n "$out" ] && ok "a later file wins" || bad "later false ignored"
# Braces and quotes must balance for GRUB.
out=$(SANCTUARY_LANG=de entry)
[ "$(echo "$out" | tr -cd '{' | wc -c)" = "$(echo "$out" | tr -cd '}' | wc -c)" ] && ok "balanced braces" || bad "braces"
[ $(( $(echo "$out" | tr -cd "'" | wc -c) % 2 )) = 0 ] && ok "balanced quotes" || bad "quotes"
sh -n "$here/grub/15_sanctuary" && sh -n "$here/grub/kernel-hook" && ok "shell syntax" || bad "syntax"

[ "$fail" = 0 ] && echo "grub entry: all good"
exit "$fail"
