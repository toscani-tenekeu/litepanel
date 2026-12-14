import { createEffect, createSignal, on, onCleanup, onMount, Show } from 'solid-js'
import { EditorView, keymap, lineNumbers, highlightActiveLine, highlightActiveLineGutter, drawSelection, highlightSpecialChars } from '@codemirror/view'
import { EditorState, Compartment, type Extension } from '@codemirror/state'
import { defaultKeymap, history, historyKeymap, indentWithTab } from '@codemirror/commands'
import { searchKeymap, highlightSelectionMatches } from '@codemirror/search'
import { closeBrackets, closeBracketsKeymap } from '@codemirror/autocomplete'
import { bracketMatching, foldGutter, indentOnInput, syntaxHighlighting, HighlightStyle, StreamLanguage } from '@codemirror/language'
import { tags as t } from '@lezer/highlight'
import { isDark } from '../../theme'
import { t as tr } from '../../i18n'

async function language(name: string): Promise<Extension> {
  const e = ext(name)
  const n = name.toLowerCase()
  if (['js', 'mjs', 'cjs', 'jsx'].includes(e)) return (await import('@codemirror/lang-javascript')).javascript({ jsx: e === 'jsx' })
  if (['ts', 'tsx'].includes(e)) return (await import('@codemirror/lang-javascript')).javascript({ typescript: true, jsx: e === 'tsx' })
  if (e === 'vue' || e === 'html' || e === 'htm' || e === 'twig') return (await import('@codemirror/lang-html')).html()
  if (e === 'php') return (await import('@codemirror/lang-php')).php()
  if (e === 'py') return (await import('@codemirror/lang-python')).python()
  if (['css', 'scss', 'less'].includes(e)) return (await import('@codemirror/lang-css')).css()
  if (e === 'json') return (await import('@codemirror/lang-json')).json()
  if (['md', 'markdown'].includes(e)) return (await import('@codemirror/lang-markdown')).markdown()
  if (e === 'sql') return (await import('@codemirror/lang-sql')).sql()
  if (['xml', 'svg'].includes(e)) return (await import('@codemirror/lang-xml')).xml()
  if (['yml', 'yaml'].includes(e)) return (await import('@codemirror/lang-yaml')).yaml()
  if (e === 'rs') return (await import('@codemirror/lang-rust')).rust()
  if (e === 'go') return (await import('@codemirror/lang-go')).go()
  if (['java', 'kt'].includes(e)) return (await import('@codemirror/lang-java')).java()
  if (['c', 'h', 'cc', 'cpp', 'hpp', 'cs'].includes(e)) return (await import('@codemirror/lang-cpp')).cpp()
  if (['sh', 'bash', 'zsh', 'env'].includes(e) || n === '.bashrc' || n === '.profile') return StreamLanguage.define((await import('@codemirror/legacy-modes/mode/shell')).shell)
  if (['ini', 'conf', 'cfg', 'toml'].includes(e) || n === '.htaccess') return StreamLanguage.define((await import('@codemirror/legacy-modes/mode/properties')).properties)
  if (e === 'rb') return StreamLanguage.define((await import('@codemirror/legacy-modes/mode/ruby')).ruby)
  if (e === 'lua') return StreamLanguage.define((await import('@codemirror/legacy-modes/mode/lua')).lua)
  if (n === 'dockerfile') return StreamLanguage.define((await import('@codemirror/legacy-modes/mode/dockerfile')).dockerFile)
  if (n === 'nginx.conf' || e === 'nginx') return StreamLanguage.define((await import('@codemirror/legacy-modes/mode/nginx')).nginx)
  return []
}

// Colours from the panel's palette, light and dark.
const highlight = (dark: boolean) =>
  HighlightStyle.define([
    { tag: [t.keyword, t.controlKeyword, t.moduleKeyword, t.operatorKeyword], color: dark ? '#78a9ff' : '#0f62fe', fontWeight: '600' },
    { tag: [t.string, t.special(t.string), t.regexp], color: dark ? '#42be65' : '#198038' },
    { tag: [t.number, t.bool, t.null, t.atom], color: dark ? '#ff7eb6' : '#d02670' },
    { tag: [t.comment, t.lineComment, t.blockComment], color: dark ? '#8d8d8d' : '#6f6f6f', fontStyle: 'italic' },
    { tag: [t.function(t.variableName), t.function(t.propertyName)], color: dark ? '#be95ff' : '#8a3ffc' },
    { tag: [t.typeName, t.className, t.tagName], color: dark ? '#3ddbd9' : '#007d79' },
    { tag: [t.attributeName, t.propertyName], color: dark ? '#ffb784' : '#b45309' },
    { tag: [t.heading], color: dark ? '#78a9ff' : '#0043ce', fontWeight: '700' },
    { tag: [t.link, t.url], color: dark ? '#78a9ff' : '#0f62fe', textDecoration: 'underline' },
    { tag: [t.meta, t.processingInstruction], color: dark ? '#a8a8a8' : '#525252' },
  ])
const look = (dark: boolean) => [
  EditorView.theme(
    {
      '&': { height: '100%', fontSize: 'var(--fs-sm)', backgroundColor: 'var(--bg)', color: 'var(--text)' },
      '.cm-content': { fontFamily: "'Martian Mono', ui-monospace, Menlo, Consolas, monospace", caretColor: 'var(--brand)' },
      '.cm-gutters': { backgroundColor: 'var(--layer)', color: 'var(--muted)', border: 'none' },
      '.cm-activeLine': { backgroundColor: `color-mix(in srgb, var(${dark ? '--text' : '--brand'}) 4%, transparent)` },
      '.cm-activeLineGutter': { backgroundColor: 'transparent', color: 'var(--text)' },
      '&.cm-focused .cm-selectionBackground, .cm-selectionBackground': { backgroundColor: `color-mix(in srgb, var(--brand) ${dark ? 33 : 20}%, transparent)` },
      '.cm-panels': { backgroundColor: 'var(--layer)', color: 'var(--text)' },
      '.cm-searchMatch': { backgroundColor: 'color-mix(in srgb, var(--warn-fill) 33%, transparent)' },
    },
    { dark },
  ),
  syntaxHighlighting(highlight(dark)),
]

// Markdown: a small, safe renderer (text is escaped first; no raw HTML).
function md(src: string) {
  const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
  const inline = (s: string) =>
    esc(s)
      .replace(/`([^`]+)`/g, '<code>$1</code>')
      .replace(/\*\*([^*]+)\*\*/g, '<b>$1</b>')
      .replace(/\*([^*]+)\*/g, '<i>$1</i>')
      .replace(/\[([^\]]+)\]\((https?:[^)\s]+)\)/g, '<a href="$2" target="_blank" rel="noopener">$1</a>')
  let out = ''
  let code = false
  let list = false
  for (const line of src.split('\n')) {
    if (line.startsWith('```')) {
      out += code ? '</pre>' : '<pre>'
      code = !code
      continue
    }
    if (code) {
      out += esc(line) + '\n'
      continue
    }
    const h = line.match(/^(#{1,6})\s+(.*)/)
    const li = line.match(/^\s*[-*]\s+(.*)/)
    if (list && !li) {
      out += '</ul>'
      list = false
    }
    if (h) out += `<h${h[1].length}>${inline(h[2])}</h${h[1].length}>`
    else if (li) {
      if (!list) out += '<ul>'
      list = true
      out += `<li>${inline(li[1])}</li>`
    } else if (line.trim()) out += `<p>${inline(line)}</p>`
  }
  return out + (list ? '</ul>' : '') + (code ? '</pre>' : '')
}
const ext = (name: string) => name.toLowerCase().split('.').pop() || ''

// Code editor (Code editor addon): highlighting, search (Ctrl+F), Ctrl+S to save, and a
// preview for Markdown and HTML (HTML runs in a sandboxed frame, never in the panel).
// The text is read once at the start; changes go out through onChange.
export default function CodeEditor(props: { name: string; value: string; onChange: (v: string) => void; onSave: () => void }) {
  let el!: HTMLDivElement
  let view: EditorView | null = null
  const theme = new Compartment()
  const [preview, setPreview] = createSignal(false)
  const isMd = () => ['md', 'markdown'].includes(ext(props.name))
  const canPreview = () => isMd() || ['html', 'htm'].includes(ext(props.name))

  onMount(async () => {
    const lang = await language(props.name)
    view = new EditorView({
      parent: el,
      state: EditorState.create({
        doc: props.value,
        extensions: [
          // Long lines wrap: minified or one-line files stay readable.
          EditorView.lineWrapping,
          lineNumbers(),
          highlightActiveLineGutter(),
          highlightSpecialChars(),
          history(),
          foldGutter(),
          drawSelection(),
          indentOnInput(),
          bracketMatching(),
          closeBrackets(),
          highlightActiveLine(),
          highlightSelectionMatches(),
          keymap.of([
            { key: 'Mod-s', preventDefault: true, run: () => (props.onSave(), true) },
            ...closeBracketsKeymap,
            ...defaultKeymap,
            ...searchKeymap,
            ...historyKeymap,
            indentWithTab,
          ]),
          lang,
          theme.of(look(isDark())),
          EditorView.updateListener.of((u) => u.docChanged && props.onChange(u.state.doc.toString())),
        ],
      }),
    })
    view.focus()
  })
  createEffect(on(isDark, (d) => view?.dispatch({ effects: theme.reconfigure(look(d)) }), { defer: true }))
  onCleanup(() => view?.destroy())

  return (
    <div class="code-wrap">
      <Show when={canPreview()}>
        <div class="code-tabs">
          <button classList={{ on: !preview() }} onClick={() => setPreview(false)}>{tr('Code')}</button>
          <button classList={{ on: preview() }} onClick={() => setPreview(true)}>{tr('Preview')}</button>
        </div>
      </Show>
      <div ref={el} class="code-editor" style={{ display: preview() ? 'none' : undefined }} />
      <Show when={preview()}>
        <Show when={isMd()} fallback={<iframe class="html-preview" sandbox="" srcdoc={props.value} title={tr('Preview')} />}>
          {/* Escaped first by md(); no raw HTML gets through. */}
          <div class="md-preview" innerHTML={md(props.value)} />
        </Show>
      </Show>
    </div>
  )
}
