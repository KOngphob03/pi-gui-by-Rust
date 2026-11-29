# Development

Install dependencies with `bun install --frozen-lockfile`. The npm scripts work with those dependencies. Use the version of Pi under test, and verify any new operation in that version's installed documentation before exposing it through IPC.

```powershell
npm run lint
npm run typecheck
npm run build
npm run test
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
npm run tauri dev
npm run tauri build
```

The Rust process tests use `tests/mock-pi.mjs` with Node. They cover out-of-order responses, directory names with spaces and Thai text, streaming updates and tool activity, abort, malformed frames and unexpected exit without a provider account. The frontend tests verify the streaming state and workspace isolation.

To run the installed-engine smoke test without paid credentials, point the test at the installed Pi JavaScript entry point and run it with Node. The script creates a temporary agent config and localhost test provider, then removes both.

```powershell
$env:PI_SMOKE_CLI = "C:\path\to\pi\dist\bundle\cli.js"
node tests/live-pi.mjs
```

Manual smoke test: open the app and pick a scratch folder, check the Pi version, select a preconfigured model, send a prompt, stop a longer reply, and resume the saved session. Test with a folder containing Thai characters and spaces. Check the tool approval and denial paths before packaging.
