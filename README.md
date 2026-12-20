# playdqmj1-client

Native and WebAssembly 3D client for PlayDQMJ1. It renders Dragon Quest Monsters: Joker assets, synthesizes DS audio in real time, and exposes display modes and diagnostics across desktop and browsers.

## Workspace

| Crate | Role |
| :--- | :--- |
| `playdqmj1-render` | Portable 3D rendering engine for DS assets |
| `playdqmj1-audio` | Multi-channel DS music and sound synthesizer |
| `playdqmj1-ui` | Display modes and F3 diagnostics overlay |
| `playdqmj1-native` | Desktop executable client |
| `playdqmj1-wasm` | WebAssembly client bindings |

## Related

| Repository | Role |
| :--- | :--- |
| [playdqmj1-core](https://github.com/FantasmaGlad/playdqmj1-core) | Core formats, deterministic logic, and protocol |
| [playdqmj1-reverse](https://github.com/FantasmaGlad/playdqmj1-reverse) | ROM extraction, inspection, and verification tools |
| [playdqmj1-client](https://github.com/FantasmaGlad/playdqmj1-client) | Native and WebAssembly 3D and audio client |
| [playdqmj1-server](https://github.com/FantasmaGlad/playdqmj1-server) | Multiplayer server, public API, and DS WFC gateway |
| [playdqmj1-web](https://github.com/FantasmaGlad/playdqmj1-web) | Static web shell and public portal for play.dqmj1.wiki |

## License

MIT: [LICENSE](LICENSE).
