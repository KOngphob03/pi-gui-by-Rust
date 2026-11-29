# Installation

Install [Pi Coding Agent](https://pi.dev/) on Windows. For an npm installation you also need the Node.js executable on PATH. The app does not install Pi automatically. If Pi discovery fails, select the Pi executable or the `pi.cmd` installed by npm in Settings, or retry after correcting PATH.

Use Pi's supported provider configuration to enable models. Pi Workspace uses that configuration and lists models from Pi. See [Pi provider setup](https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/docs/providers.md).

For a local build install Rust stable with the x64 MSVC toolchain, Visual Studio C++ Build Tools, a Windows SDK and WebView2. Install Node.js and Bun for the frontend. Run `bun install --frozen-lockfile`, then `npm run tauri build`. The NSIS installer is produced under `src-tauri/target/release/bundle/nsis/` unless a different Cargo target directory is configured.
