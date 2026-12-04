//! Provision the disconnected Selective baseline. No application or tunnel uses it yet.
//!
//! The bind mount deliberately lives outside the daemon's runtime directory, so a service
//! restart does not destroy the namespace. Never replace or modify an existing namespace here.

use anyhow::{Context, anyhow, bail, ensure};
use std::{
    fs::{self, File},
    os::{fd::AsRawFd, unix::fs::MetadataExt},
    path::Path,
    process::Command,
};

const NAME: &str = "mullvad-reloaded-selective";
const NETNS_DIR: &str = "/run/netns";
const NETNS_PATH: &str = "/run/netns/mullvad-reloaded-selective";
// _IO(NSIO, 0x3): returns the clone flag corresponding to the namespace type.
const NS_GET_NSTYPE: libc::c_ulong = 0xb703;

pub fn ensure() -> anyhow::Result<()> {
    let ip = ["/usr/bin/ip", "/usr/sbin/ip", "/sbin/ip"]
        .into_iter()
        .find(|path| Path::new(path).is_file())
        .context("iproute2 is not installed")?;

    if Path::new(NETNS_DIR).exists() {
        verify_directory()?;
    }
    match fs::symlink_metadata(NETNS_PATH) {
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            run(ip, &["netns", "add", NAME])?;
        }
        Err(error) => return Err(error).context("inspect Selective namespace mount"),
    }
    verify_directory()?;
    let metadata = fs::symlink_metadata(NETNS_PATH).context("inspect namespace mount")?;
    ensure!(
        metadata.file_type().is_file(),
        "namespace mount is not a regular file"
    );
    ensure!(metadata.uid() == 0, "namespace mount is not root-owned");
    let namespace = File::open(NETNS_PATH).context("open namespace mount")?;
    // SAFETY: ioctl only queries the namespace type of an open file descriptor.
    let namespace_type = unsafe { libc::ioctl(namespace.as_raw_fd(), NS_GET_NSTYPE) };
    ensure!(
        namespace_type == libc::CLONE_NEWNET,
        "mount is not a network namespace"
    );
    let mounted = namespace.metadata()?;
    let current = fs::metadata("/proc/self/ns/net")?;
    ensure!(
        (mounted.dev(), mounted.ino()) != (current.dev(), current.ino()),
        "namespace is the daemon network namespace"
    );

    let links: serde_json::Value =
        serde_json::from_slice(&run(ip, &["-j", "-n", NAME, "link", "show"])?)?;
    let links = links
        .as_array()
        .ok_or_else(|| anyhow!("invalid link inventory"))?;
    ensure!(
        links.len() == 1 && links[0]["ifname"] == "lo",
        "namespace contains unexpected interfaces"
    );
    for family in ["-4", "-6"] {
        let routes: serde_json::Value = serde_json::from_slice(&run(
            ip,
            &["-j", "-n", NAME, family, "route", "show", "table", "all"],
        )?)?;
        ensure!(
            routes.as_array().is_some_and(Vec::is_empty),
            "namespace contains routes"
        );
    }
    Ok(())
}

fn verify_directory() -> anyhow::Result<()> {
    let metadata = fs::symlink_metadata(NETNS_DIR).context("inspect netns directory")?;
    ensure!(
        metadata.file_type().is_dir() && metadata.uid() == 0 && metadata.mode() & 0o022 == 0,
        "netns directory must be root-owned and not writable by other users"
    );
    Ok(())
}

fn run(ip: &str, args: &[&str]) -> anyhow::Result<Vec<u8>> {
    let output = Command::new(ip)
        .args(args)
        .output()
        .context("execute iproute2")?;
    if !output.status.success() {
        bail!(
            "iproute2 failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(output.stdout)
}
