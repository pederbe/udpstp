#!/usr/bin/env bash
set -euo pipefail
mode=$1
shift
case $mode in
    format) cargo fmt --all --check ;;
    lint) cargo clippy --locked --workspace --all-targets -- -D warnings ;;
    tests)
        cargo test --locked --workspace "$@"
        cargo test --locked -p udpstp --features fault-injection --test faults "$@"
        cargo test --locked -p udpstp --example setup_flood "$@"
        ;;
    req|links|glossary) cargo run --locked --package xtask -- "$mode" ;;
    doc) RUSTDOCFLAGS="-D warnings" cargo doc --locked --workspace --no-deps ;;
    fuzz) cargo clippy --locked --manifest-path fuzz/Cargo.toml --all-targets -- -D warnings ;;
    *) exit 2 ;;
esac
