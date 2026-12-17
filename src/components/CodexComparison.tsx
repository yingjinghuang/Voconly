import { useEffect, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { compareCodex, comparisonPlan, shortPolishStats, type ComparisonRun } from '../services/codexHealth';
import { testCodexPolishing } from '../services/llm';

export default function CodexComparison({ models, selected, disabled }: {
  models: string[];
  selected: string;
  disabled: boolean;
}) {
  const { t, i18n } = useTranslation();
  const [picked, setPicked] = useState<string[]>([selected]);
  const [paragraph, setParagraph] = useState(() => i18n.resolvedLanguage === 'zh');
  const [copyState, setCopyState] = useState<'idle' | 'copied' | 'failed'>('idle');
  const [original, setOriginal] = useState(true);
  const [repeat, setRepeat] = useState(false);
  const [runs, setRuns] = useState<ComparisonRun[]>([]);
  const [running, setRunning] = useState(false);
  const [stopping, setStopping] = useState(false);
  const controller = useRef<AbortController | null>(null);
  useEffect(() => () => {
    controller.current?.abort();
    controller.current = null;
  }, []);
  const choices = picked.filter(model => models.includes(model));
  const plan = comparisonPlan(choices, original, repeat ? 3 : 1);
  const rows = comparisonPlan(choices, original, 1);

  const copyResults = async () => {
    // Limit clipboard output to fixed sample metadata and per-request timing
    // or a categorized error. No transcript, prompt or raw error is included.
    const lines = [
      `Voconly Codex · ${paragraph ? 'zh-72' : 'en-short'} · ${runs.length}/${plan.length}`,
      ...runs.map((r, i) => [
        i + 1,
        r.model.replace(/[\r\n\t]/g, ' '),
        r.standard ? 'standard' : 'compact',
        r.ms === null ? r.problem : `${r.ms} ms`,
      ].join(' | ')),
    ];
    try {
      await navigator.clipboard.writeText(lines.join('\n'));
      setCopyState('copied');
    } catch {
      setCopyState('failed');
    }
  };

  const start = async () => {
    if (disabled || controller.current || !plan.length) return;
    const token = new AbortController();
    controller.current = token;
    setRuns([]);
    setCopyState('idle');
    setRunning(true);
    setStopping(false);
    try {
      await compareCodex(plan, (model, standard) => testCodexPolishing(model, standard, paragraph), token.signal, result => {
        if (controller.current === token) setRuns(previous => [...previous, result]);
      });
    } finally {
      if (controller.current === token) {
        setRunning(false);
        controller.current = null;
      }
    }
  };

  return (
    <details className="mt-3 border-t border-gray-100 pt-2">
      <summary className="cursor-pointer font-medium text-gray-800">{t('codexBench.title')}</summary>
      <p className="mt-1 text-gray-500">{t('codexBench.hint')}</p>
      <fieldset disabled={disabled || running} className="mt-2 space-y-2" onChange={() => setRuns([])}>
        <div className="grid max-h-28 grid-cols-2 gap-1 overflow-y-auto">
          {models.map(model => (
            <label key={model} className="flex items-center gap-1.5">
              <input type="checkbox" checked={choices.includes(model)}
                disabled={choices.length >= 3 && !choices.includes(model)}
                onChange={event => setPicked(event.target.checked
                  ? [...choices, model] : choices.filter(item => item !== model))} />
              <span className="truncate" title={model}>{model}</span>
            </label>
          ))}
        </div>
        <label className="flex items-center gap-1.5">
          <input type="checkbox" checked={paragraph} onChange={event => setParagraph(event.target.checked)} />
          {t('codexBench.paragraph')}
        </label>
        <label className="flex items-center gap-1.5">
          <input type="checkbox" checked={original} onChange={event => setOriginal(event.target.checked)} />
          {t('codexBench.original')}
        </label>
        <label className="flex items-center gap-1.5">
          <input type="checkbox" checked={repeat} onChange={event => setRepeat(event.target.checked)} />
          {t('codexBench.repeat')}
        </label>
      </fieldset>
      <div className="my-2 flex items-center gap-2">
        {running ? <>
          <span>{t('codexBench.progress', { done: runs.length, total: plan.length })}</span>
          <button type="button" disabled={stopping} className="underline" onClick={() => {
            controller.current?.abort();
            setStopping(true);
          }}>{t(stopping ? 'codexBench.stopping' : 'codexBench.stop')}</button>
        </> : (
          <button type="button" disabled={disabled || !plan.length} onClick={start}
            className="rounded-lg border border-gray-300 px-3 py-1.5 font-medium text-gray-900 disabled:opacity-50">
            {t('codexBench.start', { requests: plan.length })}
          </button>
        )}
      </div>
      {runs.length > 0 && (
        <table className="w-full text-left text-xs" aria-live="polite">
          <thead className="text-gray-500"><tr>
            <th>{t('codexBench.model')}</th><th>{t('codexBench.mode')}</th>
            <th>{t('codexBench.passed')}</th><th className="text-right">{t('codexBench.median')}</th>
          </tr></thead>
          <tbody>{rows.map(row => {
            const subset = runs.filter(r => r.model === row.model && r.standard === row.standard);
            const stats = shortPolishStats(subset.map(r => r.ms));
            const issue = subset.find(r => r.problem)?.problem;
            if (!stats) return null;
            return <tr key={row.model + String(row.standard)} className="border-t border-gray-100">
              <td className="max-w-32 break-all py-1.5">{row.model}</td>
              <td>{t(row.standard ? 'codexBench.standard' : 'codexBench.compact')}</td>
              <td>{stats.runs - stats.failed}/{stats.runs}</td>
              <td className="text-right tabular-nums">
                {stats.medianMs === null ? '—' : (stats.medianMs / 1000).toFixed(2) + ' s'}
                {issue && <div className="max-w-32 text-red-700">{t(`codexCheck.errors.${issue}`)}</div>}
              </td>
            </tr>;
          })}</tbody>
        </table>
      )}
      {!running && runs.length > 0 && (
        <div className="mt-2 flex flex-wrap items-center gap-2">
          <button type="button" onClick={copyResults}
            className="rounded-lg border border-gray-300 px-3 py-1.5 font-medium text-gray-900">
            {t('codexBench.copy')}
          </button>
          <span role="status" className="text-gray-600">
            {copyState === 'copied' && t('textInput.copied')}
            {copyState === 'failed' && t('codexBench.copyFailed')}
          </span>
        </div>
      )}
    </details>
  );
}
