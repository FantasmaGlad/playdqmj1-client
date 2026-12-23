# Contributing to PlayDQMJ1

PlayDQMJ1 plays by the rules of the original game, and each rule is checked against it. Issues and pull requests are written in English.

Open an issue first for anything beyond a small fix, such as a new feature, a behavior change or a new dependency: the change is accepted there before the work starts. A pull request carries one logical change, and a fix does not carry a refactoring. Rules, formats and protocol belong to [playdqmj1-core](https://github.com/FantasmaGlad/playdqmj1-core), the PvP server to [playdqmj1-server](https://github.com/FantasmaGlad/playdqmj1-server), the site to [playdqmj1-web](https://github.com/FantasmaGlad/playdqmj1-web) and the ROM tools to [playdqmj1-reverse](https://github.com/FantasmaGlad/playdqmj1-reverse). The contract between the events of a battle and its picture is in [STAGING.md](STAGING.md).

Never add a ROM, a save file, or an image, a sound or a text taken from the game, to an issue, a test or a commit: a test builds the bytes it reads. Never use code that comes from a leak or from the development kit of the console. A change to a rule of the game says how it was compared with the original: the region, the address or the scene, the input and the result.

A new feature comes with the tests that prove it. A fixed bug keeps a test that failed before the fix. No test depends on the clock or the network, and a test that needs a ROM or a graphics processor is marked `#[ignore]` with its reason. Say what you did not verify, such as a browser, a system or a real console: a simulated run is not a real one.

The protocol, the public API and the browser contract do not change without a version bump. A new dependency explains its need, the alternatives and its license, which must be compatible with MIT (`cargo deny check`). The code carries no comment other than `// SAFETY:` and the reasons of lint exceptions: names and tests say the rest.

## Setup

Install [rustup](https://rustup.rs). It reads `rust-toolchain.toml` and installs the pinned compiler with `rustfmt`, `clippy` and the WebAssembly target at the first `cargo` command. On Debian and Ubuntu:

```bash
git clone https://github.com/FantasmaGlad/playdqmj1-client.git
cd playdqmj1-client
sudo apt-get install -y libasound2-dev pkg-config
cargo run --release -p playdqmj1-native -- game.nds
```

## Checks

The checks a pull request must pass:

```bash
cargo fmt --all --check
cargo clippy --workspace --exclude playdqmj1-wasm --all-targets \
  --locked -- -D warnings
cargo clippy -p playdqmj1-wasm -p playdqmj1-worklet --locked \
  --target wasm32-unknown-unknown -- -D warnings
cargo test --workspace --exclude playdqmj1-wasm --locked
cargo deny check
```

CI also builds the WebAssembly modules, checks their size and lints the workflows.

With a European ROM of your own, `PLAYDQMJ1_ROM_EUR=/roms/game.nds cargo test --workspace --exclude playdqmj1-wasm --locked -- --include-ignored` runs the remaining tests. The path is absolute.

Commits follow Conventional Commits, in lower case, with a scope: `fix(engine): keep the last picture of a lost surface`.

Contributions are accepted under the [MIT license](../LICENSE). Conduct follows the [code of conduct](CODE_OF_CONDUCT.md). Security issues follow [SECURITY.md](SECURITY.md).
