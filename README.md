# playdqmj1-client

Native and WebAssembly 3D client for Dragon Quest Monsters: Joker built on wgpu with DS audio synthesis, split screen, replay studio, and CLI input bridge.

## Workspace

| Crate | Target | Responsibility |
| :--- | :--- | :--- |
| `playdqmj1-render` | Native, `wasm32` | Nitro GX command decoder, NSBTX RGBA texture decoder, 240 FPS and 30 FPS Classic DS animation clock, wgpu pipeline |
| `playdqmj1-audio` | `no_std`, `alloc` | 16-channel DS synthesizer for SDAT, SSEQ, SBNK, SWAR, IMA-ADPCM, PSG, and noise |
| `playdqmj1-ui` | `no_std`, `alloc` | Adaptive, Classic DS 256x192, and split screen viewport layout, F3 debug overlay state, JSON telemetry snapshot |
| `playdqmj1-native` | Native | Native CLI and GPU adapter probe loading local ROM assets |
| `playdqmj1-wasm` | `wasm32-unknown-unknown` | `wasm-bindgen` session exposing WebGPU and WebGL2 rendering, audio blocks, display modes, and F3 telemetry |

## Build and test

Requires the nightly Rust toolchain declared in `rust-toolchain.toml`.

```sh
cargo clippy --workspace --exclude playdqmj1-wasm --all-targets --locked -- -D warnings
cargo clippy -p playdqmj1-wasm --target wasm32-unknown-unknown --locked -- -D warnings
cargo test --workspace --exclude playdqmj1-wasm --locked
cargo build -p playdqmj1-wasm --target wasm32-unknown-unknown --release --locked
```

## License

MIT: [LICENSE](LICENSE).

## Related

| Repository | Role |
| :--- | :--- |
| [playdqmj1-core](https://github.com/FantasmaGlad/playdqmj1-core) | Deterministic core library, DS formats, simulation and binary protocol |
| [playdqmj1-reverse](https://github.com/FantasmaGlad/playdqmj1-reverse) | Extraction CLI, inspection tools and differential emulator harness |
| [playdqmj1-client](https://github.com/FantasmaGlad/playdqmj1-client) | Native and WebAssembly wgpu 3D client, DS audio synthesizer and CLI bridge |
| [playdqmj1-server](https://github.com/FantasmaGlad/playdqmj1-server) | Self-hosted Rust multiplayer server, public OpenAPI service and DS WFC gateway |
| [playdqmj1-web](https://github.com/FantasmaGlad/playdqmj1-web) | Static web shell and public leaderboard portal for play.dqmj1.wiki |
