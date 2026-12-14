import { useState, useEffect, useCallback, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import {
  acceptDictionarySuggestion,
  getUserDictionary,
  ignoreDictionarySuggestion,
  saveUserDictionary,
} from '../../services/dictionary';
import { createLogger } from '../../services/log';
import { useToast } from '../ui/Toast';
import type { AppConfig, DictionaryLearningMetadata, UserDictionary } from '../../types';

// 创建日志记录器
const log = createLogger('SettingsDictionary');

// 默认阈值
const DEFAULT_THRESHOLD = 0.13;

// 防抖延迟（毫秒）
const DEBOUNCE_DELAY = 1000;

interface SettingsDictionaryProps {
  config: AppConfig;
  onSave: (config: AppConfig) => void;
}

export default function SettingsDictionary({ config, onSave }: SettingsDictionaryProps) {
  const { t } = useTranslation();
  const { showToast } = useToast();

  // 从 config.userDictionary 读取初始值
  const dictionary = config.userDictionary;
  const [enabled, setEnabled] = useState(dictionary?.enabled ?? false);
  const [autoLearn, setAutoLearn] = useState(dictionary?.autoLearn ?? true);
  const [suggestions, setSuggestions] = useState(dictionary?.suggestions ?? []);
  const [wordsText, setWordsText] = useState(() => {
    if (!dictionary?.entries) return '';
    const lines = dictionary.entries.map(e => {
      if (e.aliases && e.aliases.length > 0) {
        return `${e.word} (${e.aliases.join(', ')})`;
      }
      return e.word;
    });
    return lines.join('\n');
  });
  const [error, setError] = useState<string | null>(null);

  // 防抖保存定时器
  const debounceTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const editingRef = useRef(false);
  const editBaseKeysRef = useRef<Set<string> | null>(null);

  // Keep the page synchronized with vocabulary learned in the background.
  // Do not overwrite text while the user is actively editing it.
  useEffect(() => {
    const dict = config.userDictionary;
    if (!dict || editingRef.current) return;

    const lines = (dict.entries ?? []).map(e => {
      if (e.aliases && e.aliases.length > 0) {
        return `${e.word} (${e.aliases.join(', ')})`;
      }
      return e.word;
    });
    setWordsText(lines.join('\n'));
    setEnabled(dict.enabled);
    setAutoLearn(dict.autoLearn ?? true);
    setSuggestions(dict.suggestions ?? []);
  }, [config.userDictionary]);

  // Parse one entry per line. Aliases/pronunciations can be written as:
  // Jano (亚诺, ya-no)
  // Claude Code
  // Commas inside parentheses belong to aliases; commas outside parentheses
  // remain supported as a legacy separator.
  const parseWordsText = (text: string): { word: string; aliases?: string[] }[] => {
    const chunks: string[] = [];
    let current = '';
    let depth = 0;

    for (const ch of text) {
      if (ch === '(' || ch === '（') depth += 1;
      if (ch === ')' || ch === '）') depth = Math.max(0, depth - 1);

      if ((ch === '\n' || ch === ',') && depth === 0) {
        const trimmed = current.trim();
        if (trimmed) chunks.push(trimmed);
        current = '';
      } else {
        current += ch;
      }
    }

    const tail = current.trim();
    if (tail) chunks.push(tail);

    return chunks
      .map((chunk) => {
        const match = chunk.match(/^(.+?)\s*[（(]([^()（）]+)[）)]\s*$/);
        if (!match) {
          return { word: chunk.trim() };
        }

        const word = match[1].trim();
        const aliases = match[2]
          .split(/[,，/|]+/)
          .map(alias => alias.trim())
          .filter(Boolean);

        return aliases.length > 0 ? { word, aliases } : { word };
      })
      .filter(entry => entry.word.length > 0);
  };

  const formatEntriesText = (entries: { word: string; aliases?: string[] }[]): string =>
    entries
      .map(entry =>
        entry.aliases && entry.aliases.length > 0
          ? `${entry.word} (${entry.aliases.join(', ')})`
          : entry.word
      )
      .join('\n');

  // 保存词典配置
  const saveDictionary = useCallback(async (
    newEnabled: boolean,
    newWordsText: string,
    newAutoLearn: boolean = autoLearn,
  ) => {
    try {
      const entries = parseWordsText(newWordsText);

      // 静默去重（忽略大小写）
      const seen = new Set<string>();
      const deduped: { word: string; aliases?: string[] }[] = [];
      for (const entry of entries) {
        const lower = entry.word.toLowerCase();
        if (!seen.has(lower)) {
          seen.add(lower);
          deduped.push({
            word: entry.word,
            aliases: entry.aliases?.filter(Boolean),
          });
        }
      }

      const removedCount = entries.length - deduped.length;

      // Preserve entries that were learned in the backend while the user was
      // editing this page. Entries that existed when editing began and were
      // removed from the textarea are still treated as intentional deletions.
      let latestDictionary: UserDictionary | undefined;
      try {
        latestDictionary = await getUserDictionary();
      } catch (err) {
        log.warn(`Failed to refresh latest dictionary before save: ${err}`);
        latestDictionary = dictionary;
      }

      const baseKeys = editBaseKeysRef.current;
      for (const entry of latestDictionary?.entries ?? []) {
        const key = entry.word.toLowerCase();
        const learnedDuringEdit = baseKeys ? !baseKeys.has(key) : true;
        if (learnedDuringEdit && !seen.has(key)) {
          seen.add(key);
          deduped.push(entry);
        }
      }

      const dedupedText = formatEntriesText(deduped);

      // 更新显示文本为去重/合并后的版本，避免重复触发
      if (removedCount > 0 || dedupedText !== newWordsText.trim()) {
        setWordsText(dedupedText);
      }
      if (removedCount > 0) {
        showToast({
          type: 'info',
          title: t('dictionary.dedupToast', { count: removedCount }),
        });
      }

      const existingMetadata = latestDictionary?.learningMetadata ?? dictionary?.learningMetadata ?? {};
      const learningMetadata: Record<string, DictionaryLearningMetadata> = {};
      for (const entry of deduped) {
        const key = entry.word.toLowerCase();
        learningMetadata[key] = existingMetadata[key] ?? {
          source: 'manual',
          confidence: 1,
          seenCount: 1,
          correctionCount: 0,
          lastSeenAt: Date.now(),
        };
      }

      const newDictionary: UserDictionary = {
        enabled: newEnabled,
        entries: deduped,
        threshold: DEFAULT_THRESHOLD,
        rawText: dedupedText,
        autoLearn: newAutoLearn,
        learningMetadata,
        suggestions: latestDictionary?.suggestions ?? suggestions,
        ignoredSuggestions: latestDictionary?.ignoredSuggestions ?? dictionary?.ignoredSuggestions ?? [],
      };

      // Backend is the single source of truth for dictionary reconciliation
      // (for example: remembering that an auto-learned term was manually deleted).
      const savedDictionary = await saveUserDictionary(newDictionary);

      const savedText = formatEntriesText(savedDictionary.entries ?? []);
      if (savedText !== dedupedText) {
        setWordsText(savedText);
      }
      setSuggestions(savedDictionary.suggestions ?? []);
      setAutoLearn(savedDictionary.autoLearn ?? true);

      // Update frontend state only. The backend command already persisted the
      // canonical dictionary and updated in-memory AppServices.
      const newConfig = { ...config, userDictionary: savedDictionary };
      onSave(newConfig);
    } catch (err) {
      log.error(`Failed to save dictionary: ${err}`);
      setError(t('dictionary.saveError'));
    }
  }, [config, onSave, t, showToast, autoLearn, dictionary, suggestions]);

  // 编辑后更新本地状态并保存（带防抖）
  const handleWordsChange = (value: string) => {
    // Snapshot entries that existed when this edit began. Backend-learned words
    // appearing afterward will be merged during save instead of being lost.
    if (!editingRef.current) {
      editingRef.current = true;
      editBaseKeysRef.current = new Set(
        (dictionary?.entries ?? []).map(entry => entry.word.toLowerCase())
      );
    }

    // 立即更新本地状态，让用户看到输入
    setWordsText(value);

    if (!enabled) {
      return;
    }

    // 清除之前的定时器
    if (debounceTimerRef.current) {
      clearTimeout(debounceTimerRef.current);
    }

    // 设置新的防抖定时器
    debounceTimerRef.current = setTimeout(() => {
      void saveDictionary(enabled, value).finally(() => {
        editingRef.current = false;
        editBaseKeysRef.current = null;
      });
    }, DEBOUNCE_DELAY);
  };

  // 组件卸载时清理定时器
  useEffect(() => {
    return () => {
      if (debounceTimerRef.current) {
        clearTimeout(debounceTimerRef.current);
      }
    };
  }, []);

  // 切换启用状态
  const handleToggleEnabled = async () => {
    const newEnabled = !enabled;
    setEnabled(newEnabled);
    await saveDictionary(newEnabled, wordsText, autoLearn);
    showToast({
      type: 'success',
      title: newEnabled ? t('dictionary.enabledToast') : t('dictionary.disabledToast'),
    });
  };

  const handleToggleAutoLearn = async () => {
    const next = !autoLearn;
    setAutoLearn(next);
    await saveDictionary(enabled, wordsText, next);
  };

  const applyReturnedDictionary = (nextDictionary: UserDictionary) => {
    editingRef.current = false;
    editBaseKeysRef.current = null;
    setSuggestions(nextDictionary.suggestions ?? []);
    setAutoLearn(nextDictionary.autoLearn ?? true);
    const nextText = formatEntriesText(nextDictionary.entries ?? []);
    setWordsText(nextText);
    onSave({ ...config, userDictionary: nextDictionary });
  };

  const handleAcceptSuggestion = async (word: string) => {
    try {
      const next = await acceptDictionarySuggestion(word);
      applyReturnedDictionary(next);
    } catch (err) {
      log.error(`Failed to accept suggestion: ${err}`);
      setError(t('dictionary.saveError'));
    }
  };

  const handleIgnoreSuggestion = async (word: string) => {
    try {
      const next = await ignoreDictionarySuggestion(word);
      applyReturnedDictionary(next);
    } catch (err) {
      log.error(`Failed to ignore suggestion: ${err}`);
      setError(t('dictionary.saveError'));
    }
  };

  const metadataValues = Object.values(dictionary?.learningMetadata ?? {});
  const autoLearnedCount = metadataValues.filter(item => item.source === 'auto').length;
  const manualCount = Math.max(0, (dictionary?.entries?.length ?? 0) - autoLearnedCount);
  const entryDetails = (dictionary?.entries ?? [])
    .map((entry) => {
      const metadata = dictionary?.learningMetadata?.[entry.word.toLowerCase()];
      return { entry, metadata };
    })
    .sort((a, b) => (b.metadata?.lastSeenAt ?? 0) - (a.metadata?.lastSeenAt ?? 0));

  return (
    <div>
      {/* Header */}
      <div className="mb-6">
        <div className="flex items-center gap-2 mb-2">
          <h2 className="text-xl font-semibold text-gray-900">{t('dictionary.title')}</h2>
          {enabled && (
            <span className="px-2 py-0.5 text-xs font-medium text-white bg-gray-700 rounded-full">
              {t('dictionary.active')}
            </span>
          )}
        </div>
        <p className="text-sm text-gray-600">{t('dictionary.subtitle')}</p>
      </div>

      {/* Error message */}
      {error && (
        <div className="mb-6 p-4 bg-red-50 border border-red-200 rounded-xl text-red-600 text-sm">
          {error}
        </div>
      )}

      {/* Settings list */}
      <div className="space-y-2">
        {/* Enable toggle */}
        <div className={`flex items-center justify-between p-3 rounded-xl border border-gray-100 transition-all duration-200 ${
          enabled ? 'bg-gray-100' : 'bg-white hover:bg-gray-50'
        }`}>
          <div className="flex items-center">
            <div className="w-8 h-8 bg-gray-100 rounded-lg flex items-center justify-center mr-3">
              <svg className={`w-4 h-4 ${enabled ? 'text-gray-900' : 'text-gray-500'}`} fill="none" stroke="currentColor" viewBox="0 0 24 24">
                <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M12 6.253v13m0-13C10.832 5.477 9.246 5 7.5 5S4.168 5.477 3 6.253v13C4.168 18.477 5.754 18 7.5 18s3.332.477 4.5 1.253m0-13C13.168 5.477 14.754 5 16.5 5c1.747 0 3.332.477 4.5 1.253v13C19.832 18.477 18.247 18 16.5 18c-1.746 0-3.332.477-4.5 1.253" />
              </svg>
            </div>
            <div>
              <p className="font-semibold text-sm text-gray-900">{t('dictionary.enable')}</p>
              <p className="text-xs text-gray-500">{t('dictionary.enableDesc')}</p>
            </div>
          </div>
          <button
            onClick={handleToggleEnabled}
            className={`relative inline-flex h-6 w-11 items-center rounded-full transition-colors focus:outline-none focus:ring-2 focus:ring-gray-700 focus:ring-offset-2 ${
              enabled ? 'bg-gray-700' : 'bg-gray-200'
            } cursor-pointer`}
          >
            <span
              className={`inline-block h-4 w-4 transform rounded-full bg-white transition-transform ${
                enabled ? 'translate-x-6' : 'translate-x-1'
              }`}
            />
          </button>
        </div>

        {/* Adaptive learning */}
        <div className={`p-3 rounded-xl border border-gray-100 transition-all duration-200 ${
          autoLearn ? 'bg-gray-100' : 'bg-white hover:bg-gray-50'
        }`}>
          <div className="flex items-center justify-between gap-4">
            <div className="flex items-center">
              <div className="w-8 h-8 bg-gray-100 rounded-lg flex items-center justify-center mr-3">
                <svg className={`w-4 h-4 ${autoLearn ? 'text-gray-900' : 'text-gray-500'}`} fill="none" stroke="currentColor" viewBox="0 0 24 24">
                  <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M12 3v3m6.364-.364-2.122 2.122M21 12h-3M18.364 18.364l-2.122-2.122M12 21v-3M5.636 18.364l2.122-2.122M3 12h3M5.636 5.636l2.122 2.122M9 12a3 3 0 106 0 3 3 0 00-6 0z" />
                </svg>
              </div>
              <div>
                <p className="font-semibold text-sm text-gray-900">{t('dictionary.autoLearn')}</p>
                <p className="text-xs text-gray-500">{t('dictionary.autoLearnDesc')}</p>
              </div>
            </div>
            <button
              onClick={handleToggleAutoLearn}
              className={`relative inline-flex h-6 w-11 items-center rounded-full transition-colors focus:outline-none focus:ring-2 focus:ring-gray-700 focus:ring-offset-2 ${
                autoLearn ? 'bg-gray-700' : 'bg-gray-200'
              } cursor-pointer`}
            >
              <span className={`inline-block h-4 w-4 transform rounded-full bg-white transition-transform ${
                autoLearn ? 'translate-x-6' : 'translate-x-1'
              }`} />
            </button>
          </div>
          <div className="mt-3 text-xs text-gray-500">
            {t('dictionary.learningSummary', { auto: autoLearnedCount, manual: manualCount })}
          </div>
        </div>

        {suggestions.length > 0 && (
          <div className="p-3 rounded-xl border border-amber-200 bg-amber-50/60">
            <div className="mb-3">
              <p className="font-semibold text-sm text-gray-900">{t('dictionary.suggestions')}</p>
              <p className="text-xs text-gray-500 mt-1">{t('dictionary.suggestionsDesc')}</p>
            </div>
            <div className="space-y-2">
              {suggestions.map((item) => (
                <div key={item.word} className="flex items-center justify-between gap-3 rounded-lg bg-white border border-amber-100 px-3 py-2">
                  <div className="min-w-0">
                    <div className="text-sm font-semibold text-gray-900 truncate">{item.word}</div>
                    <div className="text-xs text-gray-500 truncate">
                      {item.aliases.join(' / ')} · {Math.round(item.confidence * 100)}%
                    </div>
                  </div>
                  <div className="flex gap-2 shrink-0">
                    <button
                      type="button"
                      onClick={() => handleIgnoreSuggestion(item.word)}
                      className="px-2.5 py-1.5 text-xs font-medium text-gray-500 hover:text-gray-900"
                    >
                      {t('dictionary.ignoreSuggestion')}
                    </button>
                    <button
                      type="button"
                      onClick={() => handleAcceptSuggestion(item.word)}
                      className="px-2.5 py-1.5 text-xs font-semibold text-white bg-gray-900 rounded-lg hover:bg-gray-800"
                    >
                      {t('dictionary.acceptSuggestion')}
                    </button>
                  </div>
                </div>
              ))}
            </div>
          </div>
        )}

        {entryDetails.length > 0 && (
          <div className="p-3 rounded-xl border border-gray-100 bg-white">
            <div className="mb-3">
              <p className="font-semibold text-sm text-gray-900">{t('dictionary.entryDetails')}</p>
              <p className="text-xs text-gray-500 mt-1">{t('dictionary.entryDetailsDesc')}</p>
            </div>
            <div className="max-h-56 overflow-y-auto space-y-1.5 pr-1">
              {entryDetails.map(({ entry, metadata }) => {
                const isAuto = metadata?.source === 'auto';
                return (
                  <div
                    key={entry.word}
                    className="flex items-center justify-between gap-3 rounded-lg border border-gray-100 bg-gray-50 px-3 py-2"
                  >
                    <div className="min-w-0">
                      <div className="flex min-w-0 items-center gap-2">
                        <span className="truncate text-sm font-semibold text-gray-900">{entry.word}</span>
                        <span className={`shrink-0 rounded-full px-2 py-0.5 text-[10px] font-semibold ${
                          isAuto ? 'bg-violet-100 text-violet-700' : 'bg-gray-200 text-gray-600'
                        }`}>
                          {t(isAuto ? 'dictionary.sourceAuto' : 'dictionary.sourceManual')}
                        </span>
                      </div>
                      {entry.aliases && entry.aliases.length > 0 && (
                        <p className="mt-0.5 truncate text-xs text-gray-500">
                          {t('dictionary.aliases')}: {entry.aliases.join(' / ')}
                        </p>
                      )}
                    </div>
                    {metadata && (
                      <div className="shrink-0 text-right text-[10px] leading-4 text-gray-400">
                        {isAuto && (
                          <div>{t('dictionary.learnedCount', { count: metadata.correctionCount })}</div>
                        )}
                        <div>{Math.round(metadata.confidence * 100)}%</div>
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          </div>
        )}

        {/* Words textarea */}
        <div className="p-3 rounded-xl border border-gray-100 bg-white hover:bg-gray-50 transition-all duration-200">
          <div className="flex items-center mb-3">
            <div className="w-8 h-8 bg-gray-100 rounded-lg flex items-center justify-center mr-3">
              <svg className={`w-4 h-4 ${enabled ? 'text-gray-900' : 'text-gray-400'}`} fill="none" stroke="currentColor" viewBox="0 0 24 24">
                <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M4 6h16M4 10h16M4 14h16M4 18h16" />
              </svg>
            </div>
            <div>
              <p className="font-semibold text-sm text-gray-900">{t('dictionary.wordList')}</p>
              <p className="text-xs text-gray-500">{t('dictionary.wordListDesc')}</p>
            </div>
          </div>
          <textarea
            value={wordsText}
            onChange={(e) => handleWordsChange(e.target.value)}
            disabled={!enabled}
            rows={8}
            placeholder={enabled ? t('dictionary.placeholder') : t('dictionary.enableFirst')}
            className={`w-full px-3 py-2.5 text-sm leading-relaxed border border-gray-200 rounded-lg resize-none transition-colors ${
              enabled
                ? 'bg-gray-50 focus:ring-2 focus:ring-gray-900 focus:border-transparent text-gray-900'
                : 'bg-gray-100 text-gray-400 cursor-not-allowed'
            }`}
          />
          {enabled && (
            <p className="mt-2 text-xs text-gray-500">
              {t('dictionary.totalWords', { count: parseWordsText(wordsText).length })}
            </p>
          )}
        </div>
      </div>
    </div>
  );
}