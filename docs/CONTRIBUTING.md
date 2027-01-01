# Contributing to PlayDQMJ1

These rules apply to every PlayDQMJ1 repository. Issues and pull requests are written in English.

1. Open an issue first for anything beyond a small fix: a new feature, a behavior change or a new dependency is accepted there before the work starts.
2. A pull request carries one logical change and the tests that prove it. A fixed bug keeps a test that failed before the fix.
3. Rules, formats and protocol belong to [playdqmj1-core](https://github.com/FantasmaGlad/playdqmj1-core), the PvP server to [playdqmj1-server](https://github.com/FantasmaGlad/playdqmj1-server), the site to [playdqmj1-web](https://github.com/FantasmaGlad/playdqmj1-web) and the ROM tools to [playdqmj1-reverse](https://github.com/FantasmaGlad/playdqmj1-reverse).
4. Never add a ROM, a save file, or an image, a sound or a text taken from the game, to an issue, a test or a commit: a test builds the bytes it reads.
5. Never use code that comes from a leak or from the development kit of the console.
6. A change to a rule of the game says how it was compared with the original: the region, the address or the scene, the input and the result.
7. No verdict of a test depends on the speed of the machine or on a server of the network. A test that needs a ROM or a graphics processor is marked `#[ignore]` with its reason. Say what you did not verify: a simulated run is not a real one.
8. The protocol, the public API and the browser contract do not change without a version bump. A new dependency explains its need, the alternatives and its license, which must be compatible with MIT.
9. The code carries no comment other than `// SAFETY:` and the reasons of lint exceptions.
10. Commits follow Conventional Commits, in lower case, with a scope: `fix(engine): keep the last picture of a lost surface`.

## Build

[rustup](https://rustup.rs) installs the compiler that `rust-toolchain.toml` pins. On Debian and Ubuntu:

```bash
git clone https://github.com/FantasmaGlad/playdqmj1-client.git
cd playdqmj1-client
sudo apt-get install -y libasound2-dev pkg-config
cargo run --release -p playdqmj1-native -- game.nds
```

## Checks

```bash
cargo fmt --all --check
cargo clippy --workspace --exclude playdqmj1-wasm --all-targets \
  --locked -- -D warnings
cargo clippy -p playdqmj1-wasm -p playdqmj1-worklet --locked \
  --target wasm32-unknown-unknown -- -D warnings
cargo test --workspace --exclude playdqmj1-wasm --locked
cargo deny check
```

The ignored tests need a European ROM of your own, given by an absolute path, and on Linux the Mesa software Vulkan driver and `Xvfb`:

```bash
export PLAYDQMJ1_ROM_EUR=/roms/game.nds
cargo test --workspace --exclude playdqmj1-wasm --locked \
  -- --include-ignored
```

Contributions are accepted under the [MIT license](../LICENSE). Conduct follows the [code of conduct](CODE_OF_CONDUCT.md). Security issues follow [SECURITY.md](SECURITY.md).
