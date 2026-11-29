import { createEngine, PayjarError } from './generated/payjar-sdk/browser.js'

type RunRequest = { entry: string; files: Record<string, string>; input: string }

self.onmessage = async ({ data }: MessageEvent<RunRequest>) => {
  let engine: Awaited<ReturnType<typeof createEngine>> | undefined
  try {
    engine = await createEngine({ input: data.input })
    self.postMessage({ started: true })
    const result = engine.runWorkspace(data.entry, data.files)
    self.postMessage({ ok: true, stdout: result.stdout, stderr: result.stderr })
  } catch (error) {
    if (error instanceof PayjarError) {
      if (error.kind === 'exit_requested' && error.exitCode === 0) {
        self.postMessage({ ok: true, ...error.output })
      } else {
        self.postMessage({ ok: false, ...error.output, message: error.message, kind: error.kind })
      }
    } else {
      self.postMessage({ ok: false, message: error instanceof Error ? error.message : String(error) })
    }
  } finally {
    engine?.dispose()
  }
}
