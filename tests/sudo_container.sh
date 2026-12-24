#!/usr/bin/env bash
# Runs the root commands of an agent from its shell to a real sudo, in a
# throwaway container without a network: a made-up person with a made-up
# password. Needs Docker and an image with sudo, named in SUDO_IMAGE.
set -euo pipefail
cd "$(dirname "$0")/.."
image=${SUDO_IMAGE:-omarchy-pkg-builder:latest-x86_64-edge}
bin/guard cargo build --locked -p omarchycode --bin omarchycode
tests=$(bin/guard cargo test --locked -p omarchycode --lib --no-run --message-format=json 2>/dev/null |
  python3 -c 'import json,sys
for line in sys.stdin:
    row = json.loads(line)
    if row.get("executable") and row.get("target", {}).get("name") == "omarchycode": print(row["executable"])' | tail -1)
timeout 60 docker run --rm --network=none --user 0 --entrypoint bash \
  -v "$tests:/app/tests:ro" -v "$PWD/target/debug/omarchycode:/app/omarchycode:ro" "$image" -c '
    useradd -m t; echo "t:testpw123" | chpasswd; echo "t ALL=(ALL) ALL" > /etc/sudoers.d/t
    su t -c "BOOCODE_SUDO_CONTAINER=1 /app/tests --ignored --exact access::tests::an_agent_gets_root_as_far_as_its_thread_may --nocapture"'
