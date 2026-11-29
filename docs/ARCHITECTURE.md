# Architecture

```mermaid
flowchart LR
  UI[React chat and workspace] -->|Tauri commands| App[Rust desktop app]
  App -->|Local preferences| Settings[Preferences JSON]
  App -->|Requests over stdin| Pi[Pi Coding Agent]
  Pi -->|Responses and events over stdout| App
  App -->|Bounded event stream| UI
  Pi --> Sessions[Pi session files]
  Pi --> Providers[Configured model providers]
```

- `src/` owns rendering, prompt composition and UI state. Zustand associates every event with its workspace generation so old processes cannot update the active transcript.
- `src-tauri/src/commands.rs` owns the command boundary, native dialogs, model and session actions, and projection of allowed response fields.
- `src-tauri/src/pi/` resolves the installed engine and owns line framing, request IDs, process lifetime and error handling. Each successful workspace change starts a new Pi process. Windows job objects clean up the process and its children.
- `src-tauri/src/workspace.rs` validates directories, stores GUI preferences and reads bounded session metadata. Conversation text comes from Pi RPC. GUI metadata is small and does not need a relational store.
