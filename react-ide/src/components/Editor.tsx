import React, { useEffect, useRef, useState } from 'react'
import MonacoEditor from '@monaco-editor/react'
import { PayjarTokens, PayjarConfig } from '../syntax'

type EditorProps = {
  code: string
  fileName: string
  workspaceFiles: Record<string, string>
  onChange: (value: string) => void
  notice: (message: string) => void
}

export default function CodeEditor({ code, fileName, workspaceFiles, onChange, notice }: EditorProps) {
  const editorRef = useRef<any>(null)
  const [output, setOutput] = useState<string[]>([])
  const [activePanel, setActivePanel] = useState<'terminal' | 'problems'>('terminal')
  const [running, setRunning] = useState(false)
  const [input, setInput] = useState('')
  const workerRef = useRef<Worker | null>(null)
  const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null)
  const runRef = useRef<() => void>(() => {})
  const [lineInfo, setLineInfo] = useState({ line: 1, column: 1 })

  function handleBeforeMount(monaco: any) {
    monaco.languages.register({ id: 'Payjar' })
    monaco.languages.setMonarchTokensProvider('Payjar', PayjarTokens)
    monaco.languages.setLanguageConfiguration('Payjar', PayjarConfig)
    monaco.editor.defineTheme('payjar-dark', {
      base: 'vs-dark',
      inherit: true,
      rules: [
        { token: 'keyword', foreground: 'C4B5FD' },
        { token: 'string', foreground: 'A7F3D0' },
        { token: 'number', foreground: 'FBBF24' },
        { token: 'comment', foreground: '718096', fontStyle: 'italic' },
      ],
      colors: {
        'editor.background': '#11131b',
        'editorLineNumber.foreground': '#51576a',
        'editorLineNumber.activeForeground': '#a5b4fc',
        'editorCursor.foreground': '#a5b4fc',
        'editor.selectionBackground': '#353957',
        'editor.lineHighlightBackground': '#191c27',
      },
    })
  }

  function handleEditorDidMount(editor: any) {
    editorRef.current = editor
    editor.onDidChangeCursorPosition((event: any) => {
      setLineInfo({ line: event.position.lineNumber, column: event.position.column })
    })
    editor.addCommand(2048 | 3, () => runRef.current())
  }

  function releaseWorker() {
    workerRef.current?.terminate()
    workerRef.current = null
    if (timerRef.current !== null) clearTimeout(timerRef.current)
    timerRef.current = null
  }

  function stopCode() {
    if (!workerRef.current) return
    releaseWorker()
    setRunning(false)
    setOutput(['Execution stopped.'])
    notice('Execution stopped')
  }

  function runCode() {
    if (workerRef.current) return
    setRunning(true)
    setActivePanel('terminal')
    setOutput([])
    notice('Running ' + fileName + ' with Rust WASM…')
    function finish(lines: string[], failed: boolean) {
      releaseWorker()
      setRunning(false)
      setOutput(lines.length ? lines : ['Program finished with no output.'])
      notice(failed ? 'Execution failed' : 'Finished running ' + fileName)
    }
    function lines(text: string): string[] {
      return text ? text.replace(/\n$/, '').split('\n') : []
    }
    try {
      const worker = new Worker(new URL('../runtime.worker.ts', import.meta.url), { type: 'module' })
      workerRef.current = worker
      worker.onmessage = ({ data }) => {
        if (workerRef.current !== worker) return
        if (data.started === true) {
          notice('Executing ' + fileName + ' with Rust WASM…')
          return
        }
        const stdout = lines(data.stdout ?? '')
        const stderr = lines(data.stderr ?? '')
        if (data.ok) {
          finish([...stdout, ...stderr], false)
        } else {
          const message = String(data.message ?? 'Unknown runtime error')
          finish([...stdout, ...stderr, 'Execution failed', message], true)
        }
      }
      worker.onerror = event => {
        if (workerRef.current !== worker) return
        finish(['Execution failed', event.message || 'Rust WASM worker could not start'], true)
      }
      worker.onmessageerror = () => {
        if (workerRef.current !== worker) return
        finish(['Execution failed', 'Invalid message from WASM worker'], true)
      }
      // This bounds wall-clock time, not memory or CPU usage inside a run.
      timerRef.current = setTimeout(() => {
        if (workerRef.current !== worker) return
        finish(['Execution failed', 'Execution exceeded the 20-second limit.'], true)
      }, 20000)
      worker.postMessage({ entry: fileName, files: { ...workspaceFiles, [fileName]: code }, input })
    } catch (error) {
      finish(['Execution failed', error instanceof Error ? error.message : String(error)], true)
    }
  }

  runRef.current = runCode
  useEffect(() => {
    const onRun = () => runRef.current()
    window.addEventListener('payjar:run', onRun)
    return () => {
      window.removeEventListener('payjar:run', onRun)
      releaseWorker()
    }
  }, [])

  function clearOutput() {
    setOutput([])
    notice('Output cleared')
  }

  return (
    <div className="ide-workbench">
      <div className="editor-toolbar">
        <div className="editor-toolbar-left">
          <span className="language-dot" />
          <span className="language-label">Payjar</span>
          <span className="toolbar-divider">/</span>
          <span className="toolbar-file">{fileName}</span>
        </div>
        <div className="editor-toolbar-right">
          <span className="shortcut-hint">Ctrl + Enter</span>
          <button className="primary-button run-button" onClick={runCode} disabled={running}>
            <span>{running ? '◌' : '▶'}</span>{running ? 'Running…' : 'Run Code'}
          </button>
          {running && <button className="secondary-button" onClick={stopCode}>Stop</button>}
        </div>
      </div>

      <div className="monaco-wrap">
        <MonacoEditor
          height="100%"
          language="Payjar"
          theme="payjar-dark"
          value={code}
          beforeMount={handleBeforeMount}
          onMount={handleEditorDidMount}
          onChange={value => onChange(value ?? '')}
          options={{
            automaticLayout: true,
            minimap: { enabled: false },
            fontSize: 14,
            fontFamily: "'JetBrains Mono', 'Cascadia Code', Consolas, monospace",
            lineHeight: 24,
            padding: { top: 18, bottom: 16 },
            scrollBeyondLastLine: false,
            roundedSelection: true,
            renderLineHighlight: 'all',
            cursorBlinking: 'smooth',
            smoothScrolling: true,
            tabSize: 2,
            wordWrap: 'on',
            suggestOnTriggerCharacters: true,
            quickSuggestions: true,
            glyphMargin: false,
            folding: true,
          }}
        />
      </div>

      <section className="bottom-panel">
        <div className="panel-heading">
          <div className="panel-tabs">
            <button className={activePanel === 'terminal' ? 'panel-tab active' : 'panel-tab'} onClick={() => setActivePanel('terminal')}>TERMINAL <span className="panel-count">{output.length}</span></button>
            <button className={activePanel === 'problems' ? 'panel-tab active' : 'panel-tab'} onClick={() => setActivePanel('problems')}>PROBLEMS</button>
          </div>
          <div className="panel-actions">
            <span className="terminal-context">Rust WASM Runtime</span>
            <button className="icon-button" title="Clear output" aria-label="Clear output" onClick={clearOutput}>⌫</button>
          </div>
        </div>
        <label className="program-input"><span>Program input (one value per line)</span><textarea aria-label="Program input" rows={2} value={input} onChange={event => setInput(event.target.value)} placeholder="Optional input for readln / readi / readf" /></label>
        {activePanel === 'terminal' ? (
          <div className="terminal-output" role="log" aria-live="polite">
            {output.length === 0 ? (
              <div className="terminal-empty"><span className="terminal-prompt">›</span><span>Output from your program will appear here. Press <kbd>Run Code</kbd> to execute.</span></div>
            ) : output.map((line, index) => (
              <div key={index} className={'output-line ' + (line === 'Execution failed' ? 'output-error' : '')}>
                <span className="output-gutter">{String(index + 1).padStart(2, '0')}</span><span>{line}</span>
              </div>
            ))}
          </div>
        ) : (
          <div className="problems-empty"><span className="success-mark">✓</span>{output.some(line => line === 'Execution failed') ? 'Execution reported an error. Check the Terminal tab.' : 'No problems reported by the last run.'}</div>
        )}
      </section>
      <div className="editor-status"><span>Ln {lineInfo.line}, Col {lineInfo.column}</span><span>Spaces: 2</span><span>UTF-8</span><span className="status-success"><span className="connection-dot" /> Ready</span></div>
    </div>
  )
}
