#!/usr/bin/env python3
"""Exercise the disconnected network baseline in a disposable Linux namespace.

This is a kernel isolation experiment, not a test of the selective VPN client.
It requires unprivileged user namespaces, iproute2 and Python 3. No host network
configuration is changed. The child process enters new user and network
namespaces before it brings up its own loopback interface.
"""

import errno
import os
import socket
import subprocess
import sys


def same_namespace(name, parent_fd):
    current = os.stat(f"/proc/self/ns/{name}")
    parent = os.fstat(parent_fd)
    return (current.st_dev, current.st_ino) == (parent.st_dev, parent.st_ino)


def run_child(parent_user_fd, parent_network_fd):
    if same_namespace("user", parent_user_fd) or same_namespace("net", parent_network_fd):
        raise RuntimeError("expected distinct user and network namespaces")
    os.close(parent_user_fd)
    os.close(parent_network_fd)

    names = {name for _, name in socket.if_nameindex()}
    if names != {"lo"}:
        raise RuntimeError(f"unexpected network interfaces: {sorted(names)}")

    subprocess.run(["ip", "link", "set", "dev", "lo", "up"], check=True)

    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as receiver:
        receiver.bind(("127.0.0.1", 0))
        receiver.settimeout(2)
        with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as sender:
            sender.sendto(b"loopback", receiver.getsockname())
        if receiver.recv(32) != b"loopback":
            raise RuntimeError("loopback probe failed")

    unreachable = {errno.ENETUNREACH, errno.EHOSTUNREACH, errno.EAFNOSUPPORT}
    for family, address in ((socket.AF_INET, "198.51.100.1"), (socket.AF_INET6, "2001:db8::1")):
        for kind in (socket.SOCK_STREAM, socket.SOCK_DGRAM):
            for port in (53, 443):
                try:
                    with socket.socket(family, kind) as probe:
                        probe.settimeout(2)
                        probe.connect((address, port))
                except OSError as error:
                    if error.errno not in unreachable:
                        raise RuntimeError(
                            f"unexpected error for {address}:{port}, socket type {kind}: {error}"
                        ) from error
                else:
                    raise RuntimeError(f"external route unexpectedly available: {address}:{port}")
    print("Disposable loopback-only namespace passed IPv4/IPv6 TCP/UDP route checks")


def main():
    if len(sys.argv) == 4 and sys.argv[1] == "--child":
        run_child(int(sys.argv[2]), int(sys.argv[3]))
        return
    if len(sys.argv) != 1:
        raise SystemExit("This harness takes no arguments")
    user_fd = os.open("/proc/self/ns/user", os.O_RDONLY | os.O_CLOEXEC)
    network_fd = os.open("/proc/self/ns/net", os.O_RDONLY | os.O_CLOEXEC)
    try:
        subprocess.run(
            [
                "unshare", "--user", "--map-root-user", "--net", "--",
                sys.executable, os.path.abspath(__file__), "--child", str(user_fd), str(network_fd),
            ],
            check=True,
            pass_fds=(user_fd, network_fd),
        )
    finally:
        os.close(user_fd)
        os.close(network_fd)



if __name__ == "__main__":
    main()
