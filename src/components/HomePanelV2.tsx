import { useEffect, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { Scene, GlobalModelConfig, AsrApiConfig, AsrApiIssue } from '../types';
import { getFullStats, type FullStats } from '../services/history';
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
  onDownload?: (model: unknown) => void;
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

const StatusDot = ({ ok }: { ok: boolean }) => (
  <span className={`inline-block h-2.5 w-2.5 rounded-full ${ok ? 'bg-emerald-500' : 'bg-amber-500'}`} />
);

const formatDuration = (seconds: number) => {
  if (seconds < 60) return `${Math.round(seconds)}s`;
  const minutes = Math.round(seconds / 60);
  return `${minutes}m`;
};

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
  const { t } = useTranslation();
  const [stats, setStats] = useState<FullStats>({
    totalDuration: 0,
    totalWords: 0,
    totalCount: 0,
    todayCount: 0,
    activeDays: 0,
  });

  useEffect(() => {
    const refresh = () => {
      getFullStats()
        .then((value) => {
          setStats({
            totalDuration: value?.totalDuration ?? 0,
            totalWords: value?.totalWords ?? 0,
            totalCount: value?.totalCount ?? 0,
            todayCount: value?.todayCount ?? 0,
            activeDays: value?.activeDays ?? 0,
          });
        })
        .catch(() => undefined);
    };

    refresh();
    window.addEventListener('history-updated', refresh);
    return () => window.removeEventListener('history-updated', refresh);
  }, []);

  const enabledScenes = useMemo(() => scenes.filter((scene) => scene.enabled), [scenes]);
  const asrReady = Boolean(asrApi?.enabled && asrApi?.baseUrl?.trim() && asrApi?.model?.trim());
  const llm = globalModelConfig?.llm;
  const llmReady = Boolean(llm?.providerId && llm?.model && llm?.enabled !== false);

  return (
    <div className="max-w-5xl mx-auto space-y-6">
      <div>
        <div className="text-xs font-semibold tracking-[0.18em] text-gray-400 uppercase">
          {t('personalHome.eyebrow')}
        </div>
        <h1 className="mt-2 text-2xl font-semibold text-gray-900">{t('personalHome.title')}</h1>
        <p className="mt-1 text-sm text-gray-500">{t('personalHome.subtitle')}</p>
      </div>

      {asrApiIssue && (
        <div className="rounded-2xl border border-red-200 bg-red-50 px-5 py-4">
          <div className="flex items-start justify-between gap-4">
            <div>
              <div className="text-sm font-semibold text-red-800">{t('personalHome.asrIssue')}</div>
              <div className="mt-1 text-sm text-red-700 break-words">{asrApiIssue.message}</div>
            </div>
            {onClearAsrApiIssue && (
              <button
                type="button"
                onClick={onClearAsrApiIssue}
                className="text-xs font-semibold text-red-700 hover:text-red-900"
              >
                {t('common.clear')}
              </button>
            )}
          </div>
        </div>
      )}

      <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
        <button
          type="button"
          onClick={onNavigateToAsrSettings}
          className="text-left rounded-2xl border border-gray-200 bg-white p-5 hover:border-gray-300 hover:shadow-sm transition"
        >
          <div className="flex items-center justify-between">
            <div className="text-sm font-semibold text-gray-900">{t('personalHome.cloudAsr')}</div>
            <StatusDot ok={asrReady && !asrApiIssue} />
          </div>
          <div className="mt-2 text-sm text-gray-600">
            {asrApi?.model || 'gpt-transcribe'}
          </div>
          <div className="mt-1 text-xs text-gray-400 truncate">
            {asrApi?.baseUrl || 'https://api.openai.com/v1'}
          </div>
        </button>

        <button
          type="button"
          onClick={onNavigateToLlmSettings}
          className="text-left rounded-2xl border border-gray-200 bg-white p-5 hover:border-gray-300 hover:shadow-sm transition"
        >
          <div className="flex items-center justify-between">
            <div className="text-sm font-semibold text-gray-900">{t('personalHome.polishLlm')}</div>
            <StatusDot ok={llmReady} />
          </div>
          <div className="mt-2 text-sm text-gray-600">
            {llmReady ? `${llm?.providerId} · ${llm?.model}` : t('personalHome.notConfigured')}
          </div>
          <div className="mt-1 text-xs text-gray-400">{t('personalHome.llmOptional')}</div>
        </button>
      </div>

      <section className="rounded-2xl border border-gray-200 bg-white overflow-hidden">
        <div className="px-5 py-4 border-b border-gray-100 flex items-center justify-between">
          <div>
            <div className="text-sm font-semibold text-gray-900">{t('personalHome.modes')}</div>
            <div className="text-xs text-gray-400 mt-1">{t('personalHome.modesHint')}</div>
          </div>
          <button
            type="button"
            onClick={onNavigateToSettings}
            className="text-xs font-semibold text-gray-600 hover:text-gray-900"
          >
            {t('personalHome.editShortcuts')}
          </button>
        </div>

        <div className="divide-y divide-gray-100">
          {enabledScenes.length === 0 ? (
            <div className="px-5 py-6 text-sm text-gray-400">{t('personalHome.noModes')}</div>
          ) : (
            enabledScenes.map((scene) => {
              const modeName =
                getSceneNameFromPromptType(scene.promptType, scene.customPrompt, t) ||
                scene.name;
              return (
                <div key={scene.id} className="px-5 py-4 flex items-center justify-between gap-4">
                  <div className="min-w-0">
                    <div className="text-sm font-semibold text-gray-900">{modeName}</div>
                    {scene.name && scene.name !== modeName && (
                      <div className="mt-0.5 text-xs text-gray-400 truncate">{scene.name}</div>
                    )}
                  </div>
                  <kbd className="shrink-0 rounded-lg border border-gray-200 bg-gray-50 px-3 py-1.5 text-xs font-semibold text-gray-700">
                    {scene.shortcut}
                  </kbd>
                </div>
              );
            })
          )}
        </div>
      </section>

      <section className="grid grid-cols-2 lg:grid-cols-4 gap-3">
        {[
          [t('personalHome.today'), String(stats.todayCount)],
          [t('personalHome.totalRecords'), String(stats.totalCount)],
          [t('personalHome.totalWords'), String(stats.totalWords)],
          [t('personalHome.voiceTime'), formatDuration(stats.totalDuration)],
        ].map(([label, value]) => (
          <div key={label} className="rounded-2xl border border-gray-200 bg-white p-4">
            <div className="text-xs text-gray-400">{label}</div>
            <div className="mt-2 text-xl font-semibold text-gray-900">{value}</div>
          </div>
        ))}
      </section>

      <div className="rounded-2xl bg-gray-900 px-5 py-4 text-sm text-gray-200">
        {t('personalHome.cloudOnlyNote')}
      </div>
    </div>
  );
}
