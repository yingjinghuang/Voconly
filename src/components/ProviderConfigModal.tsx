import { useState, useCallback, useEffect, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import type { LlmProviderInstance, ProviderWithConfig } from '../types';
import {
  checkProviderConnection,
  fetchProviderModels,
  startCodexChatgptLogin,
  testCodexPolishing,
} from '../services/llm';
import { checkCodex, codexProblem, recordCodexResult, useCodexHealth, type CodexResult } from '../services/codexHealth';
import { openUrl } from '@tauri-apps/plugin-opener';
import { createLogger } from '../services/log';
import Select from './ui/Select';
import CodexComparison from './CodexComparison';
import UaiConfigModal from './UaiConfigModal';
import type { UaiCredentials } from '../services/llm';

const log = createLogger('ProviderConfigModal');

export interface ProviderConfigModalProps {
  provider: ProviderWithConfig;
  onClose: () => void;
  onSave: (providerId: string, instance: LlmProviderInstance, credentials?: UaiCredentials) => Promise<void>;
}

export default function ProviderConfigModal(props: ProviderConfigModalProps) {
  if (props.provider.meta.id === 'uai') return <UaiConfigModal {...props} />;
  return <StandardProviderConfigModal {...props} />;
}

function StandardProviderConfigModal({
  provider,
  onClose,
  onSave,
}: ProviderConfigModalProps) {
  const { t } = useTranslation();
  const meta = provider.meta;
  const existingInstance = provider.instance;
  const isOllama = meta.id === 'ollama';
  const isCodex = meta.id === 'codex';

  // 是否已配置
  // - ollama: 只需要有 defaultModel（不需要 apiKey，因为是本地部署）
  // - 其他云端 provider: 需要有 apiKey 和 defaultModel
  const isConfigured = (isOllama || isCodex)
    ? !!existingInstance?.defaultModel
    : !!(existingInstance?.apiKey && existingInstance?.defaultModel);

  // Form state
  const [apiKey, setApiKey] = useState(existingInstance?.apiKey || '');
  const [baseUrl, setBaseUrl] = useState(existingInstance?.baseUrl || meta.baseUrl || '');
  const [selectedModel, setSelectedModel] = useState(existingInstance?.defaultModel || '');

  // Ollama 特有配置
  const [keepAlive, setKeepAlive] = useState(existingInstance?.keepAlive || '5m');
  const [contextLimit, setContextLimit] = useState(
    existingInstance?.contextLimit?.toString() || '4096'
  );

  // UI state
  const [testing, setTesting] = useState(false);
  const [testResult, setTestResult] = useState<'success' | 'error' | null>(isConfigured && !isCodex ? 'success' : null);
  const [testError, setTestError] = useState<string | null>(null);
  const [availableModels, setAvailableModels] = useState<string[]>(
    existingInstance?.defaultModel ? [existingInstance.defaultModel] : []
  );
  const [saving, setSaving] = useState(false);
  const [codexLoggingIn, setCodexLoggingIn] = useState(false);
  const [probe, setProbe] = useState<CodexResult | null>(null);
  const checking = useCodexHealth(state => isCodex && !!state.checking);
  const lastResult = useCodexHealth(state => state.results.get(selectedModel));
  const passed = probe !== null && probe === lastResult && probe.model === selectedModel && !probe.problem;
  const connectionInFlight = useRef(false);
  const mounted = useRef(true);

  useEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; };
  }, []);

  // A previous test, model selection or login must never authorize a later save.
  useEffect(() => {
    if (!passed) return;
    const timer = window.setTimeout(() => setProbe(null), 60_000);
    return () => window.clearTimeout(timer);
  }, [passed, probe]);

  // API key validation error
  const [apiKeyError, setApiKeyError] = useState<string | null>(null);

  // 是否正在自动连接（首次进入时）
  const [autoConnecting, setAutoConnecting] = useState(false);

  // 高级设置展开状态（默认收起）
  const [advancedExpanded, setAdvancedExpanded] = useState(false);

  // API Key 是否被修改（用于判断是否进入"新配置"流程）
  const [isApiKeyDirty, setIsApiKeyDirty] = useState(false);

  // 已配置时，自动加载模型列表
  useEffect(() => {
    if (isConfigured) {
      // A saved model does not prove that the local Codex runtime is signed in.
      if (isCodex) {
        handleConnect();
      } else {
        loadModelsFromProvider();
      }
    }
  }, [isConfigured, isOllama, isCodex]);

  // 对于无需 API key 的本地 Provider，首次进入时自动尝试连接
  useEffect(() => {
    if ((isOllama || isCodex) && !isConfigured && !testResult && !autoConnecting && !testing && !codexLoggingIn) {
      // 自动尝试连接
      setAutoConnecting(true);
      handleConnect().finally(() => {
        setAutoConnecting(false);
      });
    }
  }, [isOllama, isCodex, isConfigured, testResult, autoConnecting, testing, codexLoggingIn]);

  // 从 Provider 加载模型列表
  const loadModelsFromProvider = async () => {
    // Ollama/Codex 不需要 apiKey，其他 provider 需要
    if (!isOllama && !isCodex && !existingInstance?.apiKey) return;

    setTesting(true);
    try {
      const models = await fetchProviderModels(
        meta.id,
        meta.baseUrl,
        (isOllama || isCodex) ? undefined : existingInstance?.apiKey
      );
      if (models && models.length > 0) {
        setAvailableModels(models);
      }
    } catch (err) {
      log.error(`Failed to load models: ${err}`);
    } finally {
      setTesting(false);
    }
  };

  // Validate API key format (for HTTP-based providers)
  const validateApiKey = useCallback((key: string): string | null => {
    if (!key.trim()) return null;

    switch (meta.id) {
      case 'openai':
        if (!key.startsWith('sk-')) {
          return t('provider.openaiKeyFormat');
        }
        break;
      case 'deepseek':
        if (!key.startsWith('sk-')) {
          return t('provider.deepseekKeyFormat');
        }
        break;
      case 'gemini':
        if (!key.match(/^AIza[A-Za-z0-9_-]{35}$/)) {
          return t('provider.geminiKeyFormat');
        }
        break;
    }
    return null;
  }, [meta.id, t]);

  // Handle API key change
  const handleApiKeyChange = (value: string) => {
    setApiKey(value);
    setTestResult(null);
    setTestError(null);
    setAvailableModels([]);
    setSelectedModel('');
    const error = validateApiKey(value);
    setApiKeyError(error);
    // 标记 API Key 已修改，进入"新配置"流程
    setIsApiKeyDirty(true);
  };

  const connectionError = (error: unknown) => {
    if (!mounted.current) return;
    setTestResult('error');
    if (!isCodex) {
      setTestError(error instanceof Error ? error.message : String(error));
      return;
    }
    const problem = codexProblem(error);
    setTestError(t(`codexCheck.errors.${problem}`));
    if (selectedModel) recordCodexResult({ model: selectedModel, problem });
  };

  const showModels = (models: string[]) => {
    if (isCodex && !models.length) {
      connectionError('Codex returned no available models');
      return;
    }
    setTestResult('success');
    setAvailableModels(models);
    // Never quietly substitute another model when a saved one disappears.
    if (isCodex && selectedModel && !models.includes(selectedModel)) {
      recordCodexResult({ model: selectedModel, problem: 'model' });
    } else if (!selectedModel && models[0]) {
      setSelectedModel(models[0]);
    }
  };

  // Test connection and fetch models
  const handleConnect = async () => {
    // Validate
    if (meta.requiresApiKey && !apiKey.trim()) {
      setApiKeyError(t('provider.apiKeyRequired'));
      return;
    }

    if (apiKeyError) {
      return;
    }

    if (connectionInFlight.current || codexLoggingIn || saving) return;
    setProbe(null);
    connectionInFlight.current = true;
    setTesting(true);
    setTestResult(null);
    setTestError(null);
    setAvailableModels([]);

    // 使用用户输入的 baseUrl 或默认值
    const baseUrlToUse = meta.allowBaseUrlEdit ? baseUrl : meta.baseUrl;

    try {
      const result = await checkProviderConnection(
        meta.id,
        baseUrlToUse,
        (meta.requiresApiKey || meta.id === 'custom') ? apiKey : undefined
      );

      if (!mounted.current) return;
      if (result.available) {
        showModels(result.models || []);
      } else {
        connectionError(result.error || t('provider.connectionFailed'));
      }
    } catch (err) {
      connectionError(err);
    } finally {
      connectionInFlight.current = false;
      setTesting(false);
    }
  };

  // Start Codex's browser-based ChatGPT login and poll until the app-server
  // observes the authenticated account. No terminal interaction is required.
  const handleCodexLogin = async () => {
    if (connectionInFlight.current || codexLoggingIn || saving) return;
    setProbe(null);
    setCodexLoggingIn(true);
    setTestResult(null);
    setTestError(null);

    try {
      const authUrl = await startCodexChatgptLogin();
      await openUrl(authUrl);

      // The OAuth callback is handled by Codex app-server. Poll its account state
      // for up to one minute so the modal updates automatically after browser login.
      const loginDeadline = Date.now() + 60_000;
      while (mounted.current && Date.now() < loginDeadline) {
        await new Promise((resolve) => setTimeout(resolve, 2000));
        if (!mounted.current) return;
        try {
          const result = await checkProviderConnection(meta.id, meta.baseUrl, undefined);
          if (!mounted.current) return;
          if (result.available) {
            showModels(result.models || []);
            return;
          }
        } catch (error) {
          // Only a missing login merits another poll. Surface other failures now.
          if (codexProblem(error) !== 'login') {
            connectionError(error);
            return;
          }
        }
      }

      if (mounted.current) {
        setTestResult('error');
        setTestError(t('provider.codexSignInPending'));
      }
    } catch (err) {
      connectionError(err);
    } finally {
      setCodexLoggingIn(false);
    }
  };

  // Refresh model list (for already configured providers)
  const handleRefreshModels = async () => {
    if (isCodex) {
      await handleConnect();
      return;
    }
    if (!isOllama && !isCodex && !apiKey.trim()) return;
    await loadModelsFromProvider();
  };

  const canTest = isCodex && testResult === 'success' && availableModels.includes(selectedModel)
    && !testing && !checking && !codexLoggingIn && !saving;

  const runProbe = async () => {
    if (!canTest) return false;
    setProbe(null);
    const result = await checkCodex(selectedModel, testCodexPolishing);
    if (!mounted.current || !result) return false;
    setProbe(result);
    return !result.problem;
  };

  const handleSave = async () => {
    if (!selectedModel || saving) return;
    if (isCodex) {
      if (!canTest) return;
      if (!passed && !(await runProbe())) return;
    }

    setSaving(true);
    try {
      const instance: LlmProviderInstance = {
        metaId: meta.id,
        enabled: true,
        baseUrl: meta.allowBaseUrlEdit ? baseUrl : meta.baseUrl,
        apiKey: apiKey || undefined,
        defaultModel: selectedModel,
        // Ollama 特有配置
        ...(isOllama && {
          keepAlive: keepAlive,
          contextLimit: parseInt(contextLimit) || 4096,
        }),
      };

      await onSave(meta.id, instance);
      // 保存成功后重置状态，表示 API Key 不再是"新修改"状态
      setIsApiKeyDirty(false);
    } catch (err) {
      log.error(`Failed to save: ${err}`);
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="fixed inset-0 z-[70] overflow-y-auto">
      {/* Backdrop */}
      <div
        className="fixed inset-0 bg-black/50 backdrop-blur-sm transition-opacity"
        onClick={onClose}
      />

      {/* Modal */}
      <div className="flex min-h-full items-center justify-center p-4">
        <div className="relative w-full max-w-md bg-white rounded-2xl shadow-xl">
          {/* Header */}
          <div className="flex items-center justify-between px-6 py-4 border-b border-gray-100">
            <div>
              <h3 className="text-base font-semibold text-gray-900">
                {t(isCodex ? 'provider.configure' : 'provider.configureApi', { name: meta.label })}
              </h3>
            </div>
            <button
              onClick={onClose}
              className="p-1 text-gray-400 hover:text-gray-600 hover:bg-gray-100 rounded-lg transition-colors"
            >
              <svg className="w-5 h-5" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M6 18L18 6M6 6l12 12" />
              </svg>
            </button>
          </div>

          {/* Form */}
          <div className="px-6 py-4 space-y-4">
            {isCodex && (
              <p className="rounded-lg bg-gray-50 p-3 text-xs leading-relaxed text-gray-600">
                {t('provider.codexDescription')}
              </p>
            )}
            {/* Base URL - 仅当允许编辑时显示 */}
            {meta.allowBaseUrlEdit && (
              <div>
                <label className="block text-sm font-medium text-gray-700 mb-1">
                  {t('provider.baseUrl')}
                </label>
                <input
                  type="url"
                  value={baseUrl}
                  onChange={(e) => {
                    setBaseUrl(e.target.value);
                    setTestResult(null);
                    setTestError(null);
                    setAvailableModels([]);
                    setSelectedModel('');
                  }}
                  placeholder={meta.id === 'custom' ? 'https://api.example.com/v1' : meta.baseUrl}
                  className="w-full px-3 py-2 bg-gray-50 border border-gray-200 rounded-lg text-sm focus:ring-2 focus:ring-gray-500 focus:border-transparent"
                />
                <p className="mt-1 text-xs text-gray-500">
                  {t('provider.baseUrlHint')}
                </p>
              </div>
            )}

            {/* API Key */}
            {(meta.requiresApiKey || meta.id === 'custom') && (
              <div>
                <label className="block text-sm font-medium text-gray-700 mb-1">
                  {t('provider.apiKey')}
                </label>
                <input
                  type="password"
                  value={apiKey}
                  onChange={(e) => handleApiKeyChange(e.target.value)}
                  placeholder={t('provider.apiKeyPlaceholder')}
                  className="w-full px-3 py-2 bg-gray-50 border border-gray-200 rounded-lg text-sm focus:ring-2 focus:ring-gray-500 focus:border-transparent"
                />
                {apiKeyError && (
                  <p className="mt-1 text-xs text-red-500">{apiKeyError}</p>
                )}
              </div>
            )}

            {/* Loading state for auto-connect */}
            {isCodex && codexLoggingIn && (
              <div role="status" className="space-y-2 rounded-lg bg-gray-50 p-4 text-center">
                <p className="text-sm font-medium text-gray-700">{t('provider.codexWaitingSignIn')}</p>
                <p className="text-xs text-gray-500">{t('provider.codexLoginHint')}</p>
              </div>
            )}
            {(testing || autoConnecting) && !testResult && (
              <div className="flex flex-col items-center justify-center py-8 space-y-3">
                <div className="w-10 h-10 border-4 border-gray-200 border-t-gray-600 rounded-full animate-spin"></div>
                <p className="text-sm text-gray-600">{isCodex ? t('provider.codexStarting') : t('provider.connectingToOllama')}</p>
              </div>
            )}

            {/* Empty state / Connection error for Ollama */}
            {isOllama && testResult === 'error' && !testing && !autoConnecting && (
              <div className="flex flex-col items-center justify-center py-6 space-y-4">
                <svg className="w-6 h-6 text-gray-400" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                  <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M12 9v2m0 4h.01m-6.938 4h13.856c1.54 0 2.502-1.667 1.732-3L13.732 4c-.77-1.333-2.694-1.333-3.464 0L3.34 16c-.77 1.333.192 3 1.732 3z" />
                </svg>
                <div className="text-center space-y-2">
                  <p className="text-sm font-medium text-gray-700">{t('provider.cannotConnectOllama')}</p>
                  <p className="text-xs text-gray-500">{t('provider.ensureOllamaRunning')}</p>
                  <p className="text-xs text-gray-400">{meta.baseUrl}</p>
                </div>
                <button
                  onClick={handleConnect}
                  className="px-4 py-2 bg-gray-900 text-white text-sm font-medium rounded-lg hover:bg-gray-800 transition-colors"
                >
                  {t('provider.retryConnect')}
                </button>
              </div>
            )}

            {/* Codex login / connection recovery */}
            {isCodex && testResult === 'error' && !testing && !autoConnecting && (
              <div className="flex flex-col items-center justify-center py-6 space-y-4">
                <div className="w-10 h-10 rounded-xl bg-gray-100 flex items-center justify-center text-xl">
                  {meta.icon}
                </div>
                <div className="text-center space-y-2 max-w-sm">
                  <p role="alert" className="text-sm text-red-700">
                    {testError}
                  </p>
                </div>
                <div className="flex items-center gap-2">
                  <button
                    onClick={handleCodexLogin}
                    disabled={codexLoggingIn}
                    className="px-4 py-2 bg-gray-900 text-white text-sm font-medium rounded-lg hover:bg-gray-800 disabled:opacity-50"
                  >
                    {codexLoggingIn ? t('provider.codexWaitingSignIn') : t('provider.codexSignIn')}
                  </button>
                  <button
                    onClick={handleConnect}
                    disabled={codexLoggingIn}
                    className="px-4 py-2 text-sm font-medium text-gray-700 border border-gray-200 rounded-lg hover:bg-gray-50 disabled:opacity-50"
                  >
                    {t('provider.retryConnect')}
                  </button>
                </div>
              </div>
            )}

            {/* Model selection - show after successful connection OR if already configured */}
            {testResult === 'success' && (
              <div>
                <div className="flex items-center justify-between mb-1">
                  <label className="block text-sm font-medium text-gray-700">
                    {t('provider.selectModel')}
                  </label>
                  {/* 已配置时显示刷新按钮 */}
                  {(isConfigured || isCodex) && (
                    <button
                      onClick={handleRefreshModels}
                      disabled={testing || checking || saving}
                      className="text-xs text-gray-500 hover:text-gray-700 flex items-center gap-1"
                    >
                      <svg className={`w-3.5 h-3.5 ${testing ? 'animate-spin' : ''}`} fill="none" stroke="currentColor" viewBox="0 0 24 24">
                        <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M4 4v5h.582m15.356 2A8.001 8.001 0 004.582 9m0 0H9m11 11v-5h-.581m0 0a8.003 8.003 0 01-15.357-2m15.357 2H15" />
                      </svg>
                      {t('llmConfig.refreshModels')}
                    </button>
                  )}
                </div>
                {availableModels.length > 0 ? (
                  <Select
                    value={selectedModel}
                    placeholder={t('provider.selectModel')}
                    disabled={checking || saving}
                    onChange={(value) => { setProbe(null); setSelectedModel(value); }}
                    options={availableModels.map((model) => ({
                      id: model,
                      name: model,
                    }))}
                  />
                ) : (
                  <div className="text-sm text-gray-500 py-2">
                    {testing ? t('common.loading') : t('provider.noModelsFound')}
                  </div>
                )}
              </div>
            )}

            {isCodex && testResult === 'success' && (
              <div className="space-y-2 text-xs leading-relaxed">
                <p className="text-gray-500">{t('codexCheck.hint')}</p>
                <div role="status" aria-live="polite">
                  {selectedModel && !availableModels.includes(selectedModel) && (
                    <span className="text-amber-700">{t('codexCheck.missing', { model: selectedModel })}</span>
                  )}
                  {checking && <span className="text-gray-600">{t('codexCheck.checking')}</span>}
                  {passed && <span className="text-emerald-700">{t('codexCheck.passed', { ms: probe.elapsedMs })}</span>}
                  {probe?.problem && (
                    <span className="text-red-700">{t(`codexCheck.errors.${probe.problem}`)}</span>
                  )}
                </div>
                {probe?.problem === 'login' && (
                  <button type="button" className="font-medium underline" onClick={handleCodexLogin}>
                    {t('provider.codexSignIn')}
                  </button>
                )}
                {availableModels.includes(selectedModel) && (
                  <CodexComparison key={selectedModel} selected={selectedModel} models={availableModels} disabled={!canTest} />
                )}
              </div>
            )}

            {/* Ollama 高级配置 */}
            {isOllama && testResult === 'success' && (
              <div className="pt-4 border-t border-gray-100">
                {/* 标题栏 + 展开按钮 */}
                <button
                  onClick={() => setAdvancedExpanded(!advancedExpanded)}
                  className="flex items-center gap-2 w-full text-left"
                >
                  <svg
                    className={`w-4 h-4 text-gray-500 transition-transform ${advancedExpanded ? 'rotate-90' : ''}`}
                    fill="none"
                    stroke="currentColor"
                    viewBox="0 0 24 24"
                  >
                    <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M9 5l7 7-7 7" />
                  </svg>
                  <h4 className="text-sm font-medium text-gray-700">
                    {t('provider.advancedSettings')}
                  </h4>
                </button>

                {/* 配置内容 - 展开时显示 */}
                {advancedExpanded && (
                  <div className="space-y-4 mt-4">
                    {/* Keep Alive 配置 */}
                    <div>
                      <label className="block text-sm font-medium text-gray-700 mb-1">
                        {t('provider.keepAlive')}
                      </label>
                      <Select
                        value={keepAlive}
                        onChange={(value) => setKeepAlive(value)}
                        options={[
                          { id: '0', name: t('provider.keepAliveOptions.immediate') },
                          { id: '2m', name: t('provider.keepAliveOptions.short') },
                          { id: '5m', name: t('provider.keepAliveOptions.medium') },
                          { id: '10m', name: t('provider.keepAliveOptions.long') },
                          { id: '87600h', name: t('provider.keepAliveOptions.always') },
                        ]}
                      />
                      <p className="mt-1 text-xs text-gray-500">
                        {t('provider.keepAliveDescription')}
                      </p>
                    </div>

                    {/* Context Limit 配置 */}
                    <div>
                      <label className="block text-sm font-medium text-gray-700 mb-1">
                        {t('provider.contextLimit')}
                      </label>
                      <input
                        type="number"
                        value={contextLimit}
                        onChange={(e) => setContextLimit(e.target.value)}
                        placeholder="4096"
                        className="w-full px-3 py-2 bg-gray-50 border border-gray-200 rounded-lg text-sm focus:ring-2 focus:ring-gray-500"
                      />
                      <p className="mt-1 text-xs text-gray-500">
                        {t('provider.contextLimitDescription')}
                      </p>
                    </div>
                  </div>
                )}
              </div>
            )}

            {/* Connection error for non-Ollama providers */}
            {!isOllama && !isCodex && testResult === 'error' && (
              <div className="flex items-center gap-2 p-3 rounded-lg bg-red-50">
                <svg className="w-5 h-5 text-red-600" fill="currentColor" viewBox="0 0 20 20">
                  <path fillRule="evenodd" d="M10 18a8 8 0 100-16 8 8 0 000 16zM8.707 7.293a1 1 0 00-1.414 1.414L8.586 10l-1.293 1.293a1 1 0 101.414 1.414L10 11.414l1.293 1.293a1 1 0 001.414-1.414L11.414 10l1.293-1.293a1 1 0 00-1.414-1.414L10 8.586 8.707 7.293z" clipRule="evenodd" />
                </svg>
                <span className="text-sm text-red-700">{testError || t('provider.connectionFailed')}</span>
              </div>
            )}
          </div>

          {/* Actions */}
          <div className="flex items-center justify-end gap-3 px-6 py-4 border-t border-gray-100 bg-gray-50 rounded-b-2xl">
            <button
              onClick={onClose}
              className="px-4 py-2 text-sm font-medium text-gray-700 hover:text-gray-900 hover:bg-gray-100 rounded-lg transition-colors"
            >
              {t('common.cancel')}
            </button>

            {/* 未配置或 API Key 已修改：显示连接按钮 */}
            {!isCodex && (isApiKeyDirty || !isConfigured) && testResult !== 'success' && (
              <button
                onClick={handleConnect}
                disabled={testing || codexLoggingIn || (meta.requiresApiKey && !apiKey.trim())}
                className="px-4 py-2 bg-gray-900 text-white text-sm font-medium rounded-lg hover:bg-gray-800 disabled:opacity-50 disabled:cursor-not-allowed transition-colors"
              >
                {testing ? t('provider.connecting') : t('provider.connect')}
              </button>
            )}
            {isCodex && testResult === 'success' && (
              <button type="button" onClick={runProbe} disabled={!canTest}
                className="text-sm font-medium text-gray-700 hover:text-gray-900 disabled:opacity-50">
                {t(probe ? 'codexCheck.retry' : 'codexCheck.testOnly')}
              </button>
            )}
            {(testResult === 'success' || (!isCodex && !isApiKeyDirty && isConfigured)) && (
              <button
                onClick={handleSave}
                disabled={saving || !selectedModel || (isCodex && !canTest)}
                className="px-4 py-2 bg-gray-900 text-white text-sm font-medium rounded-lg hover:bg-gray-800 disabled:opacity-50 disabled:cursor-not-allowed"
              >
                {t(saving ? 'common.saving' : isCodex && !passed ? 'codexCheck.testAndSave' : 'common.save')}
              </button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
