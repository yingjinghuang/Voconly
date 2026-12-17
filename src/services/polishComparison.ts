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

export interface Result extends Trial {
  elapsed: number;
  output?: string;
  resolved?: string;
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

export async function runTrials(plan: Trial[], send: (trial: Trial) => Promise<[string, string]>,
  signal: AbortSignal, receive: (result: Result) => void) {
  for (const trial of plan) {
    if (signal.aborted) break;
    const start = performance.now();
    const elapsed = () => Math.round(performance.now() - start);
    let result: Result;
    try {
      const [output, resolved] = await send(trial);
      if (!output.trim()) throw trial.provider === 'uai' ? 'uai_incomplete' : 'without returning text';
      const missing = samples[trial.sample].anchors.filter(word => !output.includes(word));
      result = { ...trial, elapsed: elapsed(), output, resolved, missing };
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

export function compareReport(results: Result[]) {
  return ['Voconly · zh-light · v1', ...results.map(r => [
    r.sample + 1, r.provider, r.model, r.resolved ?? '—', r.elapsed + ' ms',
    r.problem || 'returned', r.missing.length ? 'review=' + r.missing.join(',') : '',
    r.output?.replace(/[\r\n\t]+/g, ' '),
  ].filter(Boolean).join(' | '))].join('\n');
}
