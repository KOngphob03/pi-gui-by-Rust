# Pi RPC

The integration targets the [Pi 1.7.0 RPC reference](https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/docs/rpc.md) and [command reference](https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/docs/rpc-commands.md). On Windows, discovery uses a native executable or runs a recognized npm package's declared Pi CLI directly with Node.

The app uses `get_state`, `get_messages`, `get_available_models`, `get_available_thinking_levels`, `get_session_stats`, `get_commands`, `set_model`, `set_thinking_level`, `prompt`, `abort`, `new_session`, `switch_session`, `set_session_name`, and `compact`. The CLI's `get_commands` lists extension commands, skills and templates. It is not a list of RPC operation names. Pi 1.7.0 does not expose a `list_sessions` RPC. The app lists files under Pi's workspace session directory and checks each header's working directory before opening it with `switch_session`.

The app correlates responses by ID. Message and tool events have no request ID and belong to the active workspace process. Assistant updates carry text and thinking deltas. `message_end` supplies the authoritative completed message. `agent_settled` marks completion after automatic retries. Confirmation dialogs use the [extension UI protocol](https://github.com/earendil-works/pi/blob/v1.7.0/packages/coding-agent/docs/rpc-extension-ui.md).

Input and output use LF-delimited UTF-8 JSON. An oversized or malformed output frame disconnects the client. Unknown record types are ignored. The app uses a bounded request queue and output stream with explicit timeout and disconnect handling.
