export type ErrorKind =
  | 'lex' | 'parse' | 'runtime' | 'unsupported'
  | 'exit_requested' | 'io' | 'internal';

export interface EngineOptions {
  debug?: boolean;
  input?: string;
}

export interface ExecutionResult {
  readonly stdout: string;
  readonly stderr: string;
}

export class PayjarError extends Error {
  constructor(kind: ErrorKind, message: string, output: ExecutionResult, exitCode?: number | null);
  readonly kind: ErrorKind;
  readonly output: ExecutionResult;
  readonly exitCode: number | null;
}

export type JsonValue = null | boolean | number | string | JsonValue[] | { [key: string]: JsonValue };
export type HostPackages = Readonly<Record<string, Readonly<Record<string, (...args: JsonValue[]) => JsonValue>>>>;

export interface PayjarEngine {
  readonly version: string;
  run(source: string): ExecutionResult;
  runStatements(source: string): ExecutionResult;
  runWorkspace(entry: string, files: Readonly<Record<string, string>>): ExecutionResult;
  runWithHost(source: string, packages: HostPackages, options?: { statements?: boolean }): ExecutionResult;
  configure(options?: EngineOptions): void;
  /** Cooperative per-run budget; undefined disables it. */
  setStepLimit(steps?: number): void;
  reset(): void;
  dispose(): void;
}

export function createEngine(options?: EngineOptions): Promise<PayjarEngine>;
