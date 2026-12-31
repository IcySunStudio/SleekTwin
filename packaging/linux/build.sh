#!/usr/bin/env bash
# Makes the two files that a Linux user can download: a .deb, and an archive for the other systems.
# It needs `cargo build --release --locked` before.
#
#   bash packaging/linux/build.sh packages
set -euo pipefail

mkdir -p "$1"
output=$(realpath "$1")
cd "$(dirname "$0")/../.."
# The oldest system: Ubuntu 22.04, and Zorin 17 which is made from it.
oldest=2.35

version=$(cargo metadata --no-deps --format-version=1 | jq -r '.packages[] | select(.name == "sleektwin") | .version')
# Nothing is built again. This only says where the build has written the licenses.
made=$(cargo build --release --locked --quiet --message-format=json |
    jq -r 'select(.reason == "build-script-executed" and (.package_id | contains("#sleektwin@"))) | .out_dir')

# The same folders as in the system.
tree=$(mktemp -d)
chmod 755 "$tree"
trap 'rm -rf "$tree"' EXIT
usr=$tree/usr
install -D -t "$usr/bin" target/release/sleektwin target/release/sleektwin-cli
install -D -m 644 -t "$usr/share/applications" packaging/linux/sleektwin.desktop
install -D -m 644 -t "$usr/share/icons/hicolor/scalable/apps" assets/brand/sleektwin.svg
install -D -m 644 "$made/licenses.txt" "$usr/share/doc/sleektwin/copyright"

# The names marked with "w" are not required: an older system does without them. The usual tool for this,
# dpkg-shlibdeps, counts them too, and would refuse these systems for nothing.
needed=$(objdump -T "$usr"/bin/* | grep -v '^[0-9a-f]* *w ' | grep -o 'GLIBC_[0-9.]*' | cut -d_ -f2 | sort -Vu | tail -1)
if [ "$(printf '%s\n' "$needed" "$oldest" | sort -V | tail -1)" != "$oldest" ]; then
    echo "::error::The app needs glibc $needed, but the package says that $oldest is enough."
    exit 1
fi

mkdir "$tree/DEBIAN"
cat > "$tree/DEBIAN/control" <<END
Package: sleektwin
Version: $version
Architecture: amd64
Section: utils
Priority: optional
Maintainer: IcySun Studio <IcySunStudio@users.noreply.github.com>
Homepage: https://github.com/IcySunStudio/SleekTwin
Installed-Size: $(du -sk "$usr" | cut -f1)
Depends: libc6 (>= $oldest), libgcc-s1, libxcb1, libxkbcommon0, libxkbcommon-x11-0
Recommends: ca-certificates, libegl1, libvulkan1, libwayland-client0, libwayland-egl1, mesa-vulkan-drivers, xdg-utils
Description: Can I delete this folder?
 Compares the content of the files, then tells you what is safe to delete and
 what exists nowhere else, whatever the names and the folders. It also finds
 duplicates.
END
# Some older systems cannot open the compression that Ubuntu 24.04 prefers.
dpkg-deb --root-owner-group -Zxz --build "$tree" "$output/SleekTwin-$version-linux.deb"

rm -r "$tree/DEBIAN"
mv "$usr" "$tree/SleekTwin-$version"
tar --create --gzip --owner=0 --group=0 --directory="$tree" \
    --file="$output/SleekTwin-$version-linux.tar.gz" "SleekTwin-$version"
ls -l "$output"
