#!/bin/sh
set -eu

checksum="$(printf 'mirror-neuron-demo' | sha256sum | cut -d' ' -f1)"
printf '{"outputs":{"result":{"runner":"docker_worker","sha256":"%s"},"observations":[{"type":"checksum_computed","payload":{"sha256":"%s"}}]},"artifacts":[],"metrics":{},"status":"completed"}\n' "$checksum" "$checksum"
