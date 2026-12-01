# Dual-context Mullvad VPN client — implementation specification

**Status:** Proposed engineering baseline, revision 1.1  
**Target:** Linux (Arch Linux first), upstream Mullvad VPN desktop source  
**Upstream:** https://github.com/mullvad/mullvadvpn-app  
**License:** Preserve upstream GPL-3.0-or-later and applicable third-party notices.  
**Audience:** Coding agent and maintainers

## 1. Objective and scope

Maintain a downstream fork of Mullvad VPN that replaces the ordinary desktop installation with one integrated client. Preserve the ordinary Mullvad experience and add a second, independently controlled Selective VPN context. Use the upstream Electron/TypeScript/React frontend and Rust backend as the foundation; retain existing implementations wherever technically compatible. Do not create a second independently installed client or rewrite established VPN protocols.

The two contexts shall support simultaneous connections through independent parallel encrypted transports (Topology A). Ordinary applications use the host network, subject to Standard VPN policy. Explicitly managed application invocations and their descendants use the Selective VPN context, which remains fail-closed even when disconnected. All managed applications share one logical selective tunnel; per-application tunnels are out of scope. A multihop tunnel is still one logical connection context.

Keywords MUST, SHOULD and MAY denote mandatory requirements, recommended defaults, and optional behavior respectively. Proposed internal names and paths are illustrative until audited against the pinned upstream revision.

## 2. Upstream integration strategy

1. Fork the upstream repository, preserving history, licenses, attribution, tests and build infrastructure. Pin an identifiable upstream commit or release tag as the development baseline; record its SHA in the project documentation. Prefer a supported release baseline for initial integration unless a required feature demands main.
2. Use a narrowly scoped downstream patch series. Prefer existing crates, functions, components and data models; extend them at coherent boundaries instead of copying whole subsystems or introducing pervasive mode conditionals.
3. Preserve WireGuard, GotaTun, DAITA, multihop, quantum-resistant tunnel negotiation where supported, account/device APIs, relay discovery and filtering, DNS settings, connection state machinery, existing UI layout, maps, custom relay lists, diagnostics and tests. Do not substitute a simplified protocol implementation to meet a milestone.
4. Inspect actual source and dependency graph before selecting interfaces. Relevant starting points include `mullvad-daemon`, `mullvad-management-interface`, `mullvad-cli`, `mullvad-api`, `mullvad-relay-selector`, `mullvad-daemon-relay-selector`, `talpid-core`, `talpid-wireguard`, `talpid-routing`, `talpid-dns`, `talpid-cgroup`, `talpid-tunnel-config-client`, `mullvad-exclude` and `desktop/packages/mullvad-vpn`. Names reflect previously inspected upstream manifests, not a guarantee of future layout.
5. The coding agent is authorized to retrieve the complete upstream repository, initialize required submodules, fetch build dependencies and inspect or modify any source, manifest, generated binding, build script, test or packaging file needed for implementation. The listed paths are starting points, not a restriction or an exhaustive allowlist. Prefer focused changes and document their rationale; this authorization does not extend to deploying unverified networking changes on the live host.
6. Maintain an upstream-sync procedure, regression tests, and a record of changed security-sensitive behavior. Upstream audits do not establish security of the modified implementation.

## 3. Architecture

```text
             One desktop GUI / one tray / one CLI
                   Standard | Selective
                            |
                  Context-aware local IPC
                            |
                    One logical daemon
          +-----------------+-----------------+
          | shared services                   |
          | account, device API, relay data   |
          +-----------------+-----------------+
          |                                   |
   Standard controller                 Selective controller
   host routing / DNS                  dedicated network namespace
   upstream firewall                   persistent fail-closed policy
   independent identity                independent identity
          |                                   |
   encrypted transport A               encrypted transport B
          +-----------------+-----------------+
                    physical uplink
```

The daemon shall expose two stable context identifiers, `standard` and `selective`. Each owns its connection lifecycle, target and active relay, tunnel configuration, DNS policy, DAITA/multihop preferences, routing/firewall resources, device key material and status events. Account UI, relay inventory, API access and logging infrastructure may be shared, but mutable per-context state MUST NOT alias. Use separate registered device identities under the same account as the conservative initial design; account capacity and registration failures must be handled explicitly. Do not reuse one WireGuard private key concurrently across both contexts.

One daemon means one management authority, not necessarily one OS process. Isolated worker processes/threads are permitted where namespace operations or privilege boundaries require them. The standard context shall preserve existing behavior and default settings. The selective context shall not change the host default route or host DNS. Use a context-scoped resource abstraction or explicit ownership model for tunnel, routing, firewall and DNS operations. No context may clean up resources belonging to the other.

## 4. Network topology and isolation

### 4.1 Standard context

Retain upstream host routing, firewall, kill switch, lockdown, LAN access, split tunneling, DNS and tunnel features. Existing commands and settings default to this context. The intended changes to its firewall semantics are narrowly scoped selective transport coordination and Tailscale-aware local network sharing as specified below.

### 4.1.1 Tailscale-aware local network sharing

Extend the existing Standard VPN **Local network sharing / Allow local network access** setting to support Tailscale on Linux. Reuse upstream settings, UI, firewall and route management wherever possible. When enabled, ordinary host applications must be able to communicate with authorized tailnet peers while Standard VPN is connected, reconnecting or in lockdown, consistent with upstream LAN-sharing semantics. When disabled, remove downstream Tailscale exceptions; preserve existing upstream behavior. Tailscale remains separately installed and managed by its own daemon.

- Support Tailscale IPv4 `100.64.0.0/10` and IPv6 `fd7a:115c:a1e0::/48`. Match actual Tailscale interface and valid routes (normally `tailscale0`), not merely destination prefixes; CGNAT addresses can also exist on non-Tailscale networks. Permit appropriate inbound and outbound tailnet traffic without bypassing Tailscale ACLs/grants.
- Support accepted, explicitly authorized Tailscale subnet-router routes where feasible. Discover effective routes dynamically using supported Tailscale/Linux interfaces; do not indiscriminately exempt every advertised prefix, default routes (`0.0.0.0/0`, `::/0`), or exit-node Internet traffic. Reject unsafe or ambiguous exceptions. Reconcile route changes, interface removal, daemon restart and overlapping prefixes without fallback to a physical interface.
- Audit Tailscale's encrypted peer/DERP/control-plane transport and policy routing separately from tailnet payloads. Ensure coexistence with Mullvad marks, routing rules and nftables; if transport exceptions are necessary, constrain them to verified Tailscale-owned traffic and preserve Standard lockdown for ordinary host applications. Do not introduce a blanket public-Internet bypass. Direct peer connectivity versus DERP fallback must be tested; do not guarantee either without evidence.
- Support MagicDNS and explicitly configured tailnet split-DNS domains where feasible, without sending unrelated public DNS queries outside Standard VPN's configured resolver. Preserve existing DNS security policy and report conflicts explicitly.
- Update the existing setting description/help text to explain Tailscale support; no separate primary toggle is required. **Standard context only by default:** selective applications must not gain LAN, Tailscale, host proxy or exit-node access through this setting. Any future selective LAN exception requires separate explicit authorization and security review.
- When Tailscale is absent or stopped, ordinary LAN-sharing behavior must remain intact. Do not modify Tailscale configuration or ACLs automatically. Document supported networking mode (initially kernel/TUN mode), unsupported configurations and any required user setup.

Reference: https://tailscale.com/docs/reference/faq/other-vpns ; https://tailscale.com/docs/reference/reserved-ip-addresses ; https://tailscale.com/docs/features/subnet-routers .

### 4.2 Selective context

Create a persistent Linux network namespace with loopback and the required tunnel interface(s). No unrestricted physical interface or default Internet path may exist inside it. Preserve namespace identity while applications run, including during reconnect, rotation, daemon restart and explicit disconnect. Tunnel interfaces may be replaced without relocating managed processes. Ensure stale namespace handles cannot cause launches into a different or unrestricted environment.

For kernel WireGuard, evaluate upstream-compatible creation in the transport namespace followed by interface movement into the selective namespace. For userspace WireGuard/GotaTun (including DAITA), ensure the TUN interface is in the selective namespace while encrypted transport sockets are created in an appropriate uplink-capable namespace and routed independently of Standard VPN. Do not assume the kernel WireGuard socket namespace behavior applies to userspace sockets. Audit all auxiliary sockets and feature negotiation paths. Namespace entry is thread-specific on Linux; do not call `setns()` casually on a shared Tokio worker. Use dedicated workers or explicit namespace-bound socket/interface creation.

Both contexts shall reach their respective entry relays independently through the physical uplink, not through one another. Coordinate packet marks, policy routing, connection tracking and firewall exceptions centrally. Exempt only authenticated/privileged tunnel transport as narrowly as possible (owned socket/interface, endpoint, protocol and port as applicable); never exempt arbitrary managed traffic. Avoid conflicting marks and route table IDs. Do not hard-code assumed upstream mark values without checking the pinned source. Reconcile changes in Wi-Fi/Ethernet, DHCP, gateways, IPv4/IPv6, sleep/resume and network loss. If independent transport cannot be established safely, block the affected selective connection and report an error rather than silently nesting or leaking.

### 4.3 Mandatory security invariants

- Managed invocations cannot send or receive ordinary external application traffic outside their selective tunnel. The policy remains in force before connection, during transitions, after disconnect, during daemon crashes and after recovery. No automatic fallback to host networking.
- Apply isolation before executing target application code. Fail launch if namespace entry, required DNS isolation or privilege dropping fails. If the namespace is safe but tunnel unavailable, applications MAY launch blocked; recommended default is to abort CLI launches with a clear error and allow GUI launches only if the blocked state is explicit. This behavior is a proposed default, not a user-confirmed requirement.
- Keep the selective namespace and fail-closed policy independent of GUI lifetime and, where possible, daemon lifetime. Never destroy or loosen isolation simply because a controller stops. Recovery must reconcile existing processes and resources before accepting launches.
- Cover IPv4, IPv6, TCP, UDP, DNS and auxiliary application traffic. Disable unsupported address families within the selective environment or block them explicitly. No host resolver fallback. Ensure namespace-specific resolver configuration, including mount namespace or equivalent handling of `/etc/resolv.conf`, NSS and systemd-resolved interactions.
- Audit IPC delegation (D-Bus, browser remote commands, local proxies, desktop portals, inherited sockets and file descriptors). Network namespaces alone do not prevent host services from making requests on behalf of a process. Close unintended inherited network descriptors; define and test supported desktop integrations. Document residual limitations rather than claiming a hostile-code sandbox.
- Tunnel control-plane traffic must be identified separately from application payloads. Preserve upstream certificate verification, account credential protection, key handling and privacy-oriented logging. Do not expose private keys or account numbers in status, logs or diagnostics.
- Standard VPN lockdown must continue blocking ordinary host traffic according to upstream semantics. Selective transport exceptions are restricted to the selective encrypted transport; they must not grant arbitrary applications a lockdown bypass.

### 4.4 Required operating matrix

| Standard | Selective | Ordinary host applications | Managed applications |
|---|---|---|---|
| Off | Off | Host policy (normally direct) | Blocked |
| On | Off | Standard tunnel, subject to standard exclusions | Blocked |
| Off | On | Host policy (normally direct) | Selective tunnel |
| On | On | Standard tunnel, subject to standard exclusions | Selective tunnel, independently transported |

During selective rotation/reconnection only selective payload traffic is blocked; ordinary applications are unaffected. During standard rotation/reconnection selective transport SHOULD remain functional where physical connectivity permits; otherwise remain safely blocked and reconnect. No guarantee of uninterrupted application TCP sessions across relay changes.

## 5. Application launcher and managed identities

Provide a generic Rust launcher inspired by `mullvad-exclude`, with a documented configuration mapping invocation name to absolute target executable, fixed arguments and override permission. A single binary may be exposed through symlinks; do not replace package-owned executable files. Use OS-native argument handling (non-UTF-8 support where applicable), never shell interpolation. Preserve working directory, stdio, arguments, exit status and signals. Enter the environment before `exec`, drop supplementary groups/capabilities and elevated credentials correctly, and verify no privileged descriptors remain. Use a narrowly scoped privileged helper or authorized daemon launch mechanism; do not grant arbitrary root command execution. Validate peer credentials and launch requests. Secure privileged configuration against untrusted writes.

All managed launch identities have the same default: VPN required. Ordinary executables remain ordinary; no per-application default inversion.

| Invocation | Behavior |
|---|---|
| `browser` | Ordinary host policy; package-managed binary untouched |
| `browser-vpn` | Selective VPN required; separate private browsing instance |
| `example-tool`, `second-tool` | Selective VPN required |
| `example-tool --no-vpn`, `second-tool --no-vpn` | Explicit bypass of selective namespace for this invocation only; host policy still applies |

Additional tools may be registered using the same generic mechanism. Do not hard-code target paths or assume their installation methods. Avoid PATH recursion by executing configured absolute targets. Reject conflicting/duplicate routing controls and document flag parsing and `--` handling. Emit concise routing status on stderr without disrupting stdout pipelines. `--no-vpn` does not override Standard VPN, its lockdown or inherited network isolation; if already in the selective namespace, reject the bypass unless a separately authorized host-launch mechanism is explicitly designed. No implicit escapes by child processes. Do not expose bypass for `browser-vpn` (the ordinary browser is already available).

The managed browser MUST use an independent browser profile and process instance; use upstream-compatible invocation flags (e.g. `--no-remote -P vpn-private --private-window`, verify with installed version), optionally set permanent private mode in the dedicated profile. A distinct desktop entry, icon/name and optional distinct theme shall make the VPN instance recognizable. Ctrl+Shift+P in the ordinary browser continues to open ordinary private windows; do not modify browser source or hijack this shortcut. Test that existing browser instances cannot accept/delegate the VPN launch into the host context. A launcher is a workflow boundary, not system-wide enforcement against a user deliberately executing an unmanaged binary.

## 6. Connection lifecycle and relay policy

Maintain independent desired state and observed state for both contexts. Standard retains upstream behavior. Selective defaults: automatic connect on boot, automatic reconnect, daily rotation (24 hours), persistent preferred relay pool, mandatory kill switch. Explicit Disconnect sets desired state to disconnected and suppresses auto-reconnect/rotation until Connect; persist this choice across restart (proposed default). Reconnect and Rotate are explicit operations, not overrides of the kill switch.

Use upstream relay inventory and compatibility logic. Preferred relay membership is persistent and independent from the manually selected/currently active relay. Users can add/remove servers without immediately interrupting an active tunnel; removal prevents future automatic selection. Manual relay selection need not add the relay to the pool. Automatic selection and failover are restricted to eligible preferred relays by default; do not silently widen the pool. Empty or incompatible pool: retain an already healthy connection until a switch is required; report configuration error and remain blocked if no safe eligible connection can be made. Single eligible relay: reconnect may reuse it; rotation cannot claim successful exit change. Distinguish a relay ID from its public exit IP.

Rotation shall occur every 24 hours by default, configurable in GUI/CLI. Persist the next due time and last successful switch; use monotonic timing while running and reconcile wall-clock timestamps after restart/resume. Recommended policy: choose a different eligible exit without replacement until the eligible pool is exhausted, then reshuffle; avoid immediate repeats. Verify a different exit IP using an appropriate tunnel-bound check before declaring successful rotation. No claim of changed IP on verification failure. For multihop, rotate the exit and select compatible entry according to context preferences; preserve DAITA, multihop and quantum-resistant requirements. If selection fails, remain blocked and retry with bounded backoff; do not silently disable a security feature. Manual switching resets the daily deadline on success (proposed policy); reconnecting the same relay does not.

Use serialized, cancellation-safe transitions per context and coordinated shared transport/firewall updates. Prefer break-before-make: block payload egress, tear down or reconfigure the old tunnel, configure the new one, validate routing/handshake/connectivity/DNS as appropriate, then unblock. Control probes must be constrained to their intended path. On any failure, retain fail-closed policy. Reconnect current relay first after transient loss, then fail over to preferred relays after a bounded retry policy; use exponential backoff with jitter (suggest 1–60 seconds), avoiding tight loops. Explicit disconnect cancels pending retries and rotation. Handle stale events from superseded connection attempts using generation identifiers or equivalent synchronization.

## 7. GUI and tray

Retain Electron, TypeScript, React, Redux and upstream layout/style/components. Introduce two top-level connection tabs, **Standard** (ordinary Mullvad) and **Selective**. Both reuse existing connection/map/status/relay/settings components where possible and bind them to context-specific state. No duplicate frontend implementation or second tray process. Account and device management remain available (show the two device identities and their status). Retain map, multihop, DAITA, custom lists and relevant existing controls. Standard tab preserves existing behavior; Selective tab exposes:

- Connect/disconnect/reconnect and manual rotate; active relay/country/city/exit IP and map; meaningful transitional and error states.
- Relay inventory/search and selection; preferred pool management (add/remove, list, eligibility and active relay indications); next rotation deadline and configurable interval; automatic reconnection.
- Managed application configuration, including launch identity, executable and fixed arguments, override permission and validation; application registration must not silently reclassify existing processes. Removing a registration does not release existing processes from isolation.
- Independent DAITA, multihop, DNS and applicable security settings. Selective kill switch is displayed as enforced and cannot be disabled by a normal connection toggle. Do not expose upstream settings in Selective if they would violate the mandatory isolation policy.

Use a clean, vertically bisected shield tray icon, not the upstream padlock. Left half = Standard, right half = Selective, permanently. Green = on/connected and validated; red = intentionally off; yellow = problematic, transitional, reconnecting, rotating, failed or unknown. Use nine static SVG combinations or equivalent rendering; ensure legibility at 16–24 px. No lettering required. Tooltip/menu must provide textual per-context state for accessibility and distinguish selective blocked from ordinary host status. Never show green based solely on desired state. On IPC loss, mark affected states unknown/yellow rather than retaining stale green. If daemon is unavailable, no UI action may pretend success.

Keep tray controls context-specific. Closing the window or tray does not stop the daemon or rotation. Preserve upstream desktop accessibility and keyboard navigation.

## 8. Management interface, CLI, persistence

Extend existing gRPC/Protobuf local IPC rather than inventing a parallel protocol. Add explicit context identifiers to new operations/events or introduce a compatible context-aware service. Audit existing method schemas; do not casually change field numbers or types. Existing clients/commands should default to Standard where backward compatibility can be preserved. Reject unknown context IDs, tag all context-specific events, and provide authoritative snapshots on reconnect. Separate shared account/device operations from context-specific tunnel settings. Use upstream socket permissions and peer authorization, hardened for privileged launcher operations.

Illustrative CLI (exact syntax subject to existing Clap structure):

```sh
mullvad connect
mullvad status
mullvad --context selective connect
mullvad --context selective disconnect
mullvad --context selective status
mullvad --context selective relay rotate
mullvad --context selective relay preferred add <relay-id>
mullvad --context selective relay preferred remove <relay-id>
mullvad --context selective relay preferred list
```

Persist schema-versioned settings atomically. Migrate existing Mullvad settings into Standard without changing semantics; initialize Selective with safe defaults, requiring usable account/device and relay configuration before connecting. Keep per-context keys and settings separate; protect secret files with appropriate permissions. Avoid accidental account logout/revocation of the other context. Explicit shared logout must safely stop both contexts and leave selective applications blocked. Use systemd startup/restart integration and reconcile state after crashes. No independent official client installation is required or supported concurrently in this scope; packaging must prevent two daemons from claiming the same host resources. Provide migration and rollback instructions, including protection for still-running managed applications. Keep upstream license and distinguish downstream build/version and support identity.

## 9. Test and acceptance criteria

Use upstream unit/integration tests plus a Linux test environment (VM or isolated test harness) with controlled endpoints and packet capture. Do not first test firewall changes on the user's live host. Test both IPv4 and IPv6, DNS and TCP/UDP; distinguish ciphertext from application payload at the physical interface. A successful handshake alone is insufficient proof of isolation.

| ID | Acceptance criterion |
|---|---|
| A01 | Existing Standard-only behavior and upstream tests remain intact. |
| A02 | All four connection-state combinations match the operating matrix, including Standard lockdown and exclusions. |
| A03 | Both connected: physical capture shows independent encrypted transports to appropriate entry endpoints, not VPN-over-VPN; each context reports its own exit. |
| A04 | Managed process and descendants are isolated before first network operation; ordinary processes remain under host policy. |
| A05 | Selective disconnect, daemon kill/restart, failed setup, relay rotation, loss of uplink and resume produce no direct managed payload/DNS leak. |
| A06 | Standard connect/disconnect/rotation/lockdown does not expose selective traffic or grant an ordinary host bypass. |
| A07 | Separate browser profiles work concurrently; remote launch does not delegate to ordinary browser; normal private shortcut remains direct subject to host policy. |
| A08 | Explicit `--no-vpn` only bypasses selective policy for that invocation, respects Standard policy, and cannot implicitly escape inherited namespace isolation. |
| A09 | Launcher preserves args, stdio, exit code and signals; malformed config, permission failures, unauthorized IPC and unsafe namespace entry fail safely. |
| A10 | Rotation obeys preferred pool, changes validated exit when possible, persists deadline, handles empty/single/incompatible pools, and never falls back to direct. |
| A11 | Automatic reconnection recovers after transient loss, respects explicit disconnect, and avoids stale or overlapping state transitions. |
| A12 | DAITA and multihop work in both contexts, including concurrently where supported; incompatible relays are rejected and no silent feature downgrade occurs. |
| A13 | DNS, IPv6, host proxies, D-Bus/portal delegation and inherited socket cases are tested; limitations are documented and unsafe paths disabled or blocked. |
| A14 | Account/device identities remain distinct; registration limit, expired account, logout and key rotation fail safely. |
| A15 | GUI tabs, relay lists, map and tray colors reflect authoritative independent state; unknown state is never green; GUI restart does not disturb tunnels. |
| A16 | Settings migration, daemon restart, package upgrade and rollback are tested; no stale global rules, routes, DNS or keys interfere with either context. |
| A17 | With Standard local sharing enabled, authorized Tailscale IPv4/IPv6 peers and supported accepted subnet routes remain reachable across connect, reconnect and lockdown; with sharing disabled, downstream exceptions are removed. Ordinary LAN behavior remains intact. |
| A18 | Tailscale interface/route removal, overlapping CGNAT prefixes, exit-node/default routes, DNS conflicts and daemon restarts do not grant unintended physical-interface bypasses; selective processes remain isolated regardless of Standard LAN-sharing state. |

Security acceptance requires reproducible test evidence and review of changed privileged code; a successful build or UI demonstration is not sufficient. Record known limitations and test coverage gaps before marking a feature complete.

## 10. Implementation sequence and coding-agent instructions

**Milestone 0 — audit and design:** record upstream SHA, build baseline, run relevant tests, enumerate singleton assumptions and platform-specific global side effects. Inspect tunnel state machine, DNS, firewall, route managers, device storage, IPC, frontend store and tray assets. Trace kernel and userspace WireGuard transport socket creation. Produce a concrete file-level change plan and threat model. Do not assume proposed abstractions already exist.

**Milestone 1 — context infrastructure:** add context IDs, independent settings/state and event plumbing; preserve Standard-only operation and backward compatibility. Establish resource ownership and state migration tests. Do not enable a second live tunnel until resource isolation is implemented.

**Milestone 2 — selective networking:** prototype persistent namespace, transport placement and centralized firewall/routing coordination, including userspace WireGuard. Prove fail-closed behavior and Topology A in a VM. Integrate existing tunnel machinery and test simultaneous contexts. Implement Tailscale-aware Standard LAN sharing and validate A17–A18 in the same isolated test environment.

**Milestone 3 — launch integration:** implement generic launcher/helper, privilege separation, per-invocation override, managed configuration and separate browser instance integration. Test process inheritance and delegation paths.

**Milestone 4 — lifecycle and features:** preferred pool, manual selection, daily rotation, automatic reconnect/failover; preserve and validate account management, DAITA, multihop and applicable upstream security features.

**Milestone 5 — frontend:** reuse existing connection components, add context-aware tabs/settings, managed application UI, preferred pool controls and split-shield tray assets. Ensure errors and blocking states are explicit.

**Milestone 6 — packaging and release readiness:** Arch package, systemd integration, migration/rollback, complete acceptance matrix, security review and documentation. No deployment to production machine before isolation tests pass.

At each milestone, report modified files, upstream code reused, design deviations, tests run/results and unresolved blockers. Keep commits focused, do not mass-format unrelated upstream code, do not disable existing tests to make builds pass, and do not claim completion of untested security invariants. Prefer minimal working vertical slices over a wholesale rewrite. If a source audit disproves an assumption, document it and propose a compatible correction rather than weakening isolation.

## 11. Open decisions and assumptions

- Exact upstream revision and actual singleton refactor boundaries remain unverified by a full source audit. No fork or implementation has been created by this specification.
- Exact packet mark, socket ownership and routing design must be established from pinned source and VM testing, especially for GotaTun/DAITA and Standard lockdown. No guarantee of safe parallel transport exists until demonstrated.
- Device registration with two identities under one account is the proposed initial policy; verify API/account behavior and capacity before implementation.
- Daily rotation is required by default. Reset-on-manual-switch, boot auto-connect, persistent explicit disconnect, retry bounds, single-relay handling and blocked-launch UX are proposed engineering defaults; maintainers may revise them without weakening fail-closed behavior.
- GUI tab names, IPC field names, CLI syntax, package identity and exact configuration schema are provisional. Preserve familiar upstream UI, including account, map, DAITA and multihop. Existing subscription/payment screens should be retained where applicable rather than removed without justification.
- Tailscale support is required for Standard local sharing; accepted subnet routes, MagicDNS and transport coexistence require source-level investigation and integration testing. Standard-only scope is a conservative design default, not an explicit request to enable Tailscale for selective applications.
- Linux/Arch is the initial target; cross-platform selective support is out of scope. Retain upstream platform code/build guards where practical.
- Scope is accidental exposure prevention for trusted local applications, not containment of adversarial local code. IPC-mediated requests and user-controlled direct execution require explicit documentation and testing.
