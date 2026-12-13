#!/bin/sh
set -eu

policy="$(sed -e 's/[[:space:]]*#.*//' -e '/^[[:space:]]*$/d' openshell-policy.yaml)"
if [ "$policy" != 'version: 1' ]; then
    echo 'Expected the bundled policy with no egress grants' >&2
    exit 1
fi
printf '%s\n' '{"outputs":{"result":{"config_valid":true,"network_policy":"deny-all","runner":"openshell"},"observations":[{"type":"openshell_policy_verified","payload":{"source":"openshell-policy.yaml"}}]},"artifacts":[],"metrics":{},"status":"completed"}'
