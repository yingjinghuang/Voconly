import samples from './polishSamples.json' with { type: 'json' };
import { codexProblem } from './codexHealth.ts';

export { samples };

interface Route {
  provider: 'uai' | 'codex';
  model: string;
}

export interface Trial extends Route {
  sample: number;
}

// Only fixed-sample replies and scalar diagnostics cross this command.
export interface SampleReply {
  output: string;
  raw?: string | null;
  fixed?: number;
  resolved?: string | null;
  timing?: Record<string, number | null>;
}

export interface Result extends Trial {
  elapsed: number;
  output?: string;
  resolved?: string | null;
  raw?: string | null;
  fixed?: number;
  timing?: SampleReply['timing'];
  reordered?: boolean;
  problem?: string;
  missing: string[];
}

export function defaultModels(models: string[]) {
  const available = [...new Set(models.filter(m => m.trim()))];
  const sol = available.filter(m => /^gpt-6\.[12]-sol$/i.test(m));
  return sol.length ? sol : available.slice(0, 1);
}

export function planTrials(uai: string, models: string[]): Trial[] {
  const codex = [...new Set(models.filter(m => m.trim()))].slice(0, 2);
  if (!uai || !codex.length) return [];
  const routes: Route[] = [{ provider: 'uai', model: uai }];
  for (const model of codex) routes.push({ provider: 'codex', model });
  return samples.flatMap((_, sample) => routes.map((_, i) => ({
    ...routes[(i + sample) % routes.length], sample,
  })));
}

export function uaiTrials(model: string): Trial[] {
  return model.trim() ? samples.map((_, sample) => ({ provider: 'uai', model, sample })) : [];
}

// A bare "3" must not pass because a reply contains "13" or "3.5".
// The fixed anchors follow the source order. A reordering merits review,
// even if every keyword (including both weekdays) still occurs.
export function reviewEdit(sample: number, output: string) {
  const anchors = samples[sample].anchors;
  const positions = anchors.map(token => {
    if (/^\d+$/.test(token)) {
      const match = Array.from(output.matchAll(/\d+(?:[.．]\d+)?/g)).find(m => m[0] === token);
      return match?.index ?? -1;
    }
    if (/^[A-Za-z]+$/.test(token)) {
      const match = Array.from(output.matchAll(/[A-Za-z0-9_]+/g)).find(m => m[0] === token);
      return match?.index ?? -1;
    }
    return output.indexOf(token);
  });
  const missing = anchors.filter((_, i) => positions[i] === -1);
  const present = positions.filter(index => index !== -1);
  const reordered = present.some((pos, i) => i > 0 && pos < present[i - 1]);
  return { missing, reordered };
}

export async function runTrials(plan: Trial[], send: (trial: Trial) => Promise<SampleReply>,
  signal: AbortSignal, receive: (result: Result) => void) {
  for (const trial of plan) {
    if (signal.aborted) break;
    const start = performance.now();
    const elapsed = () => Math.round(performance.now() - start);
    let result: Result;
    try {
      const { output, raw, fixed, resolved, timing } = await send(trial);
      if (!output.trim()) throw trial.provider === 'uai' ? 'uai_incomplete' : 'without returning text';
      result = { ...trial, elapsed: elapsed(), output, raw, fixed, resolved, timing,
        ...reviewEdit(trial.sample, output) };
    } catch (e) {
      const problem = trial.provider === 'codex' ? codexProblem(e) :
        /^uai_[a-z]+$/.test(String(e)) ? String(e) : 'uai_response';
      result = { ...trial, elapsed: elapsed(), problem, missing: [] };
    }
    receive(result);
    if (['busy', 'login', 'limit', 'runtime', 'uai_limit', 'uai_auth', 'uai_vault', 'uai_missing',
      'uai_permission', 'uai_models'].includes(result.problem ?? '')) break;
  }
}

const metrics = ['headers_ms', 'server_ms', 'account_ms', 'thread_ms', 'accepted_ms',
  'first_text_ms', 'retries', 'input_tokens', 'cached_tokens', 'output_tokens', 'total_tokens'];

export function compareReport(results: Result[]) {
  const line = (s?: string | null) => s?.replace(/[\r\n\t]+/g, ' ');
  return ['Voconly · zh-light · v2', ...results.map(r => [
    r.sample + 1, r.provider, r.model, r.resolved || '—', r.elapsed + ' ms',
    r.problem || 'returned', r.missing.length ? 'review=' + r.missing.join(',') : '',
    r.reordered ? 'review=order' : '',
    r.fixed ? 'weekday_fixes=' + r.fixed : '',
    metrics.filter(k => Number.isSafeInteger(r.timing?.[k]))
      .map(k => k + '=' + r.timing?.[k]).join(' '),
    r.raw ? 'raw=' + line(r.raw) : '', line(r.output),
  ].filter(Boolean).join(' | '))].join('\n');
}
