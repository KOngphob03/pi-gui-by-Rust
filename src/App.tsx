import { ArrowDown, ArrowRight, ArrowUp, ChevronDown, CircleHelp, Folder, FolderOpen, FolderPlus,
  History, Menu, MessageSquare, PanelLeftClose, Paperclip, Plus, RefreshCw, Settings2, Square, Terminal, X } from 'lucide-react'
import { useCallback, useEffect, useRef, useState } from 'react'
import type { FormEvent, KeyboardEvent } from 'react'
import { Button } from './components/ui/button'
import { MessageCard, ToolCard } from './components/chat/Transcript'
import { failure, modelKey, pi } from './lib/pi-client'
import type { Action, Attachment, Engine, Envelope, Opened, OpenTarget, Settings, Theme, Thinking } from './lib/pi-client'
import { useChat } from './stores/chat'

const defaults: Settings = { recent: [], lastWorkspace: null, theme: 'system', writable: false }
const date = new Intl.DateTimeFormat(undefined, { month: 'short', day: 'numeric' })
type Entry = 'settings' | 'create' | 'rename-session' | null

export function App() {
  const [settings, setSettings] = useState(defaults)
  const [engine, setEngine] = useState<Engine | null>(null)
  const [opened, setOpened] = useState<Opened | null>(null)
  const [working, setWorking] = useState('Checking Pi…')
  const [entry, setEntry] = useState<Entry>(null)
  const [name, setName] = useState('')
  const [collapsed, setCollapsed] = useState(false)
  const [query, setQuery] = useState('')
  const [draft, setDraft] = useState('')
  const [attachments, setAttachments] = useState<Attachment[]>([])
  const [follow, setFollow] = useState(true)
  const scroll = useRef<HTMLDivElement>(null)
  const composer = useRef<HTMLTextAreaElement>(null)
  const busy = useRef(false)
  const composing = useRef(false)
  const chat = useChat()
  const active = Boolean(opened && !chat.disconnected)
  const disabled = Boolean(working) || chat.streaming
  const model = chat.snapshot?.model

  const onEvent = useCallback((event: Envelope) => {
    const store = useChat.getState()
    store.ingest(event)
    if (event.record.type === 'agent_settled') {
      void pi.snapshot(event.generation).then((snapshot) => {
        const state = useChat.getState()
        if (!state.streaming) state.replace(event.generation, snapshot)
      }).catch((error: unknown) => useChat.getState().setError(failure(error)))
    }
  }, [])

  const open = useCallback(async (target: OpenTarget) => {
    if (busy.current || useChat.getState().streaming) return
    busy.current = true
    setWorking(target.type === 'create' ? 'Creating project…' : 'Opening project…')
    useChat.getState().setError(null)
    try {
      const result = await pi.open(target, onEvent)
      if (!result) return
      useChat.getState().start(result.generation, result.chat)
      setOpened(result)
      setSettings(result.settings)
      setEngine(result.engine)
      setEntry(null)
      setDraft('')
      setAttachments([])
      setFollow(true)
    } catch (error) {
      useChat.getState().setError(failure(error))
    } finally {
      setWorking('')
      busy.current = false
    }
  }, [onEvent])

  useEffect(() => {
    void pi.bootstrap().then((result) => {
      setSettings(result.settings)
      setEngine(result.engine)
      useChat.getState().setError(result.error)
      const path = result.settings.lastWorkspace
      if (result.engine && path) void open({ type: 'recent', path })
      else setWorking('')
    }).catch((error: unknown) => {
      useChat.getState().setError(failure(error))
      setWorking('')
    })
  }, [open])

  useEffect(() => {
    document.documentElement.dataset.theme = settings.theme
  }, [settings.theme])

  useEffect(() => {
    const element = scroll.current
    if (!element || !follow) return
    element.scrollTop = element.scrollHeight
  }, [chat.messages, chat.partial, chat.activities, follow])

  useEffect(() => {
    const shortcut = (event: globalThis.KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'o' && engine) {
        event.preventDefault()
        void open({ type: 'pick' })
      }
    }
    window.addEventListener('keydown', shortcut)
    return () => window.removeEventListener('keydown', shortcut)
  }, [engine, open])

  async function operation(label: string, run: () => Promise<void>) {
    if (busy.current) return
    busy.current = true
    setWorking(label)
    chat.setError(null)
    try { await run() } catch (error) { chat.setError(failure(error)) }
    finally { busy.current = false; setWorking('') }
  }

  async function action(value: Action, refresh = true, reset = false) {
    if (!opened) return
    await operation('Updating…', async () => {
      await pi.action(opened.generation, value)
      if (refresh) chat.replace(opened.generation, await pi.snapshot(opened.generation), reset)
    })
  }

  async function send(event?: FormEvent) {
    event?.preventDefault()
    if (!opened || disabled || !active || !model || composing.current || (!draft.trim() && !attachments.length)) return
    const message = draft
    const images = attachments
    chat.setError(null)
    chat.setStreaming(true)
    setDraft('')
    setAttachments([])
    setFollow(true)
    try {
      const answer = await pi.action(opened.generation, { type: 'prompt', message, attachments: images.map((image) => image.id) })
      await Promise.all(images.map(({ id }) => pi.action(opened.generation, { type: 'detach', id })))
      if (answer?.disposition === 'handled') {
        const updated = await pi.snapshot(opened.generation)
        chat.replace(opened.generation, updated)
      }
    } catch (error) {
      chat.setStreaming(false)
      chat.setError(failure(error))
      setDraft(message)
      setAttachments(images)
    }
  }

  async function approve(confirmed: boolean) {
    if (!opened || !chat.approval) return
    const { id } = chat.approval
    chat.clearApproval()
    try { await pi.action(opened.generation, { type: 'confirm', id, confirmed }) }
    catch (error) { chat.setError(failure(error)) }
  }

  function keyboard(event: KeyboardEvent<HTMLTextAreaElement>) {
    if (event.key !== 'Enter' || event.shiftKey || composing.current || event.nativeEvent.isComposing || event.keyCode === 229) return
    event.preventDefault()
    void send()
  }

  function nameEntry(next: Entry) {
    setName('')
    setEntry(next)
  }

  async function applySettings(theme: Theme, writable: boolean) {
    await operation('Saving…', async () => setSettings(await pi.settings(theme, writable)))
  }

  function selectEngine(automatic: boolean) {
    void operation(automatic ? 'Checking Pi…' : 'Selecting Pi…', async () => {
      const candidate = await pi.engine(automatic)
      if (candidate) setEngine(candidate)
    })
  }

  const currentName = opened
    ? settings.recent.find((row) => row.path === opened.workspace.path)?.name ?? opened.workspace.name : 'Workspace'
  const sessions = chat.snapshot?.sessions.filter((session) => session.name.toLowerCase().includes(query.toLowerCase())) ?? []

  return <div className={`app ${collapsed ? 'collapsed' : ''}`}>
    <aside className="sidebar" aria-label="Workspace navigation">
      <div className="brand"><span className="brand-icon"><Terminal /></span><strong>Pi Workspace</strong>
        <Button size="icon" variant="ghost" title="Hide sidebar" aria-label="Hide sidebar" onClick={() => setCollapsed(true)}><PanelLeftClose /></Button>
      </div>
      <Button className="sidebar-open" disabled={!engine || disabled} onClick={() => void open({ type: 'pick' })}><FolderOpen /> Open project <kbd>Ctrl O</kbd></Button>
      <nav className="side-section" aria-label="Projects">
        <div className="section-label">Projects <Button size="icon" variant="ghost" title="Create project" aria-label="Create project" disabled={!engine || disabled} onClick={() => nameEntry('create')}><Plus /></Button></div>
        {settings.recent.map((project) => <button type="button" className="side-row" data-selected={opened?.workspace.path === project.path}
          key={project.path} title={project.path} disabled={!engine || disabled} onClick={() => void open({ type: 'recent', path: project.path })}><Folder /><span>{project.name}</span></button>)}
        {!settings.recent.length && <div className="side-empty">No recent projects</div>}
      </nav>
      {opened && <section className="side-section sessions" aria-label="Sessions">
        <div className="section-label">Sessions <Button size="icon" variant="ghost" title="New session" aria-label="New session" disabled={!active || disabled} onClick={() => void action({ type: 'new_session' }, true, true)}><Plus /></Button></div>
        {(chat.snapshot?.sessions.length ?? 0) > 3 && <input className="field session-search" type="search" placeholder="Search sessions" aria-label="Search sessions" value={query} onChange={(event) => setQuery(event.target.value)} />}
        {sessions.map((session) => <button type="button" className="side-row" data-selected={chat.snapshot?.session === session.key}
          key={session.key} title={session.name} disabled={!active || disabled} onClick={() => void action({ type: 'resume', key: session.key }, true, true)}><MessageSquare />
          <span>{session.name}</span><small>{date.format(new Date(session.date * 1000))}</small></button>)}
        {!sessions.length && <div className="side-empty">{query ? 'No matching sessions' : 'No saved conversations'}</div>}
      </section>}
      <div className="sidebar-bottom"><Button variant="ghost" onClick={() => setEntry(entry === 'settings' ? null : 'settings')}><Settings2 /> Settings</Button></div>
    </aside>

    <main className="main">
      <header className="topbar">
        {collapsed && <Button variant="ghost" size="icon" aria-label="Show sidebar" onClick={() => setCollapsed(false)}><Menu /></Button>}
        <div className="title-path"><Folder /> <span title={opened?.workspace.path}>{currentName}</span></div>
        {opened && <label className="model-picker" title="Active model">
          <select aria-label="Model" value={modelKey(model ?? null)} disabled={!active || disabled}
            onChange={(event) => {
              const selected = chat.snapshot?.models.find((candidate) => modelKey(candidate) === event.target.value)
              if (selected) void action({ type: 'model', provider: selected.provider, id: selected.id })
            }}>
            <option value="" disabled>Select model</option>
            {model && !chat.snapshot?.models.some((candidate) => modelKey(candidate) === modelKey(model)) &&
              <option value={modelKey(model)}>{model.name}</option>}
            {chat.snapshot?.models.map((candidate) => <option key={modelKey(candidate)} value={modelKey(candidate)}>{candidate.name} · {candidate.provider}</option>)}
          </select><ChevronDown />
        </label>}
        <Button variant="ghost" size="icon" title="Settings" aria-label="Settings" onClick={() => setEntry(entry === 'settings' ? null : 'settings')}><Settings2 /></Button>
      </header>

      {chat.error && <div className="error-bar" role="alert"><CircleHelp /><span>{chat.error}</span>
        <Button variant="ghost" size="icon" title="Dismiss" aria-label="Dismiss error" onClick={() => chat.setError(null)}><X /></Button></div>}

      {entry === 'settings' ? <section className="settings surface">
        <div className="surface-heading"><div><h1>Settings</h1><p>Appearance, Pi installation and workspace access.</p></div>
          <Button size="icon" variant="ghost" aria-label="Close settings" onClick={() => setEntry(null)}><X /></Button></div>
        <div className="setting"><div><h2>Appearance</h2><p>Use the system theme or choose one for this app.</p></div>
          <select className="field" aria-label="Theme" value={settings.theme} disabled={Boolean(working)}
            onChange={(event) => void applySettings(event.target.value as Theme, settings.writable)}>
            <option value="system">System</option><option value="light">Light</option><option value="dark">Dark</option>
          </select></div>
        <div className="setting"><div><h2>Pi Coding Agent</h2><p>{engine ? `Version ${engine.version} · ${engine.source === 'npm' ? 'npm installation' : 'Executable'}` : 'Pi is unavailable'}</p>
          {engine?.configuration && <p className="path">{engine.configuration}</p>}</div>
          <div className="button-group"><Button disabled={disabled} onClick={() => selectEngine(true)}><RefreshCw /> Auto-detect</Button>
            <Button disabled={disabled} onClick={() => selectEngine(false)}>Select executable</Button></div></div>
        <div className="setting"><div><h2>File changes and shell tools</h2><p>When enabled, Pi asks before each write, edit or shell command. Applies when you open a project.</p></div>
          <input type="checkbox" aria-label="Allow Pi to request write and shell tools" checked={settings.writable}
            disabled={Boolean(working)} onChange={(event) => void applySettings(settings.theme, event.target.checked)} /></div>
        {opened && <div className="setting"><div><h2>Session</h2><p>Manage the current conversation in Pi.</p></div>
          <div className="button-group">
            <Button disabled={!active || disabled || !chat.snapshot?.session} onClick={() => nameEntry('rename-session')}>Rename</Button>
            <Button disabled={!active || disabled || !chat.messages.length} onClick={() => void action({ type: 'compact' })}>Compact context</Button>
          </div></div>}
        {settings.recent.length > 0 && <section className="recent-settings">
          <h2>Recent projects</h2>
          {settings.recent.map((row) => <RecentRow key={row.path} {...row} working={Boolean(working)}
            save={(next) => { void operation('Saving…', async () => setSettings(await pi.recent(row.path, next))) }} />)}
        </section>}
      </section> : !opened ? <section className="welcome surface">
        <div className="welcome-line"><span className="welcome-mark"><Terminal /></span><span>Pi Coding Agent</span></div>
        <h1>Open a project.<br />Work with Pi.</h1>
        <p>Pick a folder to start a coding session with your existing Pi installation.</p>
        <div className="button-group">
          <Button variant="primary" disabled={!engine || disabled} onClick={() => void open({ type: 'pick' })}><FolderOpen /> Open project <ArrowRight /></Button>
          <Button disabled={!engine || disabled} onClick={() => nameEntry('create')}><FolderPlus /> Create project</Button>
        </div>
        {!engine && !working && <div className="setup">
          <h2>Connect Pi</h2><p>Install Pi from pi.dev, or select an installation on this computer.</p>
          <div className="button-group"><Button onClick={() => selectEngine(true)}><RefreshCw /> Retry</Button>
            <Button onClick={() => selectEngine(false)}>Select executable</Button></div>
        </div>}
        {settings.recent.length > 0 && <section className="welcome-recent">
          <h2><History /> Recent projects</h2>
          {settings.recent.slice(0, 5).map((row) => <button key={row.path} type="button" disabled={!engine || disabled}
            onClick={() => void open({ type: 'recent', path: row.path })}><Folder /><span><strong>{row.name}</strong><small>{row.path}</small></span><ArrowRight /></button>)}
        </section>}
      </section> : <div className="chat-workspace">
        <div className="transcript" ref={scroll} onScroll={() => {
          const element = scroll.current
          if (element) setFollow(element.scrollHeight - element.scrollTop - element.clientHeight < 60)
        }}>
          <div className="conversation">
            {!chat.messages.length && !chat.partial.length && <div className="empty-chat">
              <span className="welcome-mark"><MessageSquare /></span>
              <h1>New conversation</h1><p>{active ? 'Ask Pi about this project or describe the change you want to make.' : 'Reconnect the project to continue.'}</p>
              {!active && <Button onClick={() => void open({ type: 'recent', path: opened.workspace.path })}><RefreshCw /> Reconnect</Button>}
            </div>}
            {chat.messages.map((message, index) => <MessageCard key={index} message={message} />)}
            {chat.partial.length > 0 && <MessageCard partial message={{ role: 'assistant', content: chat.partial, stopReason: null }} />}
            {chat.activities.length > 0 && <section className="activity" aria-label="Tool activity">
              <h2>Tool activity</h2>{chat.activities.map((tool) => <ToolCard key={tool.id} tool={tool} />)}
            </section>}
            {chat.streaming && <p className="stream-status" role="status"><span className="pulse" /> Pi is working…</p>}
          </div>
        </div>
        <div className="composer-wrap">
          {!follow && <Button className="jump" size="small" onClick={() => setFollow(true)}><ArrowDown /> Latest</Button>}
          {chat.approval && <section className="approval" aria-label="Pi tool approval">
            <strong>{chat.approval.title || 'Approve Pi tool use?'}</strong>{chat.approval.message && <pre>{chat.approval.message}</pre>}
            <div className="button-group"><Button onClick={() => void approve(false)}>Deny</Button>
              <Button variant="primary" onClick={() => void approve(true)}>Allow once</Button></div>
          </section>}
          <form className="composer" onSubmit={(event) => void send(event)}>
            <textarea ref={composer} aria-label="Prompt" placeholder={model ? 'Ask Pi…' : 'Select a configured model to send a prompt'} value={draft} rows={3}
              onChange={(event) => setDraft(event.target.value)} onKeyDown={keyboard}
              onCompositionStart={() => { composing.current = true }} onCompositionEnd={() => { composing.current = false }} />
            {attachments.length > 0 && <div className="attachments">{attachments.map((item) =>
              <span key={item.id}>{item.name}<Button size="icon" variant="ghost" aria-label={`Remove ${item.name}`} disabled={disabled}
                onClick={() => void operation('Updating…', async () => {
                  await pi.action(opened.generation, { type: 'detach', id: item.id })
                  setAttachments((old) => old.filter(({ id }) => id !== item.id))
                })}><X /></Button></span>)}</div>}
            <div className="composer-tools">
              <Button variant="ghost" size="icon" aria-label="Attach image" title="Attach image"
                disabled={!active || disabled || !model?.input.includes('image') || attachments.length >= 2}
                onClick={() => void operation('Selecting image…', async () => {
                  const image = await pi.attach(opened.generation)
                  if (image) setAttachments((old) => [...old, image])
                })}><Paperclip /></Button>
              {!!chat.snapshot?.levels.length && <select aria-label="Thinking level" className="thinking-picker" value={chat.snapshot.thinking ?? 'off'} disabled={!active || disabled}
                onChange={(event) => void action({ type: 'thinking', level: event.target.value as Thinking })}>
                {chat.snapshot.levels.map((level) => <option value={level} key={level}>Thinking · {level}</option>)}
              </select>}
              <span className="composer-hint">Shift + Enter for a new line</span>
              {chat.streaming ? <Button size="small" onClick={() => void action({ type: 'abort' }, false)}><Square /> Stop</Button>
                : <Button type="submit" size="small" variant="primary" disabled={!active || disabled || !model || (!draft.trim() && !attachments.length)}><ArrowUp /> Send</Button>}
            </div>
          </form>
        </div>
      </div>}

      <footer className="statusbar">
        <span><i className={`status-dot ${engine && !chat.disconnected ? 'ready' : ''}`} />
          {working || (chat.disconnected ? 'Disconnected' : engine ? `Pi ${engine.version}` : 'Pi unavailable')}</span>
        <span className="status-right">
          {opened && <span>{opened.writable ? 'Approval required' : 'Read-only tools'}</span>}
          {chat.snapshot?.contextPercent != null && <span title={`Context usage · ${chat.snapshot.totalTokens ?? 0} tokens`}>{Math.round(chat.snapshot.contextPercent)}% context</span>}
          {chat.snapshot?.cost != null && chat.snapshot.cost > 0 && <span title="Estimated session cost">${chat.snapshot.cost.toFixed(4)}</span>}
        </span>
      </footer>
    </main>

    {(entry === 'create' || entry === 'rename-session') && <div className="overlay" onKeyDown={(event) => { if (event.key === 'Escape') setEntry(null) }}>
      <form className="name-dialog" aria-label={entry === 'create' ? 'Create project' : 'Rename session'} role="dialog" aria-modal="true"
        onSubmit={(event) => {
          event.preventDefault()
          if (entry === 'create') void open({ type: 'create', name })
          else { void action({ type: 'rename_session', name }); setEntry(null) }
        }}>
        <h2>{entry === 'create' ? 'Create a project' : 'Rename session'}</h2>
        <label>Name <input autoFocus className="field" value={name} maxLength={100} onChange={(event) => setName(event.target.value)} /></label>
        <div className="button-group"><Button onClick={() => setEntry(null)}>Cancel</Button>
          <Button variant="primary" type="submit" disabled={!name.trim() || disabled}>{entry === 'create' ? 'Choose location' : 'Save'}</Button></div>
      </form>
    </div>}
  </div>
}

function RecentRow({ name, path, working, save }: { name: string; path: string; working: boolean; save: (name: string | null) => void }) {
  const [value, setValue] = useState(name)
  return <form className="recent-setting" onSubmit={(event) => { event.preventDefault(); save(value) }}>
    <label><input className="field" value={value} maxLength={100} aria-label={`Display name for ${name}`} onChange={(event) => setValue(event.target.value)} />
      <small className="path">{path}</small></label>
    <Button type="submit" disabled={working || !value.trim() || name === value}>Save</Button>
    <Button variant="ghost" disabled={working} onClick={() => save(null)} aria-label={`Remove ${name} from recent projects`}>Remove</Button>
  </form>
}
