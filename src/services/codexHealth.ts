import { create } from 'zustand';

// Only keep a short diagnostic for each model in this session. Never store
// transcripts, raw server errors, login details or the test response here.
export function codexProblem(error: unknown) {
  const message = String(error);
  if (/busy with another request/i.test(message)) return 'busy';
  if (message.includes('stage=awaiting_text')) return 'waitingForText';
  if (message.includes('stage=awaiting_completion')) return 'waitingForCompletion';
  if (/timed? ?out|etimedout|超时/i.test(message)) return 'timeout';
  if (/usage limit|rate.?limit|quota|too many requests|\b429\b/i.test(message)) return 'limit';
  if (/sign[ -]?in|signed in|unauthori[sz]ed|authenticat|api key|token expired|\b401\b/i.test(message)) return 'login';
  if (/model.*(not found|not supported|unsupported|unavailable|does not exist|not available)|no available models/i.test(message)) return 'model';
  if (/network|connect|disconnected|dns|tls|certificate|offline/i.test(message)) return 'network';
  if (/app-server|could not be started|runtime directory/i.test(message)) return 'runtime';
  if (/unexpected polishing result|without returning text/i.test(message)) return 'output';
  return 'unknown';
}

export interface CodexResult {
  model: string;
  problem: ReturnType<typeof codexProblem> | null;
  elapsedMs?: number;
}

interface Health {
  checking: string | null;
  results: ReadonlyMap<string, CodexResult>;
}

export const useCodexHealth = create<Health>(() => ({ checking: null, results: new Map() }));

export function recordCodexResult(result: CodexResult) {
  useCodexHealth.setState(state => ({ results: new Map(state.results).set(result.model, result) }));
  return result;
}

export async function checkCodex(model: string, probe: (model: string) => Promise<number>) {
  if (!model.trim() || useCodexHealth.getState().checking) return null;
  useCodexHealth.setState({ checking: model });
  try {
    const elapsedMs = await probe(model);
    return recordCodexResult({ model, elapsedMs, problem: null });
  } catch (error) {
    return recordCodexResult({ model, problem: codexProblem(error) });
  } finally {
    useCodexHealth.setState({ checking: null });
  }
}
