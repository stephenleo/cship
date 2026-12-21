#!/usr/bin/env sh
# Build the playground's WebAssembly renderer into docs/.vitepress/wasm/
# (gitignored), where docs/.vitepress/theme/playground/Playground.vue loads it from.
#
# Needs the wasm32-unknown-unknown target and wasm-bindgen-cli at the version
# pinned in wasm/Cargo.toml:
#   rustup target add wasm32-unknown-unknown
#   cargo install wasm-bindgen-cli --version 0.2.126 --locked
set -eu

cd "$(dirname "$0")/.."

want=$(sed -n 's/^wasm-bindgen *= *"=\(.*\)"$/\1/p' wasm/Cargo.toml)
have=$(wasm-bindgen --version | cut -d' ' -f2)
if [ "$want" != "$have" ]; then
  echo "wasm/build.sh: wasm-bindgen-cli is $have but wasm/Cargo.toml pins $want." >&2
  echo "Run: cargo install wasm-bindgen-cli --version $want --locked" >&2
  exit 1
fi

# Optimise for size: the module is downloaded by every playground visitor.
CARGO_PROFILE_RELEASE_OPT_LEVEL=s \
  cargo build -p cship-wasm --target wasm32-unknown-unknown --release

out=docs/.vitepress/wasm
rm -rf "$out"
wasm-bindgen --target web --no-typescript --out-dir "$out" \
  target/wasm32-unknown-unknown/release/cship_wasm.wasm
ls -l "$out"
