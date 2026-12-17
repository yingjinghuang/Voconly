import { useEffect } from 'react';
import { create } from 'zustand';
import { useTranslation } from 'react-i18next';
import { invoke } from '../utils/tauri';

type Standby = 'off' | 'ready' | 'recording' | 'released' | 'busy';

// Home stays mounted when Settings opens. Both switches must show the
// same session state, including expiry and device failures.
const useStandby = create<{
  status: Standby | null;
  changing: boolean;
  failed: boolean;
}>(() => ({ status: null, changing: false, failed: false }));

let revision = 0;
async function change(enabled: boolean) {
  if (useStandby.getState().changing) return;
  revision++;
  useStandby.setState({ changing: true, failed: false });
  try {
    const status = await invoke<Standby>('rapid_recording', { enabled });
    useStandby.setState({ status });
  } catch {
    useStandby.setState({ failed: true });
  } finally {
    useStandby.setState({ changing: false });
  }
}

export default function MicrophoneStandby() {
  const { t } = useTranslation();
  const { status, changing, failed } = useStandby();

  useEffect(() => {
    if (changing) return;
    let active = true;
    const generation = revision;
    let timer: number | undefined;
    const refresh = async () => {
      try {
        // Reads can never open the microphone.
        const value = await invoke<Standby>('rapid_recording');
        if (!active || generation !== revision) return;
        useStandby.setState({ status: value });
        if (!value || value === 'off') return;
      } catch {
        if (!active || generation !== revision) return;
      }
      timer = window.setTimeout(refresh, 3000);
    };
    void refresh();
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [changing]);

  if (!status) return null;
  return (
    <section className="rounded-2xl border border-gray-200/70 bg-white p-4">
      <label className="flex cursor-pointer items-center justify-between gap-2 text-sm font-semibold text-gray-900">
        {t('settings.system.rapid')}
        <input type="checkbox" className="h-5 w-5 shrink-0 cursor-pointer accent-gray-800 disabled:cursor-wait"
          disabled={changing} checked={status !== 'off'} onChange={e => void change(e.target.checked)} />
      </label>
      <p className="mt-1.5 text-xs leading-relaxed text-gray-600">{t('settings.system.rapidHint')}</p>
      <div role="status" aria-live="polite">
        {failed && <p className="mt-2 text-xs text-red-700">{t('settings.system.standby.failed')}</p>}
        {(changing || status !== 'off') && (
          <div className="mt-2 flex flex-wrap items-center justify-between gap-2 text-xs font-medium">
            <span className={!changing && status === 'ready' ? 'text-emerald-700' : 'text-gray-700'}>
              {t(`settings.system.standby.${changing ? 'busy' : status}`)}
            </span>
            {!changing && status === 'released' && (
              <button type="button" className="underline underline-offset-2" onClick={() => void change(true)}>
                {t('settings.system.standby.reopen')}
              </button>
            )}
          </div>
        )}
      </div>
    </section>
  );
}
