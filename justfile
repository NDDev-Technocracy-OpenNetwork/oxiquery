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
    cargo check --locked --no-default-features --features isbn,postgres,serde
    cargo check --locked --no-default-features --features isbn,postgres,serde,wasm
    cargo check --locked --all-features
    cargo check --locked --target wasm32-unknown-unknown --no-default-features --features wasm
    cargo check --locked --target wasm32-unknown-unknown --no-default-features --features wasm,isbn,postgres,serde
    cargo check --locked --target wasm32-unknown-unknown --all-features
    cargo nextest run --locked --all-features
    cargo test --locked --doc --all-features

# Run the full checks, build the API documentation, and verify the crate.
verify: check test
    env RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps --all-features
    cargo package --locked --list --allow-dirty
    cargo package --locked --allow-dirty

# Build the release library.
build:
    cargo build --locked --release
