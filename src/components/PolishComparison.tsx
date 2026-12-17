import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { checkProviderConnection } from '../services/llm';
import { invoke } from '../utils/tauri';
import { codexProblem, shortPolishStats } from '../services/codexHealth';
import { compareReport, defaultModels, planTrials, runTrials, samples, uaiTrials, type Result, type SampleReply, type Trial } from '../services/polishComparison';

export default function PolishComparison({ model }: { model: string }) {
  const { t } = useTranslation();
  const [models, setModels] = useState<string[]>([]);
  const [picked, setPicked] = useState<string[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState('');
  const [running, setRunning] = useState(false);
  const [stopping, setStopping] = useState(false);
  const [activePlan, setActivePlan] = useState<Trial[]>([]);
  const [results, setResults] = useState<Result[]>([]);
  const [copy, setCopy] = useState('');
  const current = useRef<AbortController | null>(null);
  useEffect(() => () => { current.current?.abort(); current.current = null; }, []);
  const plan = planTrials(model, picked);
  const load = async () => {
    if (loading || current.current) return;
    setError('');
    setLoading(true);
    try {
      const info = await checkProviderConnection('codex', '');
      if (!info.available || !info.models.length) throw info.error || 'no available models';
      setModels([...new Set(info.models)]);
      setPicked(defaultModels(info.models));
    } catch (e) {
      setError(codexProblem(e));
    } finally {
      setLoading(false);
    }
  };

  const start = async (trials: Trial[]) => {
    if (current.current || !trials.length) return;
    setActivePlan(trials);
    const token = new AbortController();
    current.current = token;
    setResults([]);
    setRunning(true);
    setStopping(false);
    setCopy('');
    try {
      await runTrials(trials, trial => invoke<SampleReply>('compare_polish_sample', { ...trial }),
        token.signal, row => {
          if (current.current === token) setResults(old => [...old, row]);
        });
    } finally {
      if (current.current === token) {
        setRunning(false);
        current.current = null;
      }
    }
  };

  return (
    <details className="mt-5 rounded-2xl border border-gray-200 bg-white p-4 text-sm text-gray-800">
      <summary className="cursor-pointer font-semibold">{t('quality.title')}</summary>
      <p className="mt-2 text-xs leading-5 text-gray-600">{t('quality.hint')}</p>
      <p className="mt-3 font-medium break-all">u:ai · {model}</p>
      {loading && <p className="mt-2">{t('quality.loading')}</p>}
      {error && <p role="alert" className="mt-2 text-amber-800">{t('codexCheck.errors.' + error)}
        <button className="ml-2 underline" disabled={running} onClick={load}>{t('codexCheck.retry')}</button></p>}
      {models.length > 0 &&
        <fieldset disabled={running} className="mt-2">
          <legend className="text-xs text-gray-600">{t('quality.models')}</legend>
          <div className="mt-1 grid max-h-28 gap-x-3 gap-y-1 overflow-y-auto sm:grid-cols-2">
            {models.map(m => <label key={m} className="flex items-center gap-2 break-all">
              <input type="checkbox" className="accent-gray-800" checked={picked.includes(m)}
                disabled={picked.length >= 2 && !picked.includes(m)}
                onChange={e => {
                  setResults([]); setCopy('');
                  setPicked(e.target.checked ? [...picked, m] : picked.filter(old => old !== m));
                }} />{m}
            </label>)}
          </div>
        </fieldset>}
      <div className="my-3 flex flex-wrap items-center gap-3">
        {running ? <>
          <span aria-live="polite">{t('codexBench.progress', { done: results.length, total: activePlan.length })}</span>
          <button disabled={stopping} className="underline" onClick={() => {
            current.current?.abort(); setStopping(true);
          }}>{t(stopping ? 'codexBench.stopping' : 'codexBench.stop')}</button>
        </> : <>
          <button type="button" onClick={() => start(uaiTrials(model))}
            className="rounded-lg border border-gray-300 px-3 py-2 font-medium hover:bg-gray-50">
            {t('quality.uaiOnly', { requests: samples.length })}
          </button>
          {models.length ? <button type="button" disabled={!plan.length} onClick={() => start(plan)}
            className="rounded-lg bg-gray-900 px-3 py-2 font-medium text-white disabled:opacity-50">
            {t('codexBench.start', { requests: plan.length })}
          </button> : !error && !loading && <button type="button" onClick={load}
            className="rounded-lg border border-gray-300 px-3 py-2 font-medium hover:bg-gray-50">
            {t('quality.loadCodex')}
          </button>}
        </>}
        {!running && results.length > 0 && <>
          <button className="underline" onClick={async () => {
            try {
              await navigator.clipboard.writeText(compareReport(results));
              setCopy('textInput.copied');
            } catch { setCopy('codexBench.copyFailed'); }
          }}>{t('quality.copy')}</button>
          {copy && <span role="status">{t(copy)}</span>}
        </>}
      </div>
      {results.length > 0 && <>
        <div className="space-y-1 rounded-xl bg-gray-50 p-3 text-xs">
          {activePlan.filter(r => r.sample === 0).map(route => {
            const rows = results.filter(r => r.model === route.model && r.provider === route.provider);
            const stat = shortPolishStats(rows.map(r => r.problem ? null : r.elapsed));
            if (!stat) return null;
            return <div key={route.provider + route.model} className="flex justify-between gap-2">
              <span className="break-all">{route.provider === 'uai' ? 'u:ai' : 'Codex'} · {route.model}</span>
              <span className="text-right tabular-nums">{t('quality.summary', {
                ok: stat.runs - stat.failed, total: stat.runs,
                check: rows.filter(r => r.missing.length || r.reordered).length,
                fixed: rows.filter(r => r.fixed).length,
                time: stat.medianMs === null ? '—' : (stat.medianMs / 1000).toFixed(2) + ' s',
              })}</span>
            </div>;
          })}
          <p className="pt-1 text-gray-600">{t('quality.note')}</p>
        </div>
      </>}
      {samples.map((sample, index) => <div key={sample.input} className="mt-3 border-t border-gray-100 pt-3">
        <p className="text-xs leading-5 text-gray-500">{index + 1} · {sample.input}</p>
        {results.filter(r => r.sample === index).map(r =>
          <div className="mt-2" key={r.provider + r.model}>
            <p className="text-xs font-semibold break-all">{r.provider === 'uai' ? 'u:ai' : 'Codex'} · {r.model}
              {r.resolved && r.resolved !== r.model && ' → ' + r.resolved} · {r.elapsed} ms</p>
            {r.problem ? <p className="text-rose-700">{t((r.provider === 'uai' ? 'uai' : 'codexCheck') + '.errors.' + r.problem)}</p>
              : <p className="whitespace-pre-wrap break-words leading-6">{r.output}</p>}
            {r.raw && <details className="mt-1 text-xs text-gray-600">
              <summary className="cursor-pointer font-medium text-emerald-800">
                {t('quality.fixes', { n: r.fixed })}
              </summary>
              <p className="mt-1 whitespace-pre-wrap break-words leading-5">{r.raw}</p>
            </details>}
            {r.reordered && <p className="text-xs text-amber-800">{t('quality.order')}</p>}
            {r.missing.length > 0 && <p className="text-xs text-amber-800">
              {t('quality.review', { terms: r.missing.join(' · ') })}</p>}
          </div>)}
      </div>)}
    </details>
  );
}
