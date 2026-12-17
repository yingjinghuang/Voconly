import { useEffect, useMemo, useState } from 'react';
import MicrophoneStandby from './MicrophoneStandby';
import { useTranslation } from 'react-i18next';
import type { Scene, GlobalModelConfig, AsrApiConfig, AsrApiIssue } from '../types';
import { checkCodex, shortPolishStats, useCodexHealth } from '../services/codexHealth';
import { testCodexPolishing } from '../services/llm';
import { getFullStats, type FullStats } from '../services/history';
import { ACTIVITY_WEEKS, TYPING_BASELINE, activityLevel, activityWeeks, dateFromKey, localDateKey, outputMetrics } from '../utils/homeStats';
import { getSceneNameFromPromptType } from '../utils/i18n';

interface HomePanelV2Props {
  scenes?: Scene[];
  globalModelConfig?: GlobalModelConfig;
  asrApi?: AsrApiConfig;
  asrApiIssue?: AsrApiIssue | null;
  onClearAsrApiIssue?: () => void;
  onNavigateToSettings?: () => void;
  onNavigateToAsrSettings?: () => void;
  onNavigateToLlmSettings?: () => void;

  // Backward-compatible props kept so App.tsx does not need to carry model UI
  // knowledge. They are intentionally unused in the Personal cloud-only home.
  modelQuantPrefs?: Record<string, string>;
  downloadStates?: Record<string, unknown>;
  onDownload?: (model: any) => void;
  onDownloadCancel?: (modelId: string) => void;
  onGlobalModelConfigChange?: (config: GlobalModelConfig) => void;
  tryRegisterShortcut?: (shortcut: string, sceneId: string) => Promise<{ success: boolean; errorType?: string; error?: string }>;
  checkConflict?: (shortcut: string, excludeSceneId?: string) => string | null;
  triggerSelectModelSceneId?: string | null;
  onTriggerSelectModelCleared?: () => void;
  onScenesSave?: (scenes: Scene[]) => void;
  onQuantPrefChange?: (modelId: string, quant: string) => void | Promise<void>;
  tutorialCompleted?: boolean;
  onTutorialComplete?: () => void;
  setPaused?: (paused: boolean) => void;
}

const ACTIVITY_COLORS = [
  'bg-gray-100',
  'bg-blue-100',
  'bg-blue-200',
  'bg-blue-400',
  'bg-blue-600',
];

function MetricCard({ label, value, unit, hint }: {
  label: string;
  value: string;
  unit?: string;
  hint?: string;
}) {
  return (
    <div className="min-w-0 rounded-2xl border border-gray-200/70 bg-white px-4 py-4 sm:px-5 sm:py-5">
      <div className="flex flex-wrap items-baseline gap-x-1.5 gap-y-0 text-gray-900">
        <span className="text-2xl font-semibold tracking-tight tabular-nums sm:text-3xl">{value}</span>
        {unit && <span className="text-xs font-medium text-gray-700">{unit}</span>}
      </div>
      <div className="mt-2 text-sm text-gray-500">{label}</div>
      {hint && <div className="mt-1 text-[11px] leading-4 text-gray-400">{hint}</div>}
    </div>
  );
}

function ActivityCalendar({ stats, formatDuration }: {
  stats: FullStats;
  formatDuration: (seconds: number) => string;
}) {
  const { t, i18n } = useTranslation();
  const [page, setPage] = useState(0);
  const today = stats.todayDate || localDateKey(new Date());
  const weeks = useMemo(() => activityWeeks(today, page), [today, page]);
  const byDate = useMemo(
    () => new Map((stats.dailyActivity || []).map(day => [day.date, day])),
    [stats.dailyActivity],
  );
  const first = weeks[0][0];
  const last = weeks[weeks.length - 1][6];
  const canGoOlder = Boolean(stats.firstRecordDate && stats.firstRecordDate < first);
  const monthFormat = new Intl.DateTimeFormat(i18n.language, { month: 'short', timeZone: 'UTC' });
  const dateFormat = new Intl.DateTimeFormat(i18n.language, {
    year: 'numeric', month: 'short', day: 'numeric', timeZone: 'UTC',
  });
  const numberFormat = new Intl.NumberFormat(i18n.language);
  const columns = { gridTemplateColumns: `repeat(${ACTIVITY_WEEKS}, minmax(0, 1fr))` };
  const labels = t('personalHome.weekdays', { returnObjects: true }) as unknown as string[];

  useEffect(() => {
    if (page > 0 && (!stats.firstRecordDate || stats.firstRecordDate > last)) setPage(0);
  }, [page, stats.firstRecordDate, last]);

  return (
    <section className="min-w-0 rounded-2xl border border-gray-200/70 bg-white p-4 sm:p-5">
      <div className="grid grid-cols-3 gap-3">
        {[
          [t('personalHome.activeDays'), stats.activeDays],
          [t('personalHome.currentStreak'), stats.currentStreak],
          [t('personalHome.longestStreak'), stats.longestStreak],
        ].map(([label, value]) => (
          <div key={label} className="min-w-0">
            <div className="flex flex-wrap items-baseline gap-1">
              <span className="text-2xl font-semibold tracking-tight tabular-nums text-gray-900">{numberFormat.format(Number(value))}</span>
              <span className="text-xs text-gray-600">{t('personalHome.daysUnit')}</span>
            </div>
            <div className="mt-1 text-xs text-gray-500">{label}</div>
          </div>
        ))}
      </div>

      <div className="mt-6 flex flex-wrap items-center justify-between gap-2">
        <div>
          <h3 className="text-sm font-semibold text-gray-900">{t('personalHome.activity')}</h3>
          <div className="mt-1 text-xs text-gray-500">{t('personalHome.activityHint')}</div>
        </div>
        <div className="flex items-center gap-1">
          <button type="button" disabled={!canGoOlder} onClick={() => setPage(p => p + 1)}
            className="grid h-7 w-7 place-items-center rounded-lg border border-gray-200 text-lg text-gray-600 hover:bg-gray-100 disabled:cursor-default disabled:opacity-30"
            aria-label={t('personalHome.olderActivity')} title={t('personalHome.olderActivity')}>‹</button>
          <button type="button" disabled={page === 0} onClick={() => setPage(p => Math.max(0, p - 1))}
            className="grid h-7 w-7 place-items-center rounded-lg border border-gray-200 text-lg text-gray-600 hover:bg-gray-100 disabled:cursor-default disabled:opacity-30"
            aria-label={t('personalHome.newerActivity')} title={t('personalHome.newerActivity')}>›</button>
        </div>
      </div>
      <div className="mt-3 overflow-x-auto pb-1">
        <div className="min-w-[420px]">
          <div className="ml-7 grid gap-[3px] text-[10px] text-gray-400" style={columns}>
            {weeks.map((week, i) => {
              const month = week[0].slice(0, 7);
              const show = i === 0
                ? weeks[1]?.[0].slice(0, 7) === month
                : weeks[i - 1][0].slice(0, 7) !== month;
              return <div key={week[0]} className="h-4 whitespace-nowrap">{show ? monthFormat.format(dateFromKey(week[0])) : ''}</div>;
            })}
          </div>
          <div className="flex items-stretch gap-2" role="group" aria-label={t('personalHome.activityGridLabel')}>
            <div className="grid w-5 shrink-0 grid-rows-7 gap-[3px] text-[10px] text-gray-400">
              {Array.from({ length: 7 }, (_, i) => <div key={i} className="flex items-center">{labels[i]}</div>)}
            </div>
            <div className="grid min-w-0 flex-1 gap-[3px]" style={columns}>
              {weeks.map(week => (
                <div key={week[0]} className="grid grid-rows-7 gap-[3px]">
                  {week.map(date => {
                    const day = byDate.get(date);
                    const future = date > today;
                    const count = day?.count ?? 0;
                    const tooltip = future ? '' : t('personalHome.activityDay', {
                      date: dateFormat.format(dateFromKey(date)),
                      count,
                      words: numberFormat.format(day?.words ?? 0),
                      duration: formatDuration(day?.duration ?? 0),
                    });
                    return (
                      <div key={date} title={tooltip} aria-label={tooltip || undefined}
                        className={`aspect-square min-h-0 rounded-[4px] ${future
                          ? 'border border-dashed border-gray-100 bg-transparent'
                          : ACTIVITY_COLORS[activityLevel(count)]}`} />
                    );
                  })}
                </div>
              ))}
            </div>
          </div>
        </div>
      </div>
      <div className="mt-3 flex flex-wrap items-center justify-between gap-3 text-[11px] text-gray-500">
        <span>{dateFormat.format(dateFromKey(first))} – {dateFormat.format(dateFromKey(last > today ? today : last))}</span>
        <div className="flex items-center gap-1" aria-label={t('personalHome.activityLegend')}>
          <span className="mr-1">{t('personalHome.less')}</span>
          {ACTIVITY_COLORS.map((color, i) => (
            <span key={color} title={['0', '1', '2–4', '5–9', '10+'][i]}
              className={`h-3 w-3 rounded-[3px] ${color}`} />
          ))}
          <span className="ml-1">{t('personalHome.more')}</span>
        </div>
      </div>
      <div className="mt-3 text-[11px] leading-4 text-gray-400">{t('personalHome.statsBasis')}</div>
    </section>
  );
}

function ServiceStatus({ label, model, status, tone, onClick }: {
  label: string;
  model?: string;
  status: string;
  tone: 'ok' | 'idle' | 'error';
  onClick?: () => void;
}) {
  const color = tone === 'ok' ? 'bg-emerald-500' : tone === 'error' ? 'bg-red-500' : 'bg-gray-300';
  return (
    <button type="button" onClick={onClick} disabled={!onClick}
      className="w-full rounded-xl px-2.5 py-3 text-left hover:bg-gray-100 disabled:cursor-default disabled:hover:bg-transparent">
      <div className="flex items-center justify-between gap-2">
        <span className="text-xs font-medium text-gray-600">{label}</span>
        <span className="flex items-center gap-1.5 text-[11px] text-gray-500">
          <span className={`h-2 w-2 shrink-0 rounded-full ${color}`} />{status}
        </span>
      </div>
      {model && <div className="mt-1.5 truncate text-xs text-gray-500" title={model}>{model}</div>}
    </button>
  );
}

export default function HomePanelV2({
  scenes = [],
  globalModelConfig,
  asrApi,
  asrApiIssue,
  onClearAsrApiIssue,
  onNavigateToSettings,
  onNavigateToAsrSettings,
  onNavigateToLlmSettings,
}: HomePanelV2Props) {
  const { t, i18n } = useTranslation();
  const [stats, setStats] = useState<FullStats | null>(null);
  const [loadError, setLoadError] = useState(false);

  useEffect(() => {
    let alive = true;
    let request = 0;
    let day = localDateKey(new Date());
    const refresh = async () => {
      const id = ++request;
      day = localDateKey(new Date());
      try {
        const value = await getFullStats();
        if (alive && id === request) {
          setStats(value);
          setLoadError(false);
        }
      } catch {
        if (alive && id === request) setLoadError(true);
      }
    };
    void refresh();
    window.addEventListener('history-updated', refresh);
    window.addEventListener('focus', refresh);
    const timer = window.setInterval(() => {
      if (localDateKey(new Date()) !== day) void refresh();
    }, 60_000);
    return () => {
      alive = false;
      window.removeEventListener('history-updated', refresh);
      window.removeEventListener('focus', refresh);
      window.clearInterval(timer);
    };
  }, []);

  const enabledScenes = useMemo(() => scenes.filter(scene => scene.enabled), [scenes]);
  const asrReady = Boolean(asrApi?.enabled && asrApi?.baseUrl?.trim() && asrApi?.model?.trim());
  const llm = globalModelConfig?.llm;
  const llmReady = Boolean(llm?.providerId && llm?.model && llm?.enabled !== false);
  const codexModel = llmReady && llm?.providerId === 'codex' ? llm.model : undefined;
  const checking = useCodexHealth(state => state.checking);
  const recent = useCodexHealth(state => codexModel ? state.results.get(codexModel) : undefined);
  const samples = useCodexHealth(state => codexModel ? state.samples.get(codexModel) : undefined);
  const polishStats = shortPolishStats(samples);
  const probing = !!codexModel && checking === codexModel;
  const polishStatus = !llmReady ? 'personalHome.notConfigured'
    : probing ? 'codexCheck.testing'
    : !recent ? 'personalHome.configured'
    : recent.problem ? 'codexCheck.lastFailed' : 'codexCheck.lastPassed';
  const fullNumber = new Intl.NumberFormat(i18n.language);
  const compactNumber = new Intl.NumberFormat(i18n.language, { notation: 'compact', maximumFractionDigits: 1 });
  const formatDuration = (seconds: number) => {
    const total = Math.max(0, Math.round(seconds));
    const hours = Math.floor(total / 3600);
    const minutes = Math.floor((total % 3600) / 60);
    if (hours > 0) return t('personalHome.durationHours', { hours, minutes });
    if (minutes > 0) return t('personalHome.durationMinutes', { minutes });
    return t('personalHome.durationSeconds', { seconds: total });
  };
  const metrics = stats ? outputMetrics(stats.totalWords, stats.totalDuration) : null;

  return (
    <div className="mx-auto max-w-[1200px] space-y-5">
      <header className="pb-1 pt-1">
        <h1 className="text-3xl font-semibold tracking-tight text-gray-900 sm:text-4xl">{t('personalHome.title')}</h1>
      </header>

      <MicrophoneStandby />

      {asrApiIssue && (
        <div className="rounded-2xl border border-red-200 bg-red-50 px-5 py-4">
          <div className="flex items-start justify-between gap-4">
            <div className="min-w-0">
              <div className="text-sm font-semibold text-red-800">{t('personalHome.asrIssue')}</div>
              <div className="mt-1 break-words text-sm text-red-700">{asrApiIssue.message}</div>
            </div>
            {onClearAsrApiIssue && (
              <button type="button" onClick={onClearAsrApiIssue} className="shrink-0 text-xs font-semibold text-red-700 hover:text-red-900">{t('common.clear')}</button>
            )}
          </div>
        </div>
      )}

      <div className="grid grid-cols-1 items-start gap-5 min-[1150px]:grid-cols-[minmax(0,1fr)_210px]">
        <div className="min-w-0 space-y-4">
          <div className="flex flex-wrap items-end justify-between gap-2">
            <h2 className="text-lg font-semibold text-gray-800">{t('personalHome.insights')}</h2>
            <span className="text-xs text-gray-500">
              {stats
                ? t('personalHome.recordSummary', { today: fullNumber.format(stats.todayCount), total: fullNumber.format(stats.totalCount) })
                : t(loadError ? 'personalHome.statsUnavailable' : 'personalHome.loadingStats')}
            </span>
          </div>
          {loadError && (
            <p role="status" className="rounded-xl border border-amber-200 bg-amber-50 px-3 py-2 text-xs text-amber-800">{t(stats ? 'personalHome.statsStale' : 'personalHome.statsUnavailable')}</p>
          )}
          <div className="grid grid-cols-2 gap-3">
            <MetricCard label={t('personalHome.totalWords')} value={stats ? compactNumber.format(stats.totalWords) : '—'}
              unit={t('personalHome.wordsUnit')} hint={stats && stats.totalWords >= 1000 ? fullNumber.format(stats.totalWords) : undefined} />
            <MetricCard label={t('personalHome.timeSaved')} value={metrics?.savedSeconds != null ? formatDuration(metrics.savedSeconds) : '—'}
              hint={t('personalHome.savingsHint', { rate: TYPING_BASELINE })} />
            <MetricCard label={t('personalHome.averageRate')} value={metrics?.rate != null ? fullNumber.format(metrics.rate) : '—'}
              unit={t('personalHome.rateUnit')} />
            <MetricCard label={t('personalHome.voiceTime')} value={stats ? formatDuration(stats.totalDuration) : '—'} />
          </div>
          {stats ? <ActivityCalendar stats={stats} formatDuration={formatDuration} /> : (
            <div className="rounded-2xl border border-gray-200/70 bg-white p-6 text-sm text-gray-500">
              {t(loadError ? 'personalHome.statsUnavailable' : 'personalHome.loadingStats')}
            </div>
          )}
        </div>

        <aside className="min-w-0 space-y-3 min-[1150px]:pt-8">
          <section className="rounded-2xl border border-gray-200/70 bg-white p-4">
            <div className="flex flex-wrap items-center justify-between gap-1">
              <h2 className="text-sm font-semibold text-gray-900">{t('personalHome.modes')}</h2>
              <button type="button" onClick={onNavigateToSettings} className="text-[11px] font-medium text-gray-500 hover:text-gray-900">{t('personalHome.editShortcuts')}</button>
            </div>
            <div className="mt-4 space-y-4">
              {enabledScenes.length === 0
                ? <p className="text-xs text-gray-500">{t('personalHome.noModes')}</p>
                : enabledScenes.map(scene => {
                  const modeName = getSceneNameFromPromptType(scene.promptType, scene.customPrompt, t) || scene.name;
                  return (
                    <div key={scene.id}>
                      <div className="text-xs font-medium text-gray-600">{modeName}</div>
                      <div className="mt-1.5 flex flex-wrap items-center gap-1.5">
                        {scene.shortcut ? scene.shortcut.split('+').filter(Boolean).map((key, index) => (
                          <kbd key={index} className="rounded-md border border-gray-200 bg-gray-50 px-2 py-1 text-xs font-semibold text-gray-800 shadow-sm">{key.trim()}</kbd>
                        )) : <span className="text-xs text-gray-400">—</span>}
                      </div>
                    </div>
                  );
                })}
            </div>
            <p className="mt-4 text-[11px] leading-4 text-gray-400">{t('personalHome.modesHint')}</p>
          </section>

          <section className="rounded-2xl border border-gray-200/70 bg-white p-2.5">
            <h2 className="px-2.5 pt-1 text-sm font-semibold text-gray-900">{t('personalHome.services')}</h2>
            <ServiceStatus label={t('personalHome.cloudAsr')} model={asrApi?.model}
              status={t(asrApiIssue ? 'personalHome.serviceError' : asrReady ? 'personalHome.configured' : 'personalHome.notConfigured')}
              tone={asrApiIssue ? 'error' : asrReady ? 'ok' : 'idle'} onClick={onNavigateToAsrSettings} />
            <div className="mx-2.5 border-t border-gray-100" />
            <ServiceStatus label={t('personalHome.polishLlm')} model={llmReady ? `${llm?.providerId} · ${llm?.model}` : undefined}
              status={t(polishStatus)}
              tone={!llmReady || probing || (codexModel && !recent) ? 'idle' : recent?.problem ? 'error' : 'ok'}
              onClick={onNavigateToLlmSettings} />
            {codexModel && (
              <div className="px-2.5 pb-2 text-xs">
                <div role="status" aria-live="polite">
                  {!probing && recent?.problem && (
                    <p className="mb-1.5 leading-relaxed text-red-700">{t(`codexCheck.errors.${recent.problem}`)}</p>
                  )}
                  {!probing && recent?.elapsedMs !== undefined && (
                    <p className="mb-1.5 text-gray-500">{t('codexCheck.passed', { ms: recent.elapsedMs })}</p>
                  )}
                </div>
                {polishStats && (
                  <p className="mb-1.5 leading-relaxed text-gray-600" title={t('codexCheck.statsHint')}>
                    {t(polishStats.medianMs === null ? 'codexCheck.noSuccess' : 'codexCheck.stats', {
                      runs: polishStats.runs, failed: polishStats.failed,
                      seconds: polishStats.medianMs === null ? '' : (polishStats.medianMs / 1000).toFixed(2),
                    })}
                  </p>
                )}
                <button type="button" disabled={!!checking} title={t('codexCheck.hint')}
                  className="font-medium text-gray-700 underline underline-offset-2 disabled:opacity-50"
                  onClick={() => checkCodex(codexModel, testCodexPolishing)}>
                  {t(probing ? 'codexCheck.checking' : 'codexCheck.test')}
                </button>
              </div>
            )}
          </section>
        </aside>
      </div>
    </div>
  );
}
