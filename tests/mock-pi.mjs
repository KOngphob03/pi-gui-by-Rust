import { createInterface } from 'node:readline'
import { setTimeout } from 'node:timers'

const mode = process.argv[2]
let finish
const write = (value) => process.stdout.write(JSON.stringify(value) + '\n')
for await (const line of createInterface({ input: process.stdin, crlfDelay: Infinity })) {
  const { id, type, message, sessionPath } = JSON.parse(line)
  const response = (data) => write({ type: 'response', id, command: type, success: true, data })
  if (type === 'get_state') {
    if (mode === 'malformed') process.stdout.write('not json\n')
    else if (mode === 'exit') process.exit(4)
    else if (mode === 'reorder') setTimeout(() => response({ cwd: process.cwd() }), 35)
    else response({ cwd: process.cwd() })
    continue
  }
  if (type === 'prompt') {
    write({ type: 'agent_start' })
    write({ type: 'new_pi_event' })
    write({ type: 'message_end', message: { role: 'user', content: message } })
    write({ type: 'message_update', assistantMessageEvent: { type: 'text_delta', contentIndex: 0, delta: 'ภาษาไทย' } })
    write({ type: 'tool_execution_start', toolCallId: 'call-1', toolName: 'read', args: { path: 'file.txt' } })
    write({ type: 'tool_execution_end', toolCallId: 'call-1', toolName: 'read', result: { content: [{ type: 'text', text: 'example' }] }, isError: false })
    response({ disposition: 'started' })
    finish = setTimeout(() => {
      write({ type: 'message_end', message: { role: 'assistant', content: [{ type: 'text', text: 'ภาษาไทย' }], stopReason: 'stop' } })
      write({ type: 'agent_settled' })
    }, 5_000)
    continue
  }
  if (type === 'abort') {
    clearTimeout(finish)
    write({ type: 'agent_settled' })
    response()
    continue
  }
  if (type === 'switch_session') {
    response({ cancelled: false, sessionPath })
    continue
  }
  response({ models: [], messages: [] })
}
