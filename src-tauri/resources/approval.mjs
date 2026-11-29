import { realpathSync } from 'node:fs'

const writeTools = new Set(['write', 'edit', 'bash'])

function sensitivePath(path) {
  const match = (name) => /(?:^|[\\/])(?:auth\.json|\.env(?:\.[^\\/]*)?|\.ssh|\.aws|\.gnupg|\.npmrc)(?:$|[\\/])/i.test(name)
  if (match(path)) return true
  try { return Boolean(path) && match(realpathSync(path)) } catch { return false }
}

export default function approval(pi) {
  pi.registerCommand('gui-approval-ready', {
    description: 'Pi GUI tool approval hook is loaded',
    handler: async () => {},
  })

  pi.on('tool_call', async (event, ctx) => {
    const path = typeof event.input.path === 'string' ? event.input.path : ''
    if (sensitivePath(path)) {
      return { block: true, reason: 'Pi GUI blocks direct access to credential paths.' }
    }
    if (!writeTools.has(event.toolName)) return

    const subject = event.toolName === 'bash' ? event.input.command : path
    if (typeof subject !== 'string' || !subject || subject.length > 6000 ||
      /[\u202a-\u202e\u2066-\u2069]/u.test(subject)) {
      return { block: true, reason: 'Pi GUI could not show this request for approval.' }
    }
    const approved = ctx.hasUI && await ctx.ui.confirm(
      'Allow Pi to ' + event.toolName + '?',
      subject,
      { timeout: 60_000, signal: ctx.signal },
    )
    if (!approved) return { block: true, reason: 'The user did not approve this action.' }
  })
}
