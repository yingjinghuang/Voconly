import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { invoke } from '../utils/tauri';
import type { AsrApiConfig } from '../types';
import { loadConfig, saveConfig } from '../services/config';
import { useToast } from './ui/Toast';
import { createLogger } from '../services/log';

const log = createLogger('CloudAsrConfig');

interface ModelConfigPanelProps {
  onConfigUpdate?: () => void;
  downloadStates?: Record<string, unknown>;
  onDownload?: (model: any) => void;
  onDownloadCancel?: (modelId: string) => void;
  modelQuantPrefs?: Record<string, string>;
  onQuantPrefChange?: (modelId: string, quant: string) => void | Promise<void>;
  pendingDownloadModelId?: string | null;
  onPendingDownloadHandled?: () => void;
}

const DEFAULT_ASR: AsrApiConfig = {
  enabled: true,
  baseUrl: 'https://api.openai.com/v1',
  model: 'gpt-transcribe',
  apiKey: '',
  timeoutSecs: 120,
  realtime: false,
};

export default function ModelConfigPanel({ onConfigUpdate }: ModelConfigPanelProps) {
  const { t } = useTranslation();
  const { showToast } = useToast();
  const [asrApi, setAsrApi] = useState<AsrApiConfig>(DEFAULT_ASR);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);

  const [last, setLast] = useState<['live' | 'http' | 'recovery', number, string] | null>(null);
  const supported = ['https://api.openai.com/v1', 'https://api.openai.com/v1/audio/transcriptions']
    .includes(asrApi.baseUrl.trim().replace(/\/+$/, '')) && !!asrApi.apiKey?.trim();
  const refreshAttempt = () => {
    void invoke<typeof last>('get_last_realtime_attempt').then(setLast).catch(() => setLast(null));
  };

  useEffect(() => {
    refreshAttempt();
    loadConfig()
      .then((config) => {
        setAsrApi({
          ...DEFAULT_ASR,
          ...config.asrApi,
          enabled: true,
        });
      })
      .catch((error) => log.error(`Failed to load Cloud ASR config: ${error}`))
      .finally(() => setLoading(false));
  }, []);

  const handleSave = async () => {
    setSaving(true);
    try {
      const config = await loadConfig();
      const next = {
        ...config,
        asrApi: {
          ...asrApi,
          enabled: true,
          baseUrl: asrApi.baseUrl.trim(),
          realtime: supported && !!asrApi.realtime,
          model: asrApi.model.trim(),
          apiKey: asrApi.apiKey?.trim() || '',
          timeoutSecs: Math.max(10, Number(asrApi.timeoutSecs) || 120),
        },
      };
      await saveConfig(next);
      setAsrApi(next.asrApi);
      onConfigUpdate?.();
      showToast({ type: 'success', title: t('common.saved') });
    } catch (error) {
      log.error(`Failed to save Cloud ASR config: ${error}`);
      showToast({
        type: 'error',
        title: t('common.error'),
        description: String(error),
      });
    } finally {
      setSaving(false);
    }
  };

  if (loading) {
    return <div className="min-h-[320px] flex items-center justify-center text-sm text-gray-400">{t('common.loading')}</div>;
  }

  return (
    <div className="max-w-3xl mx-auto space-y-6">
      <div>
        <div className="text-xs font-semibold tracking-[0.18em] text-gray-400 uppercase">CLOUD ASR</div>
        <h1 className="mt-2 text-xl font-semibold text-gray-900">{t('modelConfig.apiAsrTitle')}</h1>
        <p className="mt-1 text-sm text-gray-500">{t('modelConfig.apiAsrSubtitle')}</p>
      </div>

      <div className="rounded-2xl border border-gray-200 bg-white p-5 space-y-5">
        <div className="flex items-center gap-3 rounded-xl bg-emerald-50 px-4 py-3">
          <span className="h-2.5 w-2.5 rounded-full bg-emerald-500" />
          <div className="text-sm text-emerald-800">
            {t('personalHome.cloudOnlyNote')}
          </div>
        </div>

        <label className="block text-sm font-medium text-gray-700">
          {t('modelConfig.apiAsrBaseUrl')}
          <input
            value={asrApi.baseUrl}
            onChange={(event) => setAsrApi({ ...asrApi, baseUrl: event.target.value })}
            className="mt-2 w-full rounded-xl border border-gray-200 px-3 py-2.5 text-sm text-gray-900 focus:border-gray-400 focus:outline-none"
            placeholder="https://api.openai.com/v1"
          />
        </label>

        <label className="block text-sm font-medium text-gray-700">
          {t('modelConfig.apiAsrModel')}
          <input
            value={asrApi.model}
            onChange={(event) => setAsrApi({ ...asrApi, model: event.target.value })}
            className="mt-2 w-full rounded-xl border border-gray-200 px-3 py-2.5 text-sm text-gray-900 focus:border-gray-400 focus:outline-none"
            placeholder="gpt-transcribe"
          />
        </label>

        <label className="block text-sm font-medium text-gray-700">
          {t('modelConfig.apiAsrKey')}
          <input
            type="password"
            value={asrApi.apiKey || ''}
            onChange={(event) => setAsrApi({ ...asrApi, apiKey: event.target.value })}
            className="mt-2 w-full rounded-xl border border-gray-200 px-3 py-2.5 text-sm text-gray-900 focus:border-gray-400 focus:outline-none"
            placeholder="sk-..."
            autoComplete="off"
          />
        </label>

        <label className="block text-sm font-medium text-gray-700">
          {t('modelConfig.apiAsrTimeout')}
          <input
            type="number"
            min={10}
            max={600}
            value={asrApi.timeoutSecs}
            onChange={(event) => setAsrApi({ ...asrApi, timeoutSecs: Number(event.target.value) })}
            className="mt-2 w-40 rounded-xl border border-gray-200 px-3 py-2.5 text-sm text-gray-900 focus:border-gray-400 focus:outline-none"
          />
        </label>

        <div className="space-y-2 rounded-xl border border-gray-200 px-4 py-3">
          <label className="flex items-center gap-2 text-sm font-medium text-gray-900">
            <input
              type="checkbox"
              className="h-4 w-4 accent-emerald-700"
              checked={supported && !!asrApi.realtime}
              disabled={!supported}
              onChange={(event) => setAsrApi({ ...asrApi, realtime: event.target.checked })}
            />
            {t('modelConfig.realtimeTitle')}
          </label>
          <p className="text-xs leading-5 text-gray-600">
            {t(supported ? 'modelConfig.realtimeInfo' : 'modelConfig.realtimeUnavailable')}
          </p>
          {supported && asrApi.realtime && (
            <>
              <p className="text-xs leading-5 text-amber-800">{t('modelConfig.realtimePrivacy')}</p>
              <div className="flex items-center justify-between gap-3 border-t border-gray-100 pt-2 text-xs">
                <span role="status" className={last && last[0] !== 'live' ? 'text-amber-800' : 'text-gray-600'}>
                  {last ? t('modelConfig.lastAttempt', {
                    status: t(`modelConfig.lastMode.${last[0]}`), ms: last[1],
                  }) + (last[2] === 'ok' ? '' : ` (${last[2]})`) : t('modelConfig.realtimeTest')}
                </span>
                <button type="button" className="shrink-0 font-medium text-emerald-800 underline" onClick={refreshAttempt}>
                  {t('modelConfig.refreshAttempt')}
                </button>
              </div>
            </>
          )}
        </div>

        <div className="pt-2 flex justify-end">
          <button
            type="button"
            onClick={handleSave}
            disabled={saving || !asrApi.baseUrl.trim() || !asrApi.model.trim()}
            className="rounded-xl bg-gray-900 px-5 py-2.5 text-sm font-semibold text-white hover:bg-gray-800 disabled:opacity-40"
          >
            {saving ? t('common.saving') : t('common.save')}
          </button>
        </div>
      </div>
    </div>
  );
}
