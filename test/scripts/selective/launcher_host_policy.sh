#!/bin/bash
set -euo pipefail
grep -qw "mullvad_selective_lab=1" /proc/cmdline
mkdir -p /etc/mullvad-vpn /run/mullvad-reloaded
cat > /etc/mullvad-vpn/selective-applications.json <<'JSON'
{"applications":{"example-tool":{"executable":"/usr/bin/printf","fixed_arguments":["%s|%s"],"allow_no_vpn":true}}}
JSON
stat -Lc '%d:%i' /proc/self/ns/net > /run/mullvad-reloaded/host-netns
result=$(mullvad-selective-launcher example-tool --no-vpn 'one arg' '--literal')
[[ "$result" == 'one arg|--literal' ]]
if mullvad-selective-launcher example-tool 'default'; then
    exit 1
fi
if unshare --net mullvad-selective-launcher example-tool --no-vpn test; then
    exit 1
fi
chmod 666 /run/mullvad-reloaded/host-netns
if mullvad-selective-launcher example-tool --no-vpn test; then
    exit 1
fi
echo 'Host override, default rejection, namespace rejection and marker permissions passed'
