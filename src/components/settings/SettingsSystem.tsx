import { useState, useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import { openUrl } from '@tauri-apps/plugin-opener';
import { CODEX_RELEASES_URL } from '../../services/distribution';
import { enableAutostart, disableAutostart } from '../../services/autostart';
import { getMicrophones, requestMicrophonePermission } from '../../services/audio';
import { invoke } from '../../utils/tauri';
import { createLogger } from '../../services/log';
import type { AppConfig, MicrophoneDevice, PreviewHeight } from '../../types';
import Select from '../ui/Select';

type OutputScript = 'zh-CN' | 'zh-TW';

// 创建日志记录器
const log = createLogger('SettingsSystem');

interface SettingsSystemProps {
  config: AppConfig;
  onSave: (config: AppConfig) => void;
}

export default function SettingsSystem({ config, onSave }: SettingsSystemProps) {
  const { t, i18n } = useTranslation();
  const [autostartEnabled, setAutostartEnabled] = useState<boolean>(config.autoStart ?? true);
  const [minimizeToTray, setMinimizeToTray] = useState<boolean>(config.minimizeToTrayOnStartup ?? true);
  const [checkUpdates, setCheckUpdates] = useState<boolean>(config.checkUpdates ?? false);
  const [recordingSoundCues, setRecordingSoundCues] = useState<boolean>(config.recordingSoundCues ?? true);
  const [previewHeight, setPreviewHeight] = useState<PreviewHeight>(config.previewHeight ?? 'low');
  const [outputScript, setOutputScript] = useState<OutputScript>((config.outputScript as OutputScript) ?? 'zh-CN');
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [diagnosticCopied, setDiagnosticCopied] = useState(false);
  const [rapid, setRapid] = useState<boolean | null>(null);
  const [changingRapid, setChangingRapid] = useState(false);
  const changeRapid = async (enabled: boolean) => {
    setChangingRapid(true);
    try {
      setRapid(await invoke<boolean>('rapid_recording', { enabled }));
    } catch (e) {
      setError(String(e));
    } finally {
      setChangingRapid(false);
    }
  };

  // Microphone state
  const [microphones, setMicrophones] = useState<MicrophoneDevice[]>([]);
  const [selectedMic, setSelectedMic] = useState<string>(config.defaultMicrophone || '');
  const [micLoading, setMicLoading] = useState(true);

  // Log directory state
  const [logDir, setLogDir] = useState<string>('');

  // Sync state when config changes
  useEffect(() => {
    setAutostartEnabled(config.autoStart ?? true);
    setMinimizeToTray(config.minimizeToTrayOnStartup ?? true);
    setCheckUpdates(config.checkUpdates ?? false);
    setRecordingSoundCues(config.recordingSoundCues ?? true);
    setPreviewHeight(config.previewHeight ?? 'low');
    setSelectedMic(config.defaultMicrophone || '');
    setOutputScript(config.outputScript ?? 'zh-CN');
    setLoading(false);
  }, [config.autoStart, config.minimizeToTrayOnStartup, config.checkUpdates, config.recordingSoundCues, config.previewHeight, config.defaultMicrophone, config.outputScript]);

  // Load microphones and log dir on mount
  useEffect(() => {
    loadMicrophones();
    loadLogDir();
    void invoke<boolean>('rapid_recording').then(setRapid).catch(() => setRapid(null));
  }, []);

  const loadMicrophones = async () => {
    setMicLoading(true);
    try {
      const granted = await requestMicrophonePermission();
      if (granted) {
        const devices = await getMicrophones();
        setMicrophones(devices);
      }
    } catch (err) {
      log.error(`Failed to load microphones: ${err}`);
    } finally {
      setMicLoading(false);
    }
  };

  const loadLogDir = async () => {
    try {
      const dir = await invoke<string>('get_log_dir_path');
      setLogDir(dir);
    } catch (err) {
      log.error(`Failed to get log directory: ${err}`);
    }
  };

  const handleOpenLogDir = async () => {
    try {
      await invoke('open_log_dir');
    } catch (err) {
      log.error(`Failed to open log directory: ${err}`);
      setError(t('settings.system.openLogDirError'));
    }
  };

  const handleCopyRecordingDiagnostic = async () => {
    try {
      const diagnostic = await invoke<{
        timestamp: string;
        stage: string;
        sceneId?: string | null;
        message: string;
        timings?: Record<string, number>;
      }>('get_recording_diagnostic');
      const timingLines = Object.entries(diagnostic.timings ?? {})
        .sort(([a], [b]) => a.localeCompare(b))
        .map(([label, duration]) => `timing.${label}: ${duration}ms`);
      const text = [
        `Voconly recording diagnostic`,
        `timestamp: ${diagnostic.timestamp}`,
        `stage: ${diagnostic.stage}`,
        `scene: ${diagnostic.sceneId || '-'}`,
        `message: ${diagnostic.message}`,
        ...timingLines,
      ].join('\n');
      await navigator.clipboard.writeText(text);
      setDiagnosticCopied(true);
      window.setTimeout(() => setDiagnosticCopied(false), 1800);
    } catch (err) {
      log.error(`Failed to copy recording diagnostic: ${err}`);
      setError(String(err));
    }
  };

  const handleAutostartToggle = async (enabled: boolean) => {
    setSaving(true);
    setError(null);

    try {
      if (enabled) {
        await enableAutostart();
      } else {
        await disableAutostart();
      }

      setAutostartEnabled(enabled);

      // Save to config
      const newConfig = { ...config, autoStart: enabled };
      onSave(newConfig);
    } catch (err) {
      log.error(`Failed to toggle autostart: ${err}`);
      setError(t('settings.system.setAutostartError'));
      // Revert the state on error
      setAutostartEnabled(!enabled);
    } finally {
      setSaving(false);
    }
  };

  const handleMinimizeToTrayToggle = (enabled: boolean) => {
    setMinimizeToTray(enabled);
    const newConfig = { ...config, minimizeToTrayOnStartup: enabled };
    onSave(newConfig);
  };

  const handleCheckUpdatesToggle = (enabled: boolean) => {
    setCheckUpdates(enabled);
    const newConfig = { ...config, checkUpdates: enabled };
    onSave(newConfig);
  };

  const handleRecordingSoundCuesToggle = (enabled: boolean) => {
    setRecordingSoundCues(enabled);
    const newConfig = { ...config, recordingSoundCues: enabled };
    onSave(newConfig);
  };

  const handlePreviewHeightChange = (height: PreviewHeight) => {
    console.log(`[设置] 预览高度变更为: ${height}`);
    setPreviewHeight(height);
    // 同时保存到 localStorage，让 FloatPanelApp 实时读取
    try {
      localStorage.setItem('voconly-preview-height', height);
      console.log(`[设置] 已保存到 localStorage: voconly-preview-height = ${height}`);
      // 验证是否保存成功
      const saved = localStorage.getItem('voconly-preview-height');
      console.log(`[设置] 验证 localStorage 读取: ${saved}`);
    } catch (e) {
      console.error(`[设置] 保存到 localStorage 失败: ${e}`);
    }
    const newConfig = { ...config, previewHeight: height };
    onSave(newConfig);
  };

  const handleMicrophoneChange = (deviceId: string) => {
    setSelectedMic(deviceId);
    const newConfig = { ...config, defaultMicrophone: deviceId };
    onSave(newConfig);
  };

  const handleOutputScriptChange = (script: OutputScript) => {
    setOutputScript(script);
    const newConfig = { ...config, outputScript: script };
    onSave(newConfig);
  };

  // Render loading state
  if (loading) {
    return (
      <div className="flex flex-col items-center justify-center py-12">
        <div className="w-8 h-8 border-2 border-amber-500 border-t-transparent rounded-full animate-spin mb-4"></div>
        <p className="text-gray-500">{t('settings.system.loadingSystem')}</p>
      </div>
    );
  }

  return (
    <div>
      {/* Header */}
      <div className="mb-6">
        <h2 className="text-xl font-semibold text-gray-900">{t('settings.system.title')}</h2>
        <p className="text-sm text-gray-500 mt-1">{t('settings.system.subtitle')}</p>
      </div>

      {/* Error message */}
      {error && (
        <div className="mb-6 p-4 bg-red-50 border border-red-200 rounded-xl text-red-600 text-sm">
          {error}
        </div>
      )}

      {/* Settings list */}
      <div className="space-y-2">
        {/* Auto-start setting */}
        <div className={`flex items-center justify-between p-3 rounded-xl border border-gray-100 transition-all duration-200 ${
          autostartEnabled ? 'bg-gray-100' : 'bg-white hover:bg-gray-50'
        }`}>
          <div className="flex items-center">
            <div className="w-8 h-8 bg-gray-100 rounded-lg flex items-center justify-center mr-3">
              <svg className={`w-4 h-4 ${autostartEnabled ? 'text-gray-900' : 'text-gray-500'}`} fill="none" stroke="currentColor" viewBox="0 0 24 24">
                <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M12 8v4l3 3m6-3a9 9 0 11-18 0 9 9 0 0118 0z" />
              </svg>
            </div>
            <div>
              <p className="font-semibold text-sm text-gray-900">{t('settings.system.autostart')}</p>
              <p className="text-xs text-gray-500">{t('settings.system.autostartDesc')}</p>
            </div>
          </div>
          <button
            onClick={() => handleAutostartToggle(!autostartEnabled)}
            disabled={saving}
            className={`relative inline-flex h-6 w-11 items-center rounded-full transition-colors focus:outline-none focus:ring-2 focus:ring-gray-700 focus:ring-offset-2 ${
              autostartEnabled ? 'bg-gray-700' : 'bg-gray-200'
            } ${saving ? 'opacity-50 cursor-not-allowed' : 'cursor-pointer'}`}
          >
            <span
              className={`inline-block h-4 w-4 transform rounded-full bg-white transition-transform ${
                autostartEnabled ? 'translate-x-6' : 'translate-x-1'
              }`}
            />
          </button>
        </div>

        {/* Minimize to tray on startup setting */}
        <div className={`flex items-center justify-between p-3 rounded-xl border border-gray-100 transition-all duration-200 ${
          minimizeToTray ? 'bg-gray-100' : 'bg-white hover:bg-gray-50'
        }`}>
          <div className="flex items-center">
            <div className="w-8 h-8 bg-gray-100 rounded-lg flex items-center justify-center mr-3">
              <svg className={`w-4 h-4 ${minimizeToTray ? 'text-gray-900' : 'text-gray-500'}`} fill="none" stroke="currentColor" viewBox="0 0 24 24">
                <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M20 12H4" />
              </svg>
            </div>
            <div>
              <p className="font-semibold text-sm text-gray-900">{t('settings.system.minimizeToTray')}</p>
              <p className="text-xs text-gray-500">{t('settings.system.minimizeToTrayDesc')}</p>
            </div>
          </div>
          <button
            onClick={() => handleMinimizeToTrayToggle(!minimizeToTray)}
            className={`relative inline-flex h-6 w-11 items-center rounded-full transition-colors focus:outline-none focus:ring-2 focus:ring-gray-700 focus:ring-offset-2 ${
              minimizeToTray ? 'bg-gray-700' : 'bg-gray-200'
            } cursor-pointer`}
          >
            <span
              className={`inline-block h-4 w-4 transform rounded-full bg-white transition-transform ${
                minimizeToTray ? 'translate-x-6' : 'translate-x-1'
              }`}
            />
          </button>
        </div>

        {/* Language setting */}
        <div className="flex items-center justify-between p-3 rounded-xl border border-gray-100 bg-white hover:bg-gray-50 transition-all duration-200">
          <div className="flex items-center">
            <div className="w-8 h-8 bg-gray-100 rounded-lg flex items-center justify-center mr-3">
              <svg className="w-4 h-4 text-gray-500" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M3 5h12M9 3v2m1.048 9.5A18.022 18.022 0 016.412 9m6.088 9h7M11 21l5-10 5 10M12.751 5C11.783 10.77 8.07 15.61 3 18.129" />
              </svg>
            </div>
            <div>
              <p className="font-semibold text-sm text-gray-900">{t('settings.system.language')}</p>
              <p className="text-xs text-gray-500">{t('settings.system.languageDesc')}</p>
            </div>
          </div>
          <Select
            value={i18n.language}
            onChange={(value) => i18n.changeLanguage(value)}
            size="small"
            options={[
              { id: 'zh', name: t('settings.system.languageZh') },
              { id: 'en', name: t('settings.system.languageEn') },
            ]}
          />
        </div>

        {/* Output Script setting - only show when UI language is Chinese */}
        {i18n.language === 'zh' && (
          <div className="flex items-center justify-between p-3 rounded-xl border border-gray-100 bg-white hover:bg-gray-50 transition-all duration-200">
            <div className="flex items-center">
              <div className="w-8 h-8 bg-gray-100 rounded-lg flex items-center justify-center mr-3">
                <svg className="w-4 h-4 text-gray-500" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                  <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M9 12h6m-6 4h6m2 5H7a2 2 0 01-2-2V5a2 2 0 012-2h5.586a1 1 0 01.707.293l5.414 5.414a1 1 0 01.293.707V19a2 2 0 01-2 2z" />
                </svg>
              </div>
              <div>
                <p className="font-semibold text-sm text-gray-900">{t('settings.system.outputScript')}</p>
                <p className="text-xs text-gray-500">{t('settings.system.outputScriptDesc')}</p>
              </div>
            </div>
            <Select
              value={outputScript}
              onChange={(value) => handleOutputScriptChange(value as OutputScript)}
              size="small"
              options={[
                { id: 'zh-CN', name: t('settings.system.outputScriptZhCN') },
                { id: 'zh-TW', name: t('settings.system.outputScriptZhTW') },
              ]}
            />
          </div>
        )}

        {/* Check updates setting */}
        {CODEX_RELEASES_URL ? (
          <div className="flex items-center justify-between gap-3 p-3 rounded-xl border border-gray-100 bg-gray-50">
            <div>
              <p className="font-semibold text-sm text-gray-900">{t('settings.about.update')}</p>
              <p className="text-xs text-gray-500">{t('settings.about.codexReleaseHint')}</p>
            </div>
            <button
              onClick={() => {
                if (CODEX_RELEASES_URL) {
                  openUrl(CODEX_RELEASES_URL).catch(err => log.error(`Failed to open releases: ${err}`));
                }
              }}
              className="shrink-0 rounded-lg bg-gray-900 px-3 py-1.5 text-xs font-medium text-white hover:bg-gray-800"
            >
              {t('settings.about.openReleases')}
            </button>
          </div>
        ) : (
        <div className={`flex items-center justify-between p-3 rounded-xl border border-gray-100 transition-all duration-200 ${
          checkUpdates ? 'bg-gray-100' : 'bg-white hover:bg-gray-50'
        }`}>
          <div className="flex items-center">
            <div className="w-8 h-8 bg-gray-100 rounded-lg flex items-center justify-center mr-3">
              <svg className={`w-4 h-4 ${checkUpdates ? 'text-gray-900' : 'text-gray-500'}`} fill="none" stroke="currentColor" viewBox="0 0 24 24">
                <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M4 4v5h.582m15.356 2A8.001 8.001 0 004.582 9m0 0H9m11 11v-5h-.581m0 0a8.003 8.003 0 01-15.357-2m15.357 2H15" />
              </svg>
            </div>
            <div>
              <p className="font-semibold text-sm text-gray-900">{t('settings.system.checkUpdates')}</p>
              <p className="text-xs text-gray-500">{t('settings.system.checkUpdatesDesc')}</p>
            </div>
          </div>
          <button
            onClick={() => handleCheckUpdatesToggle(!checkUpdates)}
            className={`relative inline-flex h-6 w-11 items-center rounded-full transition-colors focus:outline-none focus:ring-2 focus:ring-gray-700 focus:ring-offset-2 ${
              checkUpdates ? 'bg-gray-700' : 'bg-gray-200'
            } cursor-pointer`}
          >
            <span
              className={`inline-block h-4 w-4 transform rounded-full bg-white transition-transform ${
                checkUpdates ? 'translate-x-6' : 'translate-x-1'
              }`}
            />
          </button>
        </div>
        )}

        {typeof rapid === 'boolean' && (
          <label className="flex items-center justify-between gap-4 p-4 rounded-xl hover:bg-gray-50 cursor-pointer">
            <span>
              <span className="block font-semibold text-sm text-gray-900">{t('settings.system.rapid')}</span>
              <span className="block text-xs text-gray-600">{t('settings.system.rapidHint')}</span>
            </span>
            <input type="checkbox" className="w-5 h-5 shrink-0 accent-gray-800"
              disabled={changingRapid} checked={rapid} onChange={event => void changeRapid(event.target.checked)} />
          </label>
        )}

        {/* Recording sound cues */}
        <div className={`flex items-center justify-between p-3 rounded-xl border border-gray-100 transition-all duration-200 ${
          recordingSoundCues ? 'bg-gray-100' : 'bg-white hover:bg-gray-50'
        }`}>
          <div className="flex items-center">
            <div className="w-8 h-8 bg-gray-100 rounded-lg flex items-center justify-center mr-3">
              <svg className={`w-4 h-4 ${recordingSoundCues ? 'text-gray-900' : 'text-gray-500'}`} fill="none" stroke="currentColor" viewBox="0 0 24 24">
                <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M11 5L6 9H2v6h4l5 4V5zm4.5 3.5a5 5 0 010 7M18 6a8 8 0 010 12" />
              </svg>
            </div>
            <div>
              <p className="font-semibold text-sm text-gray-900">{t('settings.system.recordingSoundCues')}</p>
              <p className="text-xs text-gray-500">{t('settings.system.recordingSoundCuesDesc')}</p>
            </div>
          </div>
          <button
            onClick={() => handleRecordingSoundCuesToggle(!recordingSoundCues)}
            className={`relative inline-flex h-6 w-11 items-center rounded-full transition-colors focus:outline-none focus:ring-2 focus:ring-gray-700 focus:ring-offset-2 ${
              recordingSoundCues ? 'bg-gray-700' : 'bg-gray-200'
            } cursor-pointer`}
          >
            <span className={`inline-block h-4 w-4 transform rounded-full bg-white transition-transform ${
              recordingSoundCues ? 'translate-x-6' : 'translate-x-1'
            }`} />
          </button>
        </div>

        {/* Preview height setting */}
        <div className="flex items-center justify-between p-3 rounded-xl border border-gray-100 bg-white hover:bg-gray-50 transition-all duration-200">
          <div className="flex items-center">
            <div className="w-8 h-8 bg-gray-100 rounded-lg flex items-center justify-center mr-3">
              <svg className="w-4 h-4 text-gray-500" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M4 6h16M4 12h16M4 18h7" />
              </svg>
            </div>
            <div>
              <p className="font-semibold text-sm text-gray-900">{t('settings.system.previewHeight')}</p>
              <p className="text-xs text-gray-500">{t('settings.system.previewHeightDesc')}</p>
            </div>
          </div>
          <Select
            value={previewHeight}
            onChange={(value) => handlePreviewHeightChange(value as PreviewHeight)}
            size="small"
            options={[
              { id: 'high', name: t('settings.system.previewHeightHigh') },
              { id: 'medium', name: t('settings.system.previewHeightMedium') },
              { id: 'low', name: t('settings.system.previewHeightLow') },
            ]}
          />
        </div>

        {/* Microphone setting */}
        <div className="flex items-center justify-between p-3 rounded-xl border border-gray-100 bg-white hover:bg-gray-50 transition-all duration-200">
          <div className="flex items-center">
            <div className="w-8 h-8 bg-gray-100 rounded-lg flex items-center justify-center mr-3">
              <svg className="w-4 h-4 text-gray-500" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M19 11a7 7 0 01-7 7m0 0a7 7 0 01-7-7m7 7v4m0 0H8m4 0h4m-4-8a3 3 0 01-3-3V5a3 3 0 116 0v6a3 3 0 01-3 3z" />
              </svg>
            </div>
            <div>
              <p className="font-semibold text-sm text-gray-900">{t('settings.system.defaultMic')}</p>
              <p className="text-xs text-gray-500">{t('settings.system.defaultMicDesc')}</p>
            </div>
          </div>
          <Select
            value={selectedMic}
            onChange={(value) => handleMicrophoneChange(value)}
            disabled={micLoading}
            size="small"
            options={[
              { id: '', name: t('settings.system.autoMic') },
              ...microphones.map((mic) => ({
                id: mic.deviceId,
                name: mic.label,
              })),
            ]}
          />
        </div>


        {/* Open log directory */}
        <div className="flex items-center justify-between p-3 rounded-xl border border-gray-100 bg-white hover:bg-gray-50 transition-all duration-200">
          <div className="flex items-center min-w-0 flex-1">
            <div className="w-8 h-8 bg-gray-100 rounded-lg flex items-center justify-center mr-3 flex-shrink-0">
              <svg className="w-4 h-4 text-gray-500" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M3 7v10a2 2 0 002 2h14a2 2 0 002-2V9a2 2 0 00-2-2h-6l-2-2H5a2 2 0 00-2 2z" />
              </svg>
            </div>
            <div className="min-w-0">
              <p className="font-semibold text-sm text-gray-900">{t('settings.system.logDirectory')}</p>
              <p className="text-xs text-gray-500 truncate" title={logDir}>{logDir || t('common.loading')}</p>
            </div>
          </div>
          <button
            onClick={handleOpenLogDir}
            className="px-3 py-1.5 bg-gray-100 hover:bg-gray-200 border-0 rounded-lg text-xs font-medium text-gray-900 focus:ring-2 focus:ring-gray-900 cursor-pointer transition-colors flex-shrink-0 ml-3"
          >
            {t('settings.system.openDirectory')}
          </button>
        </div>

      </div>

      <div className="mt-6 flex items-center justify-between p-4 rounded-xl border border-gray-200 bg-white">
        <div>
          <p className="font-semibold text-sm text-gray-900">{t('settings.system.recordingDiagnostic')}</p>
          <p className="text-xs text-gray-500 mt-1">{t('settings.system.recordingDiagnosticDesc')}</p>
        </div>
        <button
          type="button"
          onClick={handleCopyRecordingDiagnostic}
          className="px-3 py-2 bg-gray-900 hover:bg-gray-800 rounded-lg text-xs font-semibold text-white transition-colors"
        >
          {diagnosticCopied ? t('settings.system.diagnosticCopied') : t('settings.system.copyDiagnostic')}
        </button>
      </div>

      {/* Info card */}
      <div className="mt-6 p-4 bg-gray-100 border border-gray-200 rounded-xl">
        <div className="flex items-start">
          <div className="flex-shrink-0">
            <svg className="w-5 h-5 text-gray-500 mt-0.5" fill="none" stroke="currentColor" viewBox="0 0 24 24">
              <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M13 16h-1v-4h-1m1-4h.01M21 12a9 9 0 11-18 0 9 9 0 0118 0z" />
            </svg>
          </div>
          <div className="ml-3">
            <p className="text-sm text-gray-700">
              {t('settings.system.autostartTip')}
            </p>
          </div>
        </div>
      </div>
    </div>
  );
}
