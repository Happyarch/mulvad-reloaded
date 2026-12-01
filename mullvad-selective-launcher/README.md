# Managed application launcher

The launcher validates registrations and command-line controls. Selective execution requires
daemon support for trusted namespace entry, resolver isolation and descriptor handling. The
current build rejects Selective launches. An explicit override uses host policy when the
caller's network namespace matches the root-owned marker written by the packaged service.

The system configuration is `/etc/mullvad-vpn/selective-applications.json`. Application keys
are invocation names. For example, after replacing each placeholder with the absolute path to the
locally installed executable, a configuration could contain:

```json
{
  "applications": {
    "browser-vpn": {
      "executable": "/absolute/path/to/browser",
      "fixed_arguments": ["--no-remote", "-P", "vpn-private", "--private-window"],
      "allow_no_vpn": false
    },
    "example-tool": {
      "executable": "/absolute/path/to/example-tool",
      "allow_no_vpn": true
    }
  }
}
```

The binary can be invoked through a symlink named for an application or as
`mullvad-selective-launcher IDENTITY [ARGS...]`. `--no-vpn` is a launcher control only before
`--`, can be supplied once, and requires `allow_no_vpn`. The launcher consumes the first `--`;
subsequent arguments are application arguments. The default is to require the selective VPN.
Registration does not affect existing processes. The unprivileged local application shims
also recognize the original executables saved by `mullvad-install-shims`. See
`packaging/arch/README.md` for migration and rollback.

The browser registration can also be kept in a user-local
`${XDG_DATA_HOME:-$HOME/.local/share}/mullvad-reloaded/browser.json` with the same
schema and the `browser-vpn` key.

Browser profile separation and remote-instance behavior still need testing with the installed
version.
