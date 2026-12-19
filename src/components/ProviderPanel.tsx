import { useState, useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import { Check, GraduationCap, Pencil, Sparkles, SquareTerminal } from 'lucide-react';
import type { ProviderWithConfig, GlobalModelConfig, AppConfig } from '../types';
import { getProviderList, saveProviderConfig } from '../services/llm';
import { loadConfig, saveConfig } from '../services/config';
import { createLogger } from '../services/log';
import ProviderConfigModal from './ProviderConfigModal';
import { useToast } from './ui/Toast';

const log = createLogger('ProviderPanel');

// Provider logo mapping (meta.id -> icon file name)
const PROVIDER_LOGO_MAP: Record<string, string> = {
  ollama: 'ollama.png',
  openai: 'openai.png',
  deepseek: 'deepseek.png',
  gemini: 'gemini.png',
  glm: 'zhipu.png',
  minimax: 'minimax.png',
  kimi: 'kimi.png',
  qwen: 'qwen.png',
  claude: 'anthropic.png',
  groq: 'groq.png',
  openrouter: 'openrouter.png',
  cerebras: 'cerebras.png',
  siliconflow: 'siliconflow.png',
  yi: 'yi.png',
  custom: 'custom.png',
};

// Get provider logo path
const getProviderLogo = (providerId: string): string | null => {
  const logoFile = PROVIDER_LOGO_MAP[providerId];
  if (logoFile) {
    return `/icons/${logoFile}`;
  }
  return null;
};

// Cloud Provider Card Component
interface CloudProviderCardProps {
  provider: ProviderWithConfig;
  isSelected: boolean;
  onSelect: () => void;
  onEdit: () => void;
  disabled: boolean;
  t: (key: string) => string;
}

function CloudProviderCard({ provider, isSelected, onSelect, onEdit, disabled, t }: CloudProviderCardProps) {
  const isConfigured = provider.instance?.enabled && !!provider.instance.defaultModel;
  const logoPath = getProviderLogo(provider.meta.id);
  const title = provider.meta.id === 'codex' ? t('modelConfig.localCodex')
    : provider.meta.id === 'uai' ? 'u:ai API' : provider.meta.label;

  const Icon = provider.meta.id === 'codex' ? SquareTerminal
    : provider.meta.id === 'uai' ? GraduationCap : null;
  const subtitle = provider.instance?.defaultModel || (provider.meta.id === 'codex' ? t('modelConfig.chatgpt')
    : provider.meta.id === 'uai' ? t('uai.university') : provider.meta.description);

  return (
    <div className={`flex min-w-0 items-center rounded-xl border pr-2 transition-colors ${
      isSelected ? 'border-gray-700 bg-gray-50' : 'border-gray-200 bg-white hover:bg-gray-50'
    }`}>
      <button type="button" onClick={onSelect} disabled={disabled} aria-pressed={isSelected}
        className="flex min-w-0 flex-1 items-center gap-3 rounded-xl px-3 py-4 text-left disabled:opacity-60">
        <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg border border-gray-100 bg-white text-gray-700">
          {Icon ? <Icon size={20} aria-hidden="true" /> : logoPath
            ? <img src={logoPath} alt="" className="h-5 w-5 object-contain" />
            : provider.meta.icon}
        </span>
        <span className="min-w-0 flex-1">
          <span className="block truncate text-sm font-semibold text-gray-800">{title}</span>
          <span title={subtitle} className="mt-0.5 block truncate text-xs text-gray-500">{subtitle}</span>
        </span>
        {isSelected && <Check size={17} className="shrink-0 text-emerald-700" aria-hidden="true" />}
        {!isConfigured && <span className="shrink-0 text-xs font-medium text-gray-600">{t('models.setup')}</span>}
      </button>
      {isConfigured && (
        <button type="button" onClick={onEdit} disabled={disabled} title={t('common.edit')}
          aria-label={`${t('common.edit')} ${title}`}
          className="rounded-lg p-2 text-gray-500 hover:bg-gray-100 hover:text-gray-900">
          <Pencil size={15} aria-hidden="true" />
        </button>
      )}
    </div>
  );
}

interface ProviderPanelProps {
  nativeVoice?: boolean;
  /** Callback when config changes (e.g., provider selection) */
  onConfigChange?: (config: AppConfig) => void;
}

export default function ProviderPanel({ onConfigChange, nativeVoice }: ProviderPanelProps) {
  const { t } = useTranslation();
  const { showToast } = useToast();
  const [providers, setProviders] = useState<ProviderWithConfig[]>([]);
  const [globalModelConfig, setGlobalModelConfig] = useState<GlobalModelConfig | null>(null);
  const [smart, setSmart] = useState(false);
  const [traditional, setTraditional] = useState(false);
  const [switching, setSwitching] = useState(false);
  const [loading, setLoading] = useState(true);
  const [selectedProvider, setSelectedProvider] = useState<ProviderWithConfig | null>(null);
  const [showProviderModal, setShowProviderModal] = useState(false);

  // Load providers and global config
  useEffect(() => {
    const loadData = async () => {
      setLoading(true);
      try {
        const [providerResult, configResult] = await Promise.all([
          getProviderList(),
          loadConfig(),
        ]);
        setProviders(providerResult);
        setSmart(!!configResult.smartPolish);
        setTraditional(configResult.outputScript === 'zh-TW');
        setGlobalModelConfig(configResult.globalModelConfig || null);
        log.info(`Loaded ${providerResult.length} providers, current provider: ${configResult.globalModelConfig?.llm?.providerId}`);
      } catch (err) {
        log.error(`Failed to load providers: ${err}`);
      } finally {
        setLoading(false);
      }
    };
    loadData();
  }, []);

  const toggleSmart = async () => {
    if (switching) return;
    setSwitching(true);
    try {
      const current = await loadConfig();
      const next = { ...current, smartPolish: !smart };
      await saveConfig(next);
      setSmart(next.smartPolish);
      onConfigChange?.(next);
    } catch (error) {
      log.error('Could not save smart polishing preference');
      showToast({ type: 'error', title: t('common.error'), description: String(error) });
    } finally {
      setSwitching(false);
    }
  };

  // Handle provider selection - check if configured first
  const handleProviderSelect = async (providerId: string) => {
    const provider = providers.find(p => p.meta.id === providerId);

    if (!provider?.instance?.enabled || !provider.instance.defaultModel) {
      handleProviderConfigure(providerId);
      return;
    }

    if (switching || (globalModelConfig?.llm?.providerId === providerId
      && globalModelConfig.llm.model === provider.instance.defaultModel && globalModelConfig.llm.enabled !== false)) return;
    setSwitching(true);
    try {
      const config = await loadConfig();
      const model = provider?.instance?.defaultModel || '';

      const newConfig = {
        ...config,
        globalModelConfig: {
          ...config.globalModelConfig,
          llm: {
            ...config.globalModelConfig.llm,
            providerId,
            enabled: true,
            model,
          },
        },
      };
      await saveConfig(newConfig);
      setGlobalModelConfig(newConfig.globalModelConfig);
      // Notify parent component
      onConfigChange?.(newConfig);

      showToast({
        type: 'success',
        title: t('modelConfig.providerSelected'),
        description: provider?.meta.label || providerId,
      });
    } catch (err) {
      log.error(`Failed to select provider: ${err}`);
      showToast({
        type: 'error',
        title: t('common.error'),
      });
    } finally {
      setSwitching(false);
    }
  };

  // Open config modal
  const handleProviderConfigure = (providerId: string) => {
    const provider = providers.find((p) => p.meta.id === providerId);
    if (provider) {
      setSelectedProvider(provider);
      setShowProviderModal(true);
    }
  };

  if (loading) {
    return (
      <div className="min-h-[400px] flex items-center justify-center">
        <div className="text-gray-500">{t('models.loading')}</div>
      </div>
    );
  }

  const primary = providers.filter(p => p.meta.id === 'codex' || p.meta.id === 'uai');
  const more = providers.filter(p => !primary.includes(p) && p.meta.id !== 'siliconflow');
  const renderCard = (provider: ProviderWithConfig) => (
    <CloudProviderCard
      key={provider.meta.id}
      provider={provider}
      isSelected={globalModelConfig?.llm?.providerId === provider.meta.id && globalModelConfig.llm.enabled !== false && !!provider.instance?.enabled}
      onSelect={() => handleProviderSelect(provider.meta.id)}
      disabled={switching}
      onEdit={() => handleProviderConfigure(provider.meta.id)}
      t={t}
    />
  );

  return (
    <div className="min-h-[400px] space-y-6">
      {/* Page Header */}
      <div className="mb-6">
        <h1 className="text-xl font-semibold text-gray-900 mb-2">{t('modelConfig.llmProvidersTitle')}</h1>
        <p className="text-sm text-gray-600">{t('modelConfig.llmProvidersSubtitle')}</p>
      </div>

      {/* Provider List */}
      <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
        {primary.map(renderCard)}
      </div>
      {nativeVoice && (
        <button type="button" role="switch" aria-checked={smart && !traditional}
          aria-label={t('modelConfig.smartPolish')} aria-describedby="smart-polish-description"
          onClick={toggleSmart} disabled={switching || traditional}
          className="flex w-full items-center gap-3 rounded-xl border border-gray-200 bg-white px-4 py-3 text-left hover:bg-gray-50 disabled:opacity-60">
          <Sparkles className={smart && !traditional ? 'text-emerald-700' : 'text-gray-500'} size={18} aria-hidden />
          <span className="min-w-0 flex-1">
            <span className="block text-sm font-medium text-gray-900">{t('modelConfig.smartPolish')}</span>
            <span id="smart-polish-description" className="mt-1 block text-xs leading-5 text-gray-500">
              {t(traditional ? 'modelConfig.smartTraditional' : 'modelConfig.smartDescription')}
            </span>
          </span>
          <span aria-hidden className={'flex h-6 w-11 shrink-0 items-center rounded-full p-1 transition-colors ' +
            (smart && !traditional ? 'bg-emerald-700' : 'bg-gray-300')}>
            <span className={'h-4 w-4 rounded-full bg-white shadow-sm transition-transform ' +
              (smart && !traditional ? 'translate-x-5' : '')} />
          </span>
        </button>
      )}
      {more.length > 0 && (
        <details open={more.some(p => p.meta.id === globalModelConfig?.llm?.providerId)}>
          <summary className="cursor-pointer text-sm text-gray-500 hover:text-gray-900">
            {t('modelConfig.otherApis')}
          </summary>
          <div className="mt-3 grid grid-cols-1 md:grid-cols-2 gap-3">{more.map(renderCard)}</div>
        </details>
      )}

      {/* Provider Config Modal */}
      {showProviderModal && selectedProvider && (
        <ProviderConfigModal
          provider={selectedProvider}
          onClose={() => {
            setShowProviderModal(false);
            setSelectedProvider(null);
          }}
          onSave={async (providerId, instance, credentials) => {
            await saveProviderConfig(providerId, instance, credentials);
            const list = await getProviderList();
            setProviders(list);
            setShowProviderModal(false);
            setSelectedProvider(null);
            // Update global config with the new provider and its default model
            const config = await loadConfig();
            const newConfig = {
              ...config,
              globalModelConfig: {
                ...config.globalModelConfig,
                llm: {
                  ...config.globalModelConfig.llm,
                  providerId,
                  enabled: true,
                  model: instance.defaultModel || '',
                },
              },
            };
            // u:ai saves the model and switches provider in one native write.
            if (providerId !== 'uai') await saveConfig(newConfig);
            setGlobalModelConfig(newConfig.globalModelConfig);
            // Notify parent component
            onConfigChange?.(newConfig);
            showToast({
              type: 'success',
              title: t('modelConfig.providerSaved'),
              description: selectedProvider.meta.label,
            });
          }}
        />
      )}
    </div>
  );
}