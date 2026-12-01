//! Disposable VM experiment for separating a Linux TUN from GotaTun's UDP sockets.
//! This is an experimental test helper and is not a launcher or a VPN client.

#[cfg(target_os = "linux")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use gotatun::{
        device::{DeviceBuilder, Peer},
        tun::tun_async_device::TunDevice,
        udp::socket::UdpSocketFactory,
        x25519::StaticSecret,
    };
    use std::{io::Write, os::fd::AsRawFd};
    use talpid_types::net::wireguard::{PrivateKey, PublicKey};

    let arguments: Vec<_> = std::env::args_os().collect();
    if arguments.len() != 4 {
        return Err(
            "usage: gotatun_namespace_lab NETNS_PATH PRIVATE_KEY_FILE RELAY_PUBLIC_KEY".into(),
        );
    }
    let namespace = std::fs::File::open(&arguments[1])?;
    let private_key = PrivateKey::from_base64(std::fs::read_to_string(&arguments[2])?.trim())?;
    let public_key = PublicKey::from_base64(arguments[3].to_str().ok_or("invalid public key")?)?;

    // setns changes only this worker thread. It exits instead of returning to
    // the runtime pool, while the TUN descriptor remains bound to the namespace.
    let tun = std::thread::spawn(move || -> Result<tun::Device, String> {
        // SAFETY: namespace is an open descriptor that lives for this call.
        if unsafe { libc::setns(namespace.as_raw_fd(), libc::CLONE_NEWNET) } != 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let mut config = tun::Configuration::default();
        config.tun_name("selective-wg").mtu(1420);
        tun::create(&config).map_err(|error| error.to_string())
    })
    .join()
    .map_err(|_| "namespace worker panicked")??;

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async move {
        let tun = TunDevice::from_tun_device(tun::AsyncDevice::new(tun)?)?;
        let peer = Peer::new((*public_key.as_bytes()).into())
            .with_allowed_ips(vec!["10.20.2.2/32".parse()?])
            .with_endpoint("192.0.2.2:51821".parse()?);
        // Set SO_MARK at bind, before peers can produce transport packets.
        let device = DeviceBuilder::new()
            .with_udp(UdpSocketFactory::default())
            .with_ip(tun)
            .with_fwmark(0x1235)
            .with_private_key(StaticSecret::from(private_key.to_bytes()))
            .with_peer(peer)
            .build()
            .await?;
        println!("READY");
        std::io::stdout().flush()?;
        tokio::task::spawn_blocking(|| {
            let mut line = String::new();
            std::io::stdin().read_line(&mut line)
        })
        .await??;
        device.stop().await;
        Ok::<(), Box<dyn std::error::Error>>(())
    })
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("This experiment requires Linux");
    std::process::exit(1);
}
