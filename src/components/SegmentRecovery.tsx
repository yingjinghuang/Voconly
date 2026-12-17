import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { invoke } from '@tauri-apps/api/core';

export interface RecoveryView {
  id: number;
  parts: (string | null)[];
  missingMs: number;
}

export type PendingDictation = RecoveryView & { timestamp: number; duration: number };

interface Props {
  item: PendingDictation;
  pending: number;
  onUpdate: (view: RecoveryView) => void;
  onSave: (text: string) => Promise<void>;
  onDismiss: () => void;
}

// Keep interrupted dictations out of automatic paste and polishing. Audio never
// enters the webview and manual retries use only gaps held by the native worker.
export default function SegmentRecovery({ item, pending, onUpdate, onSave, onDismiss }: Props) {
  const { t } = useTranslation();
  const [busy, setBusy] = useState(false);
  const [saved, setSaved] = useState(false);
  const [confirm, setConfirm] = useState(false);
  const [message, setMessage] = useState('');
  const gaps = item.parts.filter(part => part === null).length;
  const text = item.parts.map((part, i) => part ?? t('asrRecovery.gap', { index: i + 1 }))
    .filter(Boolean).join(' ');
  const hasText = item.parts.some(part => part?.trim());

  const run = async (action: 'retry' | 'copy' | 'save' | 'dismiss') => {
    if (busy) return;
    if (action === 'dismiss' && !confirm) {
      setConfirm(true);
      return;
    }
    setConfirm(false);
    setBusy(true);
    setMessage('');
    try {
      if (action === 'copy') {
        await navigator.clipboard.writeText(text);
        setMessage('textInput.copied');
      } else if (action === 'retry') {
        const updated = await invoke<RecoveryView>('retry_missing_segments', { id: item.id });
        onUpdate(updated);
        if (updated.parts.includes(null)) setMessage('asrRecovery.stillMissing');
      } else {
        if (action === 'save' && !saved) {
          await onSave(text);
          setSaved(true);
        }
        await invoke('dismiss_recovery', { id: item.id });
        onDismiss();
      }
    } catch {
      setMessage('asrRecovery.error');
    } finally {
      setBusy(false);
    }
  };

  return (
    <section aria-live="polite" className="fixed bottom-6 left-1/2 z-[65] w-[min(650px,calc(100vw-32px))] -translate-x-1/2 rounded-2xl border border-amber-200 bg-white p-4 text-sm shadow-xl">
      <div className="flex items-center justify-between gap-2">
        <h2 className="font-semibold text-gray-900">
          {gaps ? t('asrRecovery.missing', { gaps, seconds: (item.missingMs / 1000).toFixed(1) }) : t('asrRecovery.recovered')}
        </h2>
        {pending > 1 && <span className="text-xs text-gray-600">{t('asrRecovery.pending', { pending })}</span>}
      </div>
      <p className="mt-1 text-xs leading-relaxed text-gray-600">{t(gaps ? 'asrRecovery.help' : 'asrRecovery.done')}</p>
      <div className="mt-2 max-h-32 overflow-auto rounded-lg bg-gray-50 p-2 text-xs leading-relaxed break-words whitespace-pre-wrap">
        {item.parts.map((part, i) => part === null
          ? <mark key={i} className="bg-amber-100 text-amber-900"> {t('asrRecovery.gap', { index: i + 1 })} </mark>
          : <span key={i}>{part} </span>)}
      </div>
      {message && <p className="mt-2 text-xs">{t(message)}</p>}
      <div className="mt-3 flex flex-wrap items-center gap-3 text-xs font-medium">
        {!!gaps && !saved && <button type="button" disabled={busy} className="rounded-lg bg-gray-900 px-3 py-2 text-white disabled:opacity-50" onClick={() => run('retry')}>{t('asrRecovery.retry')}</button>}
        {hasText && <button type="button" disabled={busy} onClick={() => run('copy')}>{t('textInput.copy')}</button>}
        {hasText && !saved && !gaps && <button type="button" disabled={busy} className="rounded-lg bg-gray-900 px-3 py-2 text-white" onClick={() => run('save')}>{t('asrRecovery.save')}</button>}
        <button type="button" disabled={busy} className="ml-auto text-gray-600" onClick={() => run('dismiss')}>{t(confirm ? 'asrRecovery.discard' : 'textInput.dismiss')}</button>
        {confirm && <button type="button" onClick={() => setConfirm(false)}>{t('dialog.cancel')}</button>}
      </div>
    </section>
  );
}
