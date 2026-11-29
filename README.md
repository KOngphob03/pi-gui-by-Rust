# Pi GUI by Rust

Pi Workspace is a Windows desktop client for your existing Pi Coding Agent. Select a project folder from the app, choose a model already configured in Pi, and work in a streaming chat.

![Pi Workspace welcome screen on Windows](docs/screenshots/welcome.png)

## Use it

1. Install [Pi Coding Agent](https://pi.dev/) and configure a provider in Pi. The current integration is developed against Pi 1.7.0.
2. Install the Windows x64 build or launch the development build below.
3. Select **Open project** or **Create project**. Pi runs in that directory. Your recent projects and theme preferences are saved on this computer.
4. Choose the model from the top bar. Enter sends, Shift+Enter inserts a newline, and Stop cancels the current response. The sidebar lists saved Pi sessions for the current folder.

Pi Workspace shows Markdown, highlighted code, reasoning blocks supplied by Pi, tool activity, and context usage when Pi reports it. Models with image input support up to two PNG, JPEG or WebP attachments per prompt.

The app starts with read-only Pi tools. Turn on **File changes and shell tools** in Settings and reopen the project to let Pi request those actions individually.

## Build and run

You need Windows 10/11 x64, Visual Studio C++ Build Tools with a Windows SDK, WebView2, Rust stable, Node.js 22.12 or later, and Bun for the frontend lockfile. See [installation](docs/INSTALLATION.md) and [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

```powershell
git clone git@github.com:KOngphob03/pi-gui-by-Rust.git
cd pi-gui-by-Rust
bun install --frozen-lockfile
npm run tauri dev
```

Run `npm run tauri build` to produce the executable and NSIS installer. It uses the locally installed Pi engine and a WebView2 runtime.

## Architecture and data

React talks to Rust through Tauri's desktop command interface. Rust locates Pi and keeps one asynchronous `pi --mode rpc` subprocess for the selected workspace, with JSON Lines over standard input and output. Pi owns provider authentication and session files. The GUI stores only local preferences and project metadata.

- [Architecture](docs/ARCHITECTURE.md)
- [Pi RPC contract](docs/PI_RPC.md)
- [Security and limitations](docs/SECURITY.md)
- [Development checks](docs/DEVELOPMENT.md)
- [Roadmap](ROADMAP.md)

Provider login and custom model configuration use Pi's existing workflows. Third-party extensions, MCP servers and TUI themes are disabled in the initial GUI. Windows is the supported build target. The project code is available under the [MIT License](LICENSE).
