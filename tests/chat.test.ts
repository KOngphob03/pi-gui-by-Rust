import { beforeEach, describe, expect, it } from 'vitest'
import type { Snapshot } from '../src/lib/pi-client'
import { useChat } from '../src/stores/chat'

const snapshot: Snapshot = {
  messages: [], models: [], model: null, thinking: null, levels: [], sessions: [], session: null,
  contextPercent: null, totalTokens: null, cost: null, streaming: false,
}

beforeEach(() => useChat.getState().start(2, snapshot))

describe('Pi streaming state', () => {
  it('replaces a partial Unicode response with the final message', () => {
    const { ingest } = useChat.getState()
    ingest({ generation: 2, record: { type: 'agent_start' } })
    ingest({ generation: 2, record: { type: 'message_update', assistantMessageEvent: {
      type: 'text_delta', contentIndex: 0, delta: 'สวัสดี',
    } } })
    expect(useChat.getState().partial).toEqual([{ type: 'text', text: 'สวัสดี' }])
    ingest({ generation: 2, record: { type: 'message_end', message: {
      role: 'assistant', stopReason: 'stop', content: [{ type: 'text', text: 'สวัสดีครับ' }],
    } } })
    ingest({ generation: 2, record: { type: 'agent_settled' } })
    const state = useChat.getState()
    expect(state.messages).toHaveLength(1)
    expect(state.partial).toEqual([])
    expect(state.streaming).toBe(false)
  })

  it('ignores late records from the previous workspace', () => {
    useChat.getState().ingest({ generation: 1, record: { type: 'disconnected', message: 'Old process' } })
    expect(useChat.getState().disconnected).toBe(false)
    expect(useChat.getState().error).toBeNull()
  })

  it('retains tool status while avoiding duplicate tool cards', () => {
    const { ingest } = useChat.getState()
    ingest({ generation: 2, record: {
      type: 'tool_execution_start', toolCallId: '1', toolName: 'read', args: { path: 'main.rs' },
    } })
    ingest({ generation: 2, record: {
      type: 'tool_execution_end', toolCallId: '1', toolName: 'read', result: {
        content: [{ type: 'text', text: 'example result' }],
      },
    } })
    expect(useChat.getState().activities).toEqual([
      { id: '1', name: 'read', subject: 'main.rs', output: 'example result', status: 'done' },
    ])
  })
})
