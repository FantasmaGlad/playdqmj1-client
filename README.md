# playdqmj1-client

Native and WebAssembly 3D client for PlayDQMJ1. It renders Dragon Quest Monsters: Joker assets, synthesizes DS audio in real time, and exposes display modes and diagnostics across desktop and browsers.

## Workspace

| Crate | Role |
| :--- | :--- |
| `playdqmj1-gfx` | GPU context, surfaces and DS model rendering |
| `playdqmj1-audio` | Multi-channel DS music and sound synthesizer driven by commands on the audio thread |
| `playdqmj1-engine` | Platform-free session, DS fixed-step clock, screen layouts, display windows and diagnostics |
| `playdqmj1-ui` | Embedded bitmap font, F3 overlay, settings menu and keyboard routing |
| `playdqmj1-native` | Desktop client: winit windows, cpal audio output and headless GPU and ROM probes |
| `playdqmj1-wasm` | WebAssembly client bindings; the ROM stays in JavaScript memory and is read by range |
| `playdqmj1-worklet` | WebAssembly synthesizer for the browser `AudioWorklet`, fed with encoded audio commands |

The JSON exchanged between the WebAssembly module and the web shell follows `schema/contract-v0.schema.json`; engine tests validate every emitted document against it.

On Linux the native client builds against the ALSA headers (`libasound2-dev` on Debian and Ubuntu). `cargo run -p playdqmj1-native --release -- --rom <path>` opens the windowed client; `--help` lists the probe modes.

## Related

| Repository | Role |
| :--- | :--- |
| [playdqmj1-core](https://github.com/FantasmaGlad/playdqmj1-core) | Core formats, save handling, deterministic battle simulation, and binary protocol |
| [playdqmj1-reverse](https://github.com/FantasmaGlad/playdqmj1-reverse) | ROM extraction, inspection, and differential verification tools |
| [playdqmj1-client](https://github.com/FantasmaGlad/playdqmj1-client) | Native and WebAssembly renderer, DS audio synthesizer, and F3 diagnostics |
| [playdqmj1-server](https://github.com/FantasmaGlad/playdqmj1-server) | WebSocket PvP server, ranked results, and public HTTP API |
| [playdqmj1-web](https://github.com/FantasmaGlad/playdqmj1-web) | Game page and public portal for play.dqmj1.wiki |

## License

MIT: [LICENSE](LICENSE).
