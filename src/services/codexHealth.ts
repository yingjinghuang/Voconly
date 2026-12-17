import { create } from 'zustand';

// Only keep a short diagnostic for each model in this session. Never store
// transcripts, raw server errors, login details or the test response here.
export function codexProblem(error: unknown) {
  const message = String(error);
  if (/busy with another request/i.test(message)) return 'busy';
  if (/last_retry=(stream_disconnected|stream_connection|connection)\b/.test(message)) return 'connectionRetry';
  if (message.includes('last_retry=server')) return 'serverRetry';
  if (message.includes('last_retry=rate_limit')) return 'limit';
  if (message.includes('last_retry=login')) return 'login';
  if (message.includes('last_retry=model')) return 'model';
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

// Keep only this session's last 20 short live requests per model. Null is
// a failed request, excluded from latency but included in the failure count.
type Samples = readonly (number | null)[];

interface Health {
  checking: string | null;
  results: ReadonlyMap<string, CodexResult>;
  samples: ReadonlyMap<string, Samples>;
}

export const useCodexHealth = create<Health>(() => ({
  checking: null, results: new Map(), samples: new Map(),
}));

export function recordCodexResult(result: CodexResult, shortPolishMs?: number) {
  useCodexHealth.setState(state => {
    const results = new Map(state.results).set(result.model, result);
    if (shortPolishMs === undefined) return { results };
    const recent = state.samples.get(result.model) ?? [];
    const sample = result.problem === null ? shortPolishMs : null;
    const samples = new Map(state.samples).set(result.model, [...recent.slice(-19), sample]);
    return { results, samples };
  });
  return result;
}

export function shortPolishStats(samples?: Samples) {
  if (!samples?.length) return null;
  const times = samples.filter((t): t is number => t !== null).sort((a, b) => a - b);
  const mid = Math.floor(times.length / 2);
  const medianMs = !times.length ? null
    : times.length % 2 ? times[mid] : (times[mid - 1] + times[mid]) / 2;
  return { runs: samples.length, failed: samples.length - times.length, medianMs };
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
