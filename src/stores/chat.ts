import { create } from 'zustand'
import type { Block, Envelope, Message, Snapshot } from '../lib/pi-client'

export type Tool = { id: string; name: string; subject: string; output: string; status: 'running' | 'done' | 'error' }
type Notice = { id: string; title: string | null; message: string | null }

type Chat = {
  generation: number
  snapshot: Snapshot | null
  messages: Message[]
  partial: Block[]
  activities: Tool[]
  approval: Notice | null
  streaming: boolean
  disconnected: boolean
  error: string | null
  start: (generation: number, snapshot: Snapshot) => void
  replace: (generation: number, snapshot: Snapshot, reset?: boolean) => void
  ingest: (event: Envelope) => void
  setStreaming: (value: boolean) => void
  setError: (error: string | null) => void
  clearApproval: () => void
}

const initial = {
  generation: 0, snapshot: null, messages: [], partial: [], activities: [], approval: null,
  streaming: false, disconnected: false, error: null,
}

const textFrom = (blocks: Block[]) =>
  blocks.flatMap((block) => block.type === 'text' ? [block.text] : []).join('\n').slice(0, 40_000)

export const useChat = create<Chat>((set) => ({
  ...initial,
  start: (generation, snapshot) => set({ ...initial, generation, snapshot, messages: snapshot.messages, streaming: snapshot.streaming }),
  replace: (generation, snapshot, reset = false) => set((state) => {
    if (state.generation !== generation || state.disconnected) return state
    return { snapshot, messages: snapshot.messages, streaming: snapshot.streaming,
      ...(reset ? { approval: null, partial: [], activities: [] } : {}) }
  }),
  setStreaming: (streaming) => set({ streaming }),
  setError: (error) => set({ error }),
  clearApproval: () => set({ approval: null }),
  ingest: ({ generation, record }) => set((state) => {
    if (state.generation !== generation) return state
    switch (record.type) {
      case 'agent_start':
        return { streaming: true }
      case 'agent_settled':
        return { streaming: false, partial: [], approval: null }
      case 'message_start':
        return record.message.role === 'assistant' ? { partial: [] } : state
      case 'message_update': {
        const update = record.assistantMessageEvent
        if (update.type === 'other' || update.contentIndex >= 256) return state
        const partial = [...state.partial]
        const index = update.contentIndex
        const old = partial[index]
        while (partial.length <= index) partial.push({ type: 'other' })
        partial[index] = update.type === 'text_delta'
          ? { type: 'text', text: ((old?.type === 'text' ? old.text : '') + update.delta).slice(0, 128_000) }
          : { type: 'thinking', thinking: ((old?.type === 'thinking' ? old.thinking : '') + update.delta).slice(0, 128_000) }
        return { partial }
      }
      case 'message_end': {
        const message = record.message
        if (message.role === 'other') return state
        const failed = message.role === 'assistant' && message.stopReason === 'error'
        return { messages: [...state.messages.slice(-499), message], partial: [],
          ...(failed ? { error: 'The model could not finish this response. Check the selected model and its Pi provider configuration.' } : {}) }
      }
      case 'tool_execution_start': {
        const { command, path, pattern } = record.args
        const activity: Tool = { id: record.toolCallId, name: record.toolName,
          subject: command ?? path ?? pattern ?? '', output: '', status: 'running' }
        return { activities: [...state.activities.filter((item) => item.id !== activity.id).slice(-49), activity] }
      }
      case 'tool_execution_update':
      case 'tool_execution_end': {
        const output = textFrom(record.result.content)
        const updates: Tool = { id: record.toolCallId, name: record.toolName, subject: '', output,
          status: record.type === 'tool_execution_update' ? 'running' : record.isError ? 'error' : 'done' }
        const found = state.activities.some((item) => item.id === updates.id)
        return { activities: found
          ? state.activities.map((item) => item.id === updates.id ? { ...updates, subject: item.subject } : item)
          : [...state.activities.slice(-49), updates] }
      }
      case 'extension_ui_request':
        return record.method === 'confirm' ? { approval: record } : state
      case 'disconnected':
        return { disconnected: true, streaming: false, approval: null, partial: [], error: record.message }
      default:
        return state
    }
  }),
}))
