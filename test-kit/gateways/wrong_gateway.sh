#!/bin/sh
# The small Rust test server. It answers each question with a real LLM reply, but it has no tools and no storage.
# Build it first: (cd gateways/rust-test-server && cargo build --release)
home=${HERMES_HOME:-$HOME/.hermes}
llm=$(sed -n 's/^ *base_url: *//p' "$home/config.yaml" | head -1 | tr -d "\"'")
sha=$(git -C "$HKIT_CHECKOUT" rev-parse HEAD)
exec "$(dirname "$(readlink -f "$0")")/rust-test-server/target/release/seam" "$home" "$sha" "$llm"
