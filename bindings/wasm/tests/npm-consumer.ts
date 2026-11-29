import { createEngine, PayjarError, type ExecutionResult, type PayjarEngine } from '@payjar/sdk';

async function run(): Promise<ExecutionResult> {
  const engine: PayjarEngine = await createEngine({ input: 'hello\n' });
  try {
    return engine.runStatements('println(readln("input: "));');
  } catch (error) {
    if (error instanceof PayjarError) console.error(error.kind, error.exitCode);
    throw error;
  } finally {
    engine.dispose();
  }
}
void run;
