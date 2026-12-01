#!/usr/bin/env python3
"""Exercise parallel WireGuard transports in disposable Linux namespaces.

Requires user, mount and network namespaces, iproute2, wireguard-tools, ping,
nftables, tcpdump, and an available kernel WireGuard driver. The optional GotaTun
mode also requires the gotatun_namespace_lab helper and a TUN device.
Run this experiment in a disposable test VM.
"""

import contextlib
import errno
import os
import select
import signal
import socket
import subprocess
import sys
import tempfile
import time


def run(*args, input_data=None):
    result = subprocess.run(args, input=input_data, text=True, capture_output=True)
    if result.returncode:
        raise RuntimeError(f"command {args!r} failed: {result.stderr.strip()}")
    return result.stdout.strip()


def ip(*args):
    return run("ip", *args)


def namespace_matches_fd(name, fd):
    child = os.stat(f"/proc/self/ns/{name}")
    parent = os.fstat(fd)
    return (child.st_dev, child.st_ino) == (parent.st_dev, parent.st_ino)


def generate_keys(directory, name):
    private = run("wg", "genkey")
    public = run("wg", "pubkey", input_data=private + "\n")
    path = os.path.join(directory, name)
    with open(path, "w", encoding="ascii") as key_file:
        key_file.write(private + "\n")
    os.chmod(path, 0o600)
    return path, public


def wg(namespace, *args):
    prefix = ("ip", "netns", "exec", namespace) if namespace else ()
    return run(*prefix, "wg", *args)


def probe(namespace, destination):
    prefix = ("ip", "netns", "exec", namespace) if namespace else ()
    run(*prefix, "ping", "-c", "1", "-W", "4", destination)


def test_topology(parent_user, parent_mount, parent_network, gotatun_binary):
    fds = (parent_user, parent_mount, parent_network)
    if any(namespace_matches_fd(name, fd) for name, fd in zip(("user", "mnt", "net"), fds)):
        raise RuntimeError("expected new user, mount and network namespaces")
    for fd in fds:
        os.close(fd)
    if {name for _, name in socket.if_nameindex()} != {"lo"}:
        raise RuntimeError("expected a fresh loopback-only network namespace")

    # Private /run ensures ip-netns mounts and names cannot affect the host.
    run("mount", "--make-rprivate", "/")
    run("mount", "-t", "tmpfs", "-o", "mode=755", "tmpfs", "/run")
    ip("link", "set", "lo", "up")
    ip("netns", "add", "relay")
    ip("netns", "add", "selective")
    for namespace in ("relay", "selective"):
        ip("-n", namespace, "link", "set", "lo", "up")

    ip("link", "add", "uplink-test", "type", "veth", "peer", "name", "relay-link")
    ip("link", "set", "relay-link", "netns", "relay")
    ip("addr", "add", "192.0.2.1/24", "dev", "uplink-test")
    ip("link", "set", "uplink-test", "up")
    ip("-n", "relay", "addr", "add", "192.0.2.2/24", "dev", "relay-link")
    ip("-n", "relay", "link", "set", "relay-link", "up")

    with tempfile.TemporaryDirectory(prefix="wg-test-", dir="/run") as directory, contextlib.ExitStack() as cleanup:
        standard_private, standard_public = generate_keys(directory, "standard.key")
        selective_private, selective_public = generate_keys(directory, "selective.key")
        relay_a_private, relay_a_public = generate_keys(directory, "relay-a.key")
        relay_b_private, relay_b_public = generate_keys(directory, "relay-b.key")

        ip("link", "add", "standard-wg", "type", "wireguard")
        if not gotatun_binary:
            ip("link", "add", "selective-wg", "type", "wireguard")
            # Kernel WireGuard keeps the transport socket in its creation namespace.
            ip("link", "set", "selective-wg", "netns", "selective")
        for interface in ("relay-a", "relay-b"):
            ip("-n", "relay", "link", "add", interface, "type", "wireguard")

        wg(None, "set", "standard-wg", "private-key", standard_private, "fwmark", "0x1234", "peer", relay_a_public,
           "allowed-ips", "0.0.0.0/0", "endpoint", "192.0.2.2:51820")
        if gotatun_binary:
            helper = subprocess.Popen(
                [gotatun_binary, "/run/netns/selective", selective_private, relay_b_public],
                stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
            )
            def stop_helper():
                if helper.poll() is None:
                    helper.stdin.close()
                    try:
                        helper.wait(timeout=10)
                    except subprocess.TimeoutExpired:
                        helper.kill()
                        helper.wait()
                helper.stdout.close()
                helper.stderr.close()
            cleanup.callback(stop_helper)
            ready, _, _ = select.select([helper.stdout], [], [], 15)
            if not ready or helper.stdout.readline().strip() != "READY":
                if helper.poll() is None:
                    helper.kill()
                    helper.wait()
                raise RuntimeError(f"GotaTun helper failed to start: {helper.stderr.read()}")
        else:
            wg("selective", "set", "selective-wg", "private-key", selective_private, "fwmark", "0x1235", "peer", relay_b_public,
               "allowed-ips", "10.20.2.2/32", "endpoint", "192.0.2.2:51821")
        wg("relay", "set", "relay-a", "private-key", relay_a_private, "listen-port", "51820",
           "peer", standard_public, "allowed-ips", "10.20.1.1/32")
        wg("relay", "set", "relay-b", "private-key", relay_b_private, "listen-port", "51821",
           "peer", selective_public, "allowed-ips", "10.20.2.1/32")

        ip("addr", "add", "10.20.1.1/24", "dev", "standard-wg")
        for namespace, interface, address in (
            ("selective", "selective-wg", "10.20.2.1/24"),
            ("relay", "relay-a", "10.20.1.2/24"),
            ("relay", "relay-b", "10.20.2.2/24"),
        ):
            ip("-n", namespace, "addr", "add", address, "dev", interface)
            ip("-n", namespace, "link", "set", interface, "up")

        capture_path = os.path.join(directory, "uplink.pcap")
        capture = subprocess.Popen(
            ["tcpdump", "-n", "-U", "-i", "uplink-test", "-w", capture_path, "udp"],
            stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True,
        )
        try:
            time.sleep(1)
            if capture.poll() is not None:
                raise RuntimeError(f"tcpdump failed: {capture.stderr.read()}")
            # Selective connects with Standard off, then with Standard routing host
            # traffic through its own tunnel. Marked tunnel sockets use the uplink.
            probe("selective", "10.20.2.2")
            ip("link", "set", "standard-wg", "up")
            ip("route", "add", "default", "dev", "standard-wg", "table", "100")
            ip("rule", "add", "priority", "90", "fwmark", "0x1235", "table", "main")
            ip("rule", "add", "priority", "100", "not", "fwmark", "0x1234", "table", "100")
            run("nft", "-f", "-", input_data="""
                table inet dual_context_lab {
                    chain output {
                        type filter hook output priority filter; policy drop;
                        oifname { "lo", "standard-wg" } accept
                        oifname "uplink-test" ip daddr 192.0.2.2 udp dport 51820 meta mark 0x1234 accept
                        oifname "uplink-test" ip daddr 192.0.2.2 udp dport 51821 meta mark 0x1235 accept
                    }
                }
            """)
            probe(None, "10.20.1.2")
            probe("selective", "10.20.2.2")
            route = ip("route", "get", "192.0.2.2")
            if "dev standard-wg" not in route:
                raise RuntimeError(f"unexpected policy routing: {route}")
            for mark in ("0x1234", "0x1235"):
                marked_route = ip("route", "get", "192.0.2.2", "mark", mark)
                if "dev uplink-test" not in marked_route:
                    raise RuntimeError(f"unexpected marked route for {mark}: {marked_route}")

            marker = "wireguard-test-plaintext-7fa598cda39b"
            receiver_code = (
                "import socket; s=socket.socket(socket.AF_INET,socket.SOCK_DGRAM); "
                "s.bind(('0.0.0.0',9999)); s.settimeout(8); "
                "print(s.recvfrom(1024)[0].decode(),flush=True); "
                "print(s.recvfrom(1024)[0].decode(),flush=True)"
            )
            receiver = subprocess.Popen(
                ["ip", "netns", "exec", "relay", sys.executable, "-c", receiver_code],
                stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
            )
            try:
                time.sleep(0.5)
                sender = "import socket,sys; socket.socket(socket.AF_INET,socket.SOCK_DGRAM).sendto(sys.argv[2].encode(),(sys.argv[1],9999))"
                run(sys.executable, "-c", sender, "10.20.1.2", marker)
                run("ip", "netns", "exec", "selective", sys.executable, "-c", sender, "10.20.2.2", marker)
                received, receiver_error = receiver.communicate(timeout=10)
                if receiver.returncode or received.splitlines() != [marker, marker]:
                    raise RuntimeError(f"payload delivery failed: {received!r} {receiver_error}")
            finally:
                if receiver.poll() is None:
                    receiver.kill()
                    receiver.communicate()
            time.sleep(1)
        finally:
            capture.send_signal(signal.SIGINT)
            _, capture_error = capture.communicate(timeout=10)
        if capture.returncode != 0:
            raise RuntimeError(f"packet capture failed: {capture_error}")
        packets = run("tcpdump", "-n", "-r", capture_path)
        if "192.0.2.2.51820" not in packets or "192.0.2.2.51821" not in packets:
            raise RuntimeError("capture did not show both relay transport ports")
        with open(capture_path, "rb") as packet_file:
            if marker.encode() in packet_file.read():
                raise RuntimeError("application marker was visible on the uplink")

        ip("-n", "selective", "link", "set", "selective-wg", "down")
        blocked = subprocess.run(
            ["ip", "netns", "exec", "selective", "ping", "-c", "1", "-W", "2", "10.20.2.2"],
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        )
        if blocked.returncode == 0:
            raise RuntimeError("selective traffic succeeded while its tunnel was down")
        probe(None, "10.20.1.2")
        ip("-n", "selective", "link", "set", "selective-wg", "up")
        probe("selective", "10.20.2.2")

        # When Standard disconnects, leave its simulated lockdown policy active.
        ip("link", "set", "standard-wg", "down")
        ip("rule", "del", "priority", "100")
        for port in (51820, 51821):
            with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as unmarked:
                try:
                    unmarked.sendto(b"unmarked host traffic", ("192.0.2.2", port))
                except OSError as error:
                    if error.errno not in (errno.EPERM, errno.EACCES):
                        raise
                else:
                    raise RuntimeError(f"unmarked socket could send to relay port {port}")
        probe("selective", "10.20.2.2")
        backend = "GotaTun" if gotatun_binary else "kernel WireGuard"
        print(f"Parallel transports, selective down/up and simulated lockdown passed ({backend})")


def main():
    if len(sys.argv) == 6 and sys.argv[1] == "--child":
        test_topology(*(int(fd) for fd in sys.argv[2:5]), sys.argv[5])
        return
    if len(sys.argv) == 1:
        gotatun_binary = ""
    elif len(sys.argv) == 3 and sys.argv[1] == "--gotatun":
        gotatun_binary = os.path.abspath(sys.argv[2])
    else:
        raise SystemExit("usage: kernel_wireguard_topology.py [--gotatun HELPER_BINARY]")
    fds = [os.open(f"/proc/self/ns/{name}", os.O_RDONLY | os.O_CLOEXEC) for name in ("user", "mnt", "net")]
    try:
        subprocess.run(
            ["unshare", "--user", "--map-root-user", "--mount", "--net", "--", sys.executable,
             os.path.abspath(__file__), "--child", *(str(fd) for fd in fds), gotatun_binary],
            check=True, pass_fds=fds,
        )
    finally:
        for fd in fds:
            os.close(fd)


if __name__ == "__main__":
    main()
