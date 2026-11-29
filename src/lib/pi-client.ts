import { Channel, invoke } from '@tauri-apps/api/core'

export type Theme = 'system' | 'light' | 'dark'
export type Thinking = 'off' | 'minimal' | 'low' | 'medium' | 'high' | 'xhigh' | 'max'
export type Model = { provider: string; id: string; name: string; input: string[]; reasoning: boolean }
export type Workspace = { path: string; name: string }
export type Settings = { recent: Workspace[]; lastWorkspace: string | null; theme: Theme; writable: boolean }
export type Engine = { version: string; source: 'npm' | 'executable'; configuration: string | null }
export type Block = { type: 'text'; text: string } | { type: 'thinking'; thinking: string } | { type: 'other' }
export type Message =
  | { role: 'user'; content: string | Block[] }
  | { role: 'assistant'; content: Block[]; stopReason: string | null }
  | { role: 'other' }
export type Session = { key: string; name: string; date: number }
export type Attachment = { id: number; name: string }
export type Snapshot = {
  messages: Message[]; models: Model[]; model: Model | null; thinking: Thinking | null; levels: Thinking[]
  sessions: Session[]; session: string | null; contextPercent: number | null; totalTokens: number | null
  cost: number | null; streaming: boolean
}
export type Opened = {
  generation: number; workspace: Workspace; settings: Settings; engine: Engine; writable: boolean; chat: Snapshot
}
export type RecordEvent =
  | { type: 'agent_start' | 'agent_settled' | 'unknown' }
  | { type: 'message_start' | 'message_end'; message: Message }
  | { type: 'message_update'; assistantMessageEvent:
      | { type: 'text_delta' | 'thinking_delta'; contentIndex: number; delta: string }
      | { type: 'other' } }
  | { type: 'tool_execution_start'; toolCallId: string; toolName: string; args: { command?: string; path?: string; pattern?: string } }
  | { type: 'tool_execution_update' | 'tool_execution_end'; toolCallId: string; toolName: string; result: { content: Block[] }; isError?: boolean }
  | { type: 'disconnected'; message: string }
  | { type: 'extension_ui_request'; id: string; method: 'confirm' | 'notify'; title: string | null; message: string | null }
export type Envelope = { generation: number; record: RecordEvent }

export type OpenTarget = { type: 'pick' } | { type: 'create'; name: string } | { type: 'recent'; path: string }
export type Action =
  | { type: 'abort' | 'new_session' | 'compact' }
  | { type: 'prompt'; message: string; attachments: number[] }
  | { type: 'model'; provider: string; id: string }
  | { type: 'thinking'; level: Thinking }
  | { type: 'resume'; key: string }
  | { type: 'rename_session'; name: string }
  | { type: 'confirm'; id: string; confirmed: boolean }
  | { type: 'detach'; id: number }

export const pi = {
  bootstrap: () => invoke<{ settings: Settings; engine: Engine | null; error: string | null }>('bootstrap'),
  engine: (automatic: boolean) => invoke<Engine | null>('choose_engine', { automatic }),
  settings: (theme: Theme, writable: boolean) => invoke<Settings>('set_preferences', { theme, writable }),
  recent: (path: string, name: string | null) => invoke<Settings>('update_recent', { path, name }),
  open: (target: OpenTarget, onEvent: (event: Envelope) => void) => {
    const events = new Channel<Envelope>(onEvent)
    return invoke<Opened | null>('open_workspace', { target, events })
  },
  snapshot: (generation: number) => invoke<Snapshot>('snapshot', { generation }),
  action: (generation: number, action: Action) =>
    invoke<{ disposition?: string } | null>('action', { generation, action }),
  attach: (generation: number) => invoke<Attachment | null>('attach_image', { generation }),
}

export const modelKey = (model: Model | null) => model ? JSON.stringify([model.provider, model.id]) : ''

export function failure(error: unknown) {
  return typeof error === 'string' ? error : 'Pi Workspace could not complete this action.'
}
