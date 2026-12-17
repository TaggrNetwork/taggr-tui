#!/bin/sh
# Install the TUI (binary taggr, package taggr-tui), or with --cli taggr-cli,
# from its latest release: one per
# version, made by CI when a push to main carries a new version of the crate.
#   curl -fsSL https://raw.githubusercontent.com/TaggrNetwork/taggr-tui/main/install.sh | sh
#   curl -fsSL https://raw.githubusercontent.com/TaggrNetwork/taggr-tui/main/install.sh | sh -s -- --cli
# TAGGR_TUI_INSTALL_DIR overrides the destination; the default is ~/.local/bin.
# NixOS installs the flake instead: nix profile add --no-write-lock-file github:TaggrNetwork/taggr-tui#taggr-tui
# (or #taggr-cli).
set -eu

repo=TaggrNetwork/taggr-tui
dir=${TAGGR_TUI_INSTALL_DIR:-"${HOME:-}/.local/bin"}

die() {
	printf 'install.sh: %s\n' "$*" >&2
	exit 1
}

# The TUI's releases are tagged v<version> and marked latest; the CLI's are
# tagged cli-v<version>.
name=taggr-tui
bin=taggr
prefix=v
for arg in "$@"; do
	case $arg in
	--cli) name=taggr-cli bin=taggr-cli prefix=cli-v ;;
	--tui) name=taggr-tui bin=taggr prefix=v ;;
	*) die "unknown argument $arg (--cli or --tui)" ;;
	esac
done

case ${HOME:-} in
'') [ -n "${TAGGR_TUI_INSTALL_DIR:-}" ] || die "HOME is not set; set TAGGR_TUI_INSTALL_DIR" ;;
esac

# NixOS: the package manager is the install that belongs there; the static
# binary would run, but the flake is what the Home Manager module builds on.
if [ -e /etc/NIXOS ]; then
	command -v nix >/dev/null 2>&1 ||
		die "NixOS without nix; install with: nix profile add --no-write-lock-file github:$repo#$name"
	nix profile add --no-write-lock-file "github:$repo#$name" ||
		die "nix profile add failed"
	printf 'installed %s via nix from github:%s#%s\n' "$name" "$repo" "$name"
	exit 0
fi

os=$(uname -s)
arch=$(uname -m)

case $os in
Darwin) os=apple-darwin ;;
Linux) os=unknown-linux-musl ;;
*) die "unsupported system: $os (Linux and macOS only)" ;;
esac

case $arch in
x86_64 | amd64) arch=x86_64 ;;
arm64 | aarch64) arch=aarch64 ;;
*) die "unsupported machine: $arch (x86_64 and aarch64 only)" ;;
esac

triple=$arch-$os
tar=$name-$triple.tar.gz

# Each tool named up front: a missing one would otherwise read as a failed
# download or, worse, a checksum mismatch.
command -v curl >/dev/null 2>&1 || die "curl is required"
if command -v sha256sum >/dev/null 2>&1; then
	sum="sha256sum -c"
elif command -v shasum >/dev/null 2>&1; then
	sum="shasum -a 256 -c"
else
	die "sha256sum or shasum is required to check the download"
fi

# The latest release is resolved to its tag once, so the version reported is
# the one downloaded even if a release lands meanwhile.
if [ "$name" = taggr-tui ]; then
	latest=$(curl -fsSLI -o /dev/null -w '%{url_effective}' "https://github.com/$repo/releases/latest") ||
		die "cannot find the latest release of $repo"
	tag=${latest##*/}
else
	# Newest first; the first cli-v tag is the latest CLI release.
	latest=$(curl -fsSL "https://api.github.com/repos/$repo/releases?per_page=100") ||
		die "cannot list the releases of $repo"
	tag=$(printf '%s\n' "$latest" | tr ',' '\n' |
		sed -n 's/.*"tag_name": *"\(cli-v[^"]*\)".*/\1/p' | head -n 1)
fi
case $tag in
"$prefix"[0-9]*) ;;
*) die "no $name release found (got '$tag')" ;;
esac
base="https://github.com/$repo/releases/download/$tag"

tmp=$(mktemp -d) || die "mktemp failed"
trap 'rm -rf "$tmp"' EXIT
trap 'exit 1' INT TERM HUP

curl -fsSL -o "$tmp/$tar" "$base/$tar" || die "download failed: $base/$tar"
curl -fsSL -o "$tmp/$tar.sha256" "$base/$tar.sha256" ||
	die "download failed: $base/$tar.sha256"

(cd "$tmp" && $sum "$tar.sha256") >/dev/null 2>&1 || die "checksum mismatch for $tar"

tar -xzf "$tmp/$tar" -C "$tmp" "$bin" || die "extract failed: $tar"

# The binary is the authority on whether it runs here, and it is asked before
# it replaces anything: a failure leaves an existing install as it was.
chmod 755 "$tmp/$bin"
"$tmp/$bin" --help >/dev/null ||
	die "the binary does not run on this system ($(uname -s)/$(uname -m)); build from source with
  cargo install --git https://github.com/$repo --locked $name"

mkdir -p "$dir" || die "cannot create $dir"
install -m 755 "$tmp/$bin" "$dir/$bin" || die "cannot install to $dir"
printf 'installed %s %s to %s\n' "$bin" "$tag" "$dir/$bin"

case ":$PATH:" in
*":$dir:"*) ;;
*) printf 'add %s to PATH to run it as `%s`\n' "$dir" "$bin" >&2 ;;
esac
