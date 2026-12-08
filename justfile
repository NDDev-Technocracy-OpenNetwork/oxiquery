set windows-shell := ["bash", "-cu"]

default:
    @just --list

check:
    just --fmt --check
    cargo fmt --all -- --check
    cargo deny --locked check
    cargo shear

fix:
    just --fmt
    cargo fmt --all

test:
    cargo clippy --locked --all-targets --all-features -- -D warnings
    cargo check --locked --no-default-features
    cargo check --locked --no-default-features --features serde
    cargo nextest run --locked --all-features
    cargo test --locked --doc --all-features

verify: check test
    env RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps --all-features

build:
    cargo build --locked --release
