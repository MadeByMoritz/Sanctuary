#!/bin/bash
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
 local name="$1" depends="$2" description="$3" root="$stage/$1"
 install -Dm755 "$target/release/$name" "$root/usr/bin/$name"
 install -Dm644 docs/RECOVERY.md "$root/usr/share/doc/$name/RECOVERY.md"
 local recommends=""
 if [[ $name == sanctuary ]]; then
 install -Dm755 media/build "$root/usr/lib/sanctuary/build"
 install -Dm755 media/init "$root/usr/lib/sanctuary/init"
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
CONTROL
 dpkg-deb --root-owner-group --build "$root" "$out/${name}_${version}_${arch}.deb"
}
cargo build --offline --locked --release --target-dir "$target"
build_deb sanctuary 'libc6 (>= 2.41), libgcc-s1' 'File snapshots, disk images and bootable recovery media'
if [[ ${1:-all} == core ]];then exit 0;fi
cargo build --manifest-path orbit/Cargo.toml --offline --locked --release --target-dir "${ORBIT_TARGET_DIR:-$target}"
target="${ORBIT_TARGET_DIR:-$target}"
build_deb sanctuary-orbit "sanctuary (= $version), libc6 (>= 2.41), libgcc-s1, libxkbcommon0" 'Orbit Kit graphical frontend for Sanctuary'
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
