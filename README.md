<div align="center">

<h1>Pi GUI by Rust</h1>

<p><strong>Your Pi setup, in a Windows desktop workspace.</strong></p>

<p>
  <a href="https://github.com/KOngphob03/pi-gui-by-Rust/actions/workflows/windows.yml"><img alt="Windows build status" src="https://github.com/KOngphob03/pi-gui-by-Rust/actions/workflows/windows.yml/badge.svg?branch=main"></a>
  <a href="docs/INSTALLATION.md"><img alt="Platform: Windows x64" src="https://img.shields.io/badge/Windows-x64-365b45"></a>
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-365b45"></a>
</p>

<p>
  <a href="https://github.com/KOngphob03/pi-gui-by-Rust/releases/download/v0.1.0/Pi.GUI.by.Rust_0.1.0_x64-setup.exe"><strong>Download .exe</strong></a> ·
  <a href="#get-started">Get started</a> ·
  <a href="#build-from-source">Build from source</a> ·
  <a href="#under-the-hood">Architecture</a> ·
  <a href="ROADMAP.md">Roadmap</a>
</p>

</div>

![Pi Workspace welcome screen on Windows](docs/screenshots/welcome.png)

Pi Workspace brings your existing Pi Coding Agent into a desktop app. Open a folder from Windows, select a configured model, and follow the response as it streams.

## Download for Windows

**[Download Windows x64 installer (.exe)](https://github.com/KOngphob03/pi-gui-by-Rust/releases/download/v0.1.0/Pi.GUI.by.Rust_0.1.0_x64-setup.exe)**

Run the unsigned installer to install Pi Workspace.

For the **portable ZIP**, sign in to GitHub and open the most recent successful run in [Windows builds on `main`](https://github.com/KOngphob03/pi-gui-by-Rust/actions/workflows/windows.yml?query=branch%3Amain+is%3Asuccess). Under **Artifacts**, download `pi-workspace-windows-x64-portable`. Extract the entire ZIP, then open `pi-gui-by-rust.exe`.

Both builds use the Pi Coding Agent installed on your computer.

## Get started

1. Install [Pi Coding Agent](https://pi.dev/) and [configure a provider in Pi](https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/docs/providers.md). Pi Workspace was tested with Pi 1.7.0.
2. Launch Pi Workspace with either download above.
3. Select **Open project** or **Create project**, then choose a model from the top bar. Pi starts in the folder you selected.

| In Pi Workspace | What you can do |
| --- | --- |
| **Chat** | Follow streaming Markdown, highlighted code, and reasoning when Pi provides it. Use <kbd>Enter</kbd> to send, <kbd>Shift</kbd> + <kbd>Enter</kbd> for a new line, and **Stop** to cancel. |
| **Projects and sessions** | Reopen recent folders and resume Pi conversations from the sidebar. |
| **Tool activity** | Follow Pi’s tool calls in the transcript and see context usage when Pi reports it. |
| **Image input** | Attach up to two PNG, JPEG, or WebP images when the selected model supports them. |
| **Appearance** | Choose a light, dark, or system theme. Preferences and recent folders are stored locally. |

> [!NOTE]
> Pi starts with read-only tools. Enable **File changes and shell tools** in Settings and reopen the project to approve write, edit, and shell actions individually.

## Build from source

On Windows 10/11 x64, install Visual Studio C++ Build Tools with a Windows SDK, WebView2, Rust stable, Node.js 22.12 or later, and Bun. See the [installation guide](docs/INSTALLATION.md) for details.

```powershell
git clone git@github.com:KOngphob03/pi-gui-by-Rust.git
cd pi-gui-by-Rust
bun install --frozen-lockfile
npm run tauri dev
```

Run `npm run tauri build` to create the Windows executable and NSIS installer. The installer lands in `src-tauri/target/release/bundle/nsis/` with the default Cargo build directory.

## Under the hood

```mermaid
flowchart LR
    UI["React · TypeScript"] <-->|Tauri desktop commands| Rust["Rust · Tokio"]
    Rust <-->|JSON Lines over stdin and stdout| Pi["Pi Coding Agent"]
    Pi --- Data["Existing provider credentials and sessions"]
```

Rust locates Pi and starts one `pi --mode rpc` subprocess in the active workspace. Pi owns provider credentials and session files. The GUI saves preferences and recent project metadata locally.

Provider login and custom models use Pi’s configuration. The desktop MVP disables third-party extensions and MCP servers. Pi's terminal themes apply to its terminal UI.

| Project docs | What you’ll find |
| --- | --- |
| [Architecture](docs/ARCHITECTURE.md) · [Pi RPC contract](docs/PI_RPC.md) | Process lifecycle, request handling, and event streaming |
| [Security](docs/SECURITY.md) · [Development](docs/DEVELOPMENT.md) | Tool approvals, security limits, and test commands |
| [Roadmap](ROADMAP.md) · [Changelog](CHANGELOG.md) | Planned work and changes by release |

[MIT License](LICENSE) · [Third-party notices](THIRD_PARTY_NOTICES.txt)
