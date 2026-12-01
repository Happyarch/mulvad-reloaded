# Arch package and local shims

Run `makepkg` as an ordinary user from a committed checkout with the
dependencies listed in `PKGBUILD`. The recipe builds the checked-out branch,
uses system Electron, and provides the normal Mullvad GUI, daemon, and CLI.
It conflicts with packages that install the same binaries or systemd units.
Installation leaves service activation to the administrator.

The package provides `browser-vpn` as a separate executable and desktop entry.
Register its absolute browser path and profile arguments in the launcher
configuration. The registration requires Selective VPN. See
`mullvad-selective-launcher/README.md` for the configuration format.

Run `mullvad-install-shims NAME [NAME ...]` as the user who owns the local
applications. The installer moves the requested executable entries from
`~/.local/bin` into `${XDG_DATA_HOME:-$HOME/.local/share}/mullvad-reloaded/targets`
and replaces their PATH entries with launcher symlinks. If local shims already
use a development launcher, rerun the installer with the same command names
after installing the package to point them at the packaged launcher.

Each shim requires Selective VPN by default. The development daemon currently
reports Selective as unavailable, so the default launch exits before user code.
Pass `--allow-no-vpn` to the installer to permit the per-invocation `--no-vpn`
argument. An override uses Standard host policy after matching the caller's
namespace to the root-owned marker written by the packaged service.

To restore an original, remove its launcher symlink in `~/.local/bin` and
move its executable or symlink back from the targets directory. After a tool
upgrade, check that its PATH entry and saved target still point to the intended
files.
