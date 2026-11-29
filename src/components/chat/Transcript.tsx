import { Check, Copy, Terminal, Wrench } from 'lucide-react'
import { useState } from 'react'
import Markdown from 'react-markdown'
import remarkGfm from 'remark-gfm'
import hljs from 'highlight.js/lib/common'
import type { Block, Message } from '../../lib/pi-client'
import type { Tool } from '../../stores/chat'
import { Button } from '../ui/button'

function CopyButton({ text, title }: { text: string; title: string }) {
  const [status, setStatus] = useState<'ready' | 'copied' | 'failed'>('ready')
  return <Button variant="ghost" size="small" aria-label={title} title={title} onClick={async () => {
    try { await navigator.clipboard.writeText(text); setStatus('copied') }
    catch { setStatus('failed') }
  }}>{status === 'copied' ? <Check /> : <Copy />}
  {status === 'copied' ? 'Copied' : status === 'failed' ? 'Copy failed' : title}</Button>
}

function Code({ source, language }: { source: string; language: string }) {
  const highlighted = source.length <= 32_000 && language && hljs.getLanguage(language)
    ? hljs.highlight(source, { language, ignoreIllegals: true }).value : null
  return <figure className="code-block">
    <figcaption><span>{language || 'Code'}</span><CopyButton text={source} title="Copy code" /></figcaption>
    <pre>{highlighted === null ? <code>{source}</code>
      : <code dangerouslySetInnerHTML={{ __html: highlighted }} />}</pre>
  </figure>
}

function Formatted({ text }: { text: string }) {
  return <Markdown skipHtml remarkPlugins={[remarkGfm]} components={{
    a: ({ children }) => <span className="inactive-link">{children}</span>,
    img: ({ alt }) => alt ? <span>{alt}</span> : null,
    pre: ({ children }) => <>{children}</>,
    code: ({ children, className }) => {
      const value = String(children ?? '')
      return value.endsWith('\n') || className?.startsWith('language-')
        ? <Code source={value.replace(/\n$/, '')} language={className?.slice(9) ?? ''} />
        : <code className="inline-code">{value}</code>
    },
  }}>{text}</Markdown>
}

export function MessageCard({ message, partial = false }: { message: Message; partial?: boolean }) {
  if (message.role === 'other') return null
  const blocks: Block[] = typeof message.content === 'string' ? [{ type: 'text', text: message.content }] : message.content
  const text = blocks.flatMap((block) => block.type === 'text' ? [block.text] : []).join('\n')
  if (!blocks.some((block) => block.type === 'text' || block.type === 'thinking')) return null
  return <article className={`message message-${message.role}`}>
    <header><strong>{message.role === 'user' ? 'You' : 'Pi'}</strong>{!partial && text && <CopyButton text={text} title="Copy message" />}</header>
    {blocks.map((block, index) => block.type === 'thinking'
      ? <details className="thinking" key={index}><summary>Thinking</summary><pre>{block.thinking}</pre></details>
      : block.type === 'text' ? <div className="markdown" key={index}>
        {partial || message.role === 'user' ? <p className="plain">{block.text}</p> : <Formatted text={block.text} />}
      </div> : null)}
  </article>
}

export function ToolCard({ tool }: { tool: Tool }) {
  return <details className="tool-card">
    <summary>{tool.name === 'bash' ? <Terminal /> : <Wrench />} <strong>{tool.name}</strong>
      <span className="tool-subject">{tool.subject}</span>
      <span className={`tool-state ${tool.status}`}>{tool.status === 'error' ? 'Stopped' : tool.status === 'done' ? 'Finished' : 'Running'}</span>
    </summary>
    {tool.subject && <pre>{tool.subject}</pre>}
    {tool.output && <pre>{tool.output}</pre>}
  </details>
}
