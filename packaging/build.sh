#!/bin/bash
# SPDX-License-Identifier: LicenseRef-MOL-1.0
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)
arch=$(dpkg --print-architecture)
[[ $arch == amd64 ]] || { echo "Debian amd64 required"; exit 1; }
target="${CARGO_TARGET_DIR:-$PWD/target}"
out="$PWD/dist"
mkdir -p "$out"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
build_deb(){
 local name="$1" depends="$2" description="$3" long="$4" root="$stage/$1"
 install -Dm755 "$target/release/$name" "$root/usr/bin/$name"
 install -Dm644 docs/RECOVERY.md "$root/usr/share/doc/$name/RECOVERY.md"
 install -Dm644 LICENSE "$root/usr/share/doc/$name/copyright"
 if [[ $name == sanctuary-orbit ]]; then
  install -Dm644 orbit/THIRD-PARTY-LICENSES "$root/usr/share/doc/$name/THIRD-PARTY-LICENSES"
 else
  install -Dm644 THIRD-PARTY-LICENSES "$root/usr/share/doc/$name/THIRD-PARTY-LICENSES"
 fi
 gzip -9n "$root/usr/share/doc/$name/THIRD-PARTY-LICENSES"
 printf '%s (%s) stable; urgency=medium\n\n  * Release %s, see https://github.com/MadeByMoritz/Sanctuary/releases\n\n -- PinkStarOS <noreply@users.noreply.github.com>  %s\n' \
  "$name" "$version" "$version" "$(date -R -u -d "@${SOURCE_DATE_EPOCH:-$(date +%s)}")" |
  gzip -9n > "$root/usr/share/doc/$name/changelog.gz"
 local recommends=""
 if [[ $name == sanctuary ]]; then
 mkdir -p "$root/usr/lib/sanctuary"
 ln -s ../../bin/sanctuary "$root/usr/lib/sanctuary/points"
 install -Dm755 points/hook "$root/usr/share/initramfs-tools/hooks/sanctuary"
 install -Dm755 points/boot "$root/usr/share/initramfs-tools/scripts/local-bottom/sanctuary"
 install -Dm644 points/85sanctuary "$root/etc/apt/apt.conf.d/85sanctuary"
 install -Dm644 -t "$root/usr/lib/systemd/system" points/sanctuary-points.{timer,service}
 mkdir -p "$root/usr/lib/systemd/system/timers.target.wants"
 ln -s ../sanctuary-points.timer "$root/usr/lib/systemd/system/timers.target.wants/sanctuary-points.timer"
 install -Dm755 -t "$root/DEBIAN" points/{postinst,prerm,postrm}
 install -Dm755 grub/15_sanctuary "$root/etc/grub.d/15_sanctuary"
 install -Dm755 grub/kernel-hook "$root/etc/kernel/postinst.d/sanctuary"
 install -Dm755 grub/kernel-hook "$root/etc/kernel/postrm.d/sanctuary"
 printf '%s\n' /etc/apt/apt.conf.d/85sanctuary /etc/grub.d/15_sanctuary /etc/kernel/postinst.d/sanctuary /etc/kernel/postrm.d/sanctuary >"$root/DEBIAN/conffiles"
 install -Dm755 media/build "$root/usr/lib/sanctuary/build"
 install -Dm755 media/init "$root/usr/lib/sanctuary/init"
 install -Dm755 media/wizard "$root/usr/lib/sanctuary/wizard"
 ln -s ../lib/sanctuary/build "$root/usr/bin/sanctuary-media"
 recommends="Recommends: grub-common, grub-efi-amd64-bin, grub-pc-bin, xorriso, mtools, cpio, xz-utils, kmod, binutils, busybox-static | busybox, zstd"
 fi
 mkdir -p "$root/DEBIAN"
 if [[ "$name" == sanctuary-orbit ]];then
 install -Dm644 packaging/org.pinkstaros.Sanctuary.desktop "$root/usr/share/applications/org.pinkstaros.Sanctuary.desktop"
 fi
 cat >"$root/DEBIAN/control" <<CONTROL
Package: $name
Version: $version
Architecture: $arch
Section: utils
Priority: optional
Maintainer: PinkStarOS <noreply@users.noreply.github.com>
Depends: $depends
${recommends:+$recommends
}Description: $description
$long
CONTROL
 dpkg-deb --root-owner-group --build "$root" "$out/${name}_${version}_${arch}.deb"
}
cargo build --offline --locked --release --target-dir "$target"
build_deb sanctuary 'libc6 (>= 2.41), libgcc-s1, diffutils, zstd, initramfs-tools, systemd' 'File snapshots, disk images and bootable recovery media' ' Sanctuary saves files as snapshots with checksums, keeps restore points
 of the system that are exchanged at the next start, writes and restores
 images of whole drives and builds a bootable recovery medium.'
if [[ ${1:-all} == core ]];then exit 0;fi
cargo build --manifest-path orbit/Cargo.toml --offline --locked --release --target-dir "${ORBIT_TARGET_DIR:-$target}"
target="${ORBIT_TARGET_DIR:-$target}"
build_deb sanctuary-orbit "sanctuary (= $version), libc6 (>= 2.41), libgcc-s1, libxkbcommon0, pkexec" 'Orbit Kit graphical frontend for Sanctuary' ' The window of Sanctuary for the Orbit desktop: restore points, drive
 images and the recovery medium, with the same checks as the command.'
# Build the console separately so that no graphical dependency enters the rescue kit.
triple=x86_64-unknown-linux-gnu
args=()
if [[ -n ${STATIC_LIBRARY_DIR:-} ]]; then args+=(-L "native=$STATIC_LIBRARY_DIR");fi
CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS='-C target-feature=+crt-static' cargo rustc --offline --locked --release --bin sanctuary --target "$triple" --target-dir target -- "${args[@]}"
kit="sanctuary-recovery-$version-linux-amd64"
install -Dm755 "target/$triple/release/sanctuary" "$stage/$kit/sanctuary"
if readelf -d "$stage/$kit/sanctuary" | grep -q NEEDED;then exit 1;fi
install -m644 docs/RECOVERY.md "$stage/$kit/"
tar -C "$stage" --owner=0 --group=0 -czf "$out/$kit.tar.gz" "$kit"
cd "$out"
sha256sum "sanctuary_${version}_amd64.deb" "sanctuary-orbit_${version}_amd64.deb" "$kit.tar.gz" >SHA256SUMS
