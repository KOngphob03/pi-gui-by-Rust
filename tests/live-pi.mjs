import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { mkdtemp, mkdir, readFile, rm, writeFile } from 'node:fs/promises'
import { createServer } from 'node:http'
import { tmpdir } from 'node:os'
import { basename, dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { createInterface } from 'node:readline'
import assert from 'node:assert/strict'

const cli = process.env.PI_SMOKE_CLI
if (!cli) throw new Error('Set PI_SMOKE_CLI to the installed Pi JavaScript entry point.')

const root = await mkdtemp(join(tmpdir(), 'pi-gui-test-'))
const agent = join(root, 'agent')
const workspace = join(root, 'ทดสอบ project')
await mkdir(agent)
await mkdir(workspace)
const server = createServer(async (req, res) => {
  try {
    const body = JSON.parse((await Array.fromAsync(req)).map((chunk) => chunk.toString()).join(''))
    const last = body.messages.at(-1)
    const prompt = typeof last?.content === 'string' ? last.content : last?.content?.[0]?.text
    res.writeHead(200, { 'content-type': 'text/event-stream' })
    const chunk = (delta, finish_reason = null) => res.write('data: ' + JSON.stringify({
      id: 'gui-test', created: 1, model: 'gui-test', object: 'chat.completion.chunk',
      choices: [{ index: 0, delta, finish_reason }],
    }) + '\n\n')
    chunk({ role: 'assistant' })
    if (last?.role === 'user' && (prompt === 'write approved' || prompt === 'write denied')) {
      const path = prompt.endsWith('approved') ? 'approved.txt' : 'denied.txt'
      chunk({ tool_calls: [{ index: 0, id: 'call_gui_test', type: 'function', function: {
        name: 'write', arguments: JSON.stringify({ path, content: 'GUI smoke test\n' }),
      } }] })
      chunk({}, 'tool_calls')
    } else {
      chunk({ content: 'สวัสดี ' })
      if (prompt === 'cancel this') await new Promise((resolve) => setTimeout(resolve, 2200))
      chunk({ content: 'from Pi.' })
      chunk({}, 'stop')
    }
    res.end('data: [DONE]\n\n')
  } catch {
    res.destroy()
  }
})
server.listen(0, '127.0.0.1')
await once(server, 'listening')

let child
try {
  await writeFile(join(agent, 'models.json'), JSON.stringify({ providers: { 'gui-test': {
    baseUrl: 'http://127.0.0.1:' + server.address().port + '/v1',
    api: 'openai-completions', apiKey: 'test-only', models: [{ id: 'gui-test' }],
  } } }))
  await writeFile(join(agent, 'settings.json'), JSON.stringify({
    defaultProvider: 'gui-test', defaultModel: 'gui-test', defaultThinkingLevel: 'off',
  }))
  child = spawn(process.execPath, [cli, '--mode', 'rpc', '--no-extensions', '--no-approve', '--no-mcp',
    '--offline', '--no-skills', '--no-prompt-templates', '--tools', 'read,grep,find,ls,write,edit,bash',
    '-e', fileURLToPath(new URL('../src-tauri/resources/approval.mjs', import.meta.url)),
    '--agent-dir', agent, '--provider', 'gui-test', '--model', 'gui-test',
  ], { cwd: workspace, stdio: ['pipe', 'pipe', 'ignore'], windowsHide: true })

  const records = []
  const readers = new Set()
  createInterface({ input: child.stdout }).on('line', (line) => {
    try { records.push(JSON.parse(line)) } catch { return }
    for (const check of readers) check()
  })
  const wait = (predicate, start = 0) => new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      readers.delete(check)
      reject(new Error('Pi did not emit the expected smoke-test response.'))
    }, 12_000)
    function check() {
      const found = records.slice(start).find(predicate)
      if (found) {
        clearTimeout(timer)
        readers.delete(check)
        resolve(found)
      }
    }
    readers.add(check)
    check()
  })
  let sequence = 0
  const send = (record) => child.stdin.write(JSON.stringify(record) + '\n')
  async function request(type, extras = {}) {
    const id = 'gui-smoke-' + ++sequence
    send({ id, type, ...extras })
    const reply = await wait((record) => record.type === 'response' && record.id === id)
    assert.equal(reply.success, true, 'Unsuccessful Pi command: ' + type)
    return reply.data
  }

  const commands = await request('get_commands')
  assert(commands.commands.some(({ name, source }) => name === 'gui-approval-ready' && source === 'extension'))
  const models = await request('get_available_models')
  assert(models.models.some(({ id }) => id === 'gui-test'))
  await request('set_model', { provider: 'gui-test', modelId: 'gui-test' })
  let start = records.length
  await request('prompt', { message: 'stream Thai text' })
  await wait((record) => record.type === 'agent_settled', start)
  assert(records.slice(start).some((record) => record.assistantMessageEvent?.delta?.includes('สวัสดี')))

  for (const confirmed of [false, true]) {
    start = records.length
    await request('prompt', { message: confirmed ? 'write approved' : 'write denied' })
    const approval = await wait((record) => record.type === 'extension_ui_request' && record.method === 'confirm', start)
    assert.equal(approval.title, 'Allow Pi to write?')
    send({ id: approval.id, type: 'extension_ui_response', confirmed })
    const tool = await wait((record) => record.type === 'tool_execution_end', start)
    assert.equal(tool.isError, !confirmed)
    await wait((record) => record.type === 'agent_settled', start)
  }
  assert.equal(await readFile(join(workspace, 'approved.txt'), 'utf8'), 'GUI smoke test\n')
  await assert.rejects(readFile(join(workspace, 'denied.txt')), { code: 'ENOENT' })

  start = records.length
  await request('prompt', { message: 'cancel this' })
  await wait((record) => record.type === 'agent_start', start)
  await request('abort')
  await wait((record) => record.type === 'agent_settled', start)
  const { sessionFile } = await request('get_state')
  assert(sessionFile)
  await request('new_session')
  assert.equal((await request('switch_session', { sessionPath: sessionFile })).cancelled, false)
  assert((await request('get_messages')).messages.length > 0)
  console.log('Live Pi smoke passed: model, Thai streaming, tool allow/deny, abort, and session resume.')
} finally {
  if (child && child.exitCode === null) {
    const exit = once(child, 'exit')
    child.stdin.end()
    const timeout = setTimeout(() => child.kill(), 2500)
    await exit
    clearTimeout(timeout)
  }
  server.closeAllConnections()
  server.close()
  if (dirname(resolve(root)) === resolve(tmpdir()) && basename(root).startsWith('pi-gui-test-')) {
    await rm(root, { recursive: true, force: true })
  }
}
