# Adapted from Arch Linux's mullvad-vpn PKGBUILD by Carl Smedstad and contributors.
pkgname=mullvad-reloaded
pkgver=2026.6
pkgrel=4
pkgdesc='Downstream Mullvad VPN client with Selective VPN controls'
arch=('x86_64')
url='https://github.com/Happyarch/mulvad-reloaded'
license=('GPL-3.0-or-later')
depends=('dbus' 'electron42' 'glibc' 'hicolor-icon-theme' 'iproute2' 'libgcc' 'libmnl' 'libnftnl' 'systemd')
makedepends=('git' 'npm' 'protobuf' 'rustup')
optdepends=('libappindicator-gtk3: tray icon')
provides=("mullvad-vpn=$pkgver" "mullvad-vpn-daemon=$pkgver")
conflicts=('mullvad-vpn' 'mullvad-vpn-daemon' 'mullvad-vpn-bin' 'mullvad-vpn-beta' 'mullvad-vpn-beta-bin')
backup=('etc/mullvad-vpn/selective-applications.json')
options=('!lto')
# Build the exact committed checkout containing this recipe.
source=("mullvadvpn-app::git+file://$startdir")
b2sums=('SKIP')

prepare() {
  cd "$srcdir/mullvadvpn-app"
  # The UI embeds pkgver while mullvad-version adds a -dev hash for an
  # untagged checkout. Tag this isolated build tree so the daemon reports the
  # same version as the UI. This does not alter the user's checkout.
  git tag --force "$pkgver" HEAD
  git submodule update --init dist-assets/binaries
  cargo fetch --locked --target "$(rustc --print host-tuple)"
  install -Dm644 packaging/arch/electron-builder.yml desktop/packages/mullvad-vpn/electron-builder.yml
  cd desktop
  ELECTRON_SKIP_BINARY_DOWNLOAD=1 npm ci --ignore-scripts --no-audit --no-fund
  npm run build-typescript -w nseventforwarder
  npm run build-typescript -w windows-utils
}

build() (
  cd "$srcdir/mullvadvpn-app"
  # jemalloc's configure rejects absolute build paths containing spaces.
  export CARGO_TARGET_DIR
  CARGO_TARGET_DIR=$(mktemp -d /tmp/mullvad-reloaded-build.XXXXXXXX)
  trap 'rm -rf -- "$CARGO_TARGET_DIR"' EXIT
  export CARGO_PROFILE_RELEASE_LTO=false

  cargo build --frozen --release \
    -p mullvad-daemon -p mullvad-cli -p mullvad-setup -p mullvad-problem-report \
    -p mullvad-exclude -p mullvad-selective-launcher

  install -Dm755 -t arch-bin "$CARGO_TARGET_DIR"/release/{mullvad,mullvad-daemon,mullvad-setup,mullvad-problem-report,mullvad-exclude,mullvad-selective-launcher}
  for shell in bash zsh fish; do
    arch-bin/mullvad shell-completions "$shell" arch-bin
  done

  cd desktop/packages/mullvad-vpn
  npm run build
  local electron_version
  electron_version=$(pacman -Q electron42)
  electron_version=${electron_version#* }
  electron_version=${electron_version##*:}
  npx --no-install electron-builder --linux dir \
    -c.electronDist=/usr/lib/electron42 \
    -c.electronVersion="${electron_version%-*}" \
    -c.extraMetadata.version="$pkgver.0"
)

package() {
  cd "$srcdir/mullvadvpn-app"
  local lib="$pkgdir/usr/lib/mullvad-reloaded"
  install -Dm644 -t "$lib" desktop/packages/mullvad-vpn/dist/linux-unpacked/resources/app.asar \
    dist-assets/ca.crt dist-assets/relays/relays.json
  install -Dm755 -t "$pkgdir/usr/bin" arch-bin/{mullvad,mullvad-daemon,mullvad-problem-report,mullvad-selective-launcher}
  install -Dm755 arch-bin/mullvad-setup "$lib/mullvad-setup"
  ln -s ../../bin/mullvad-daemon "$lib/mullvad-daemon"
  ln -s ../../bin/mullvad-problem-report "$lib/mullvad-problem-report"
  install -Dm4755 arch-bin/mullvad-exclude "$pkgdir/usr/bin/mullvad-exclude"
  install -Dm755 packaging/arch/mullvad-reloaded.sh "$pkgdir/usr/bin/mullvad-vpn"
  install -Dm755 packaging/arch/install-shims "$pkgdir/usr/bin/mullvad-install-shims"
  install -Dm755 packaging/arch/record-host-netns "$lib/record-host-netns"
  ln -s mullvad-selective-launcher "$pkgdir/usr/bin/browser-vpn"

  install -Dm644 -t "$pkgdir/usr/lib/systemd/system" dist-assets/linux/mullvad-{daemon,early-boot-blocking}.service
  sed -i \
    -e 's|^RequiresMountsFor=.*|RequiresMountsFor=/usr/lib/mullvad-reloaded|' \
    -e 's|^Environment=.*|Environment=MULLVAD_RESOURCE_DIR=/usr/lib/mullvad-reloaded|' \
    -e '/^\[Service\]/a RuntimeDirectory=mullvad-reloaded\nRuntimeDirectoryMode=0755\nExecStartPre=/usr/lib/mullvad-reloaded/record-host-netns' \
    "$pkgdir/usr/lib/systemd/system/mullvad-daemon.service"

  install -Dm644 packaging/arch/selective-applications.json "$pkgdir/etc/mullvad-vpn/selective-applications.json"
  install -Dm644 dist-assets/linux/apparmor_mullvad "$pkgdir/etc/apparmor.d/mullvad"
  install -Dm644 arch-bin/mullvad.bash "$pkgdir/usr/share/bash-completion/completions/mullvad"
  install -Dm644 arch-bin/_mullvad "$pkgdir/usr/share/zsh/site-functions/_mullvad"
  install -Dm644 arch-bin/mullvad.fish "$pkgdir/usr/share/fish/vendor_completions.d/mullvad.fish"
  install -Dm644 -t "$pkgdir/usr/share/applications" packaging/arch/{mullvad-reloaded,browser-vpn}.desktop
  local size
  for size in 16 32 128 256 512; do
    install -Dm644 "graphics/macOS/icon-$size.png" "$pkgdir/usr/share/icons/hicolor/${size}x${size}/apps/mullvad-vpn.png"
  done
  install -Dm644 LICENSE.md "$pkgdir/usr/share/licenses/$pkgname/LICENSE.md"
}
