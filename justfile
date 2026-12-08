set windows-shell := ["bash", "-cu"]

# List the available recipes.
default:
    @just --list

# Check formatting, dependency licenses, and unused dependencies.
check:
    just --fmt --check
    cargo fmt --all -- --check
    cargo deny --locked check
    cargo shear

# Format the Just file and Rust sources.
fix:
    just --fmt
    cargo fmt --all

# Run build lints, feature checks, tests, and doctests.
test:
    cargo clippy --locked --all-targets --all-features -- -D warnings
    cargo check --locked --no-default-features
    cargo check --locked --no-default-features --features serde
    cargo nextest run --locked --all-features
    cargo test --locked --doc --all-features

# Run the full checks and build the API documentation.
verify: check test
    env RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps --all-features

# Build the release library.
build:
    cargo build --locked --release
