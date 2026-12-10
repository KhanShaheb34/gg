#!/bin/sh
# Some GitHub-hosted Ubuntu runners start with no Ubuntu archive among apt's sources, only
# Microsoft's (first seen on image ubuntu-26.04 20261207.23.1, December 2026): apt-get then
# finds none of the packages CI installs. This puts the archive back for the runner's own
# release when no source names it, and does nothing on a runner that has one.
#
# Usage: sh scripts/ci-apt-sources.sh [apt-dir]   (apt-dir defaults to /etc/apt; tests pass
# another so that nothing of the machine's is touched)
set -eu

apt=${1:-/etc/apt}
if grep -rqsE 'archive\.ubuntu\.com|ports\.ubuntu\.com|apt-mirrors\.txt' \
  "$apt/sources.list" "$apt/sources.list.d"; then
  exit 0
fi

# shellcheck disable=SC1091 # the runner's own release file
. /etc/os-release
codename=${VERSION_CODENAME:?/etc/os-release names no codename}
case $(dpkg --print-architecture) in
  amd64 | i386) uri=http://archive.ubuntu.com/ubuntu security=http://security.ubuntu.com/ubuntu ;;
  *) uri=http://ports.ubuntu.com/ubuntu-ports security=$uri ;;
esac
signed=
keyring=/usr/share/keyrings/ubuntu-archive-keyring.gpg
[ -f "$keyring" ] && signed="Signed-By: $keyring"

echo "::warning::This runner's apt has no Ubuntu archive; adding $uri for $codename."
sudo mkdir -p "$apt/sources.list.d"
sudo tee "$apt/sources.list.d/ubuntu-archive.sources" > /dev/null <<EOF
Types: deb
URIs: $uri
Suites: $codename $codename-updates $codename-backports
Components: main restricted universe multiverse
$signed

Types: deb
URIs: $security
Suites: $codename-security
Components: main restricted universe multiverse
$signed
EOF
