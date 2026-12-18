import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { openUrl } from '@tauri-apps/plugin-opener';
import { ArrowUpRight, ArrowUpCircle } from 'lucide-react';
import { versionUrl } from '../services/distribution';

export default function ReleaseNotice({ version }: { version: string }) {
  const { t } = useTranslation();
  const [failed, setFailed] = useState(false);
  const url = versionUrl(version);

  return (
    <div role="status" className="mx-auto mb-4 max-w-[1200px] rounded-xl border border-emerald-200 bg-emerald-50 px-4 py-3 text-sm text-emerald-900">
      <div className="flex items-center gap-2">
        <ArrowUpCircle size={17} aria-hidden="true" />
        <span className="font-medium">{t('update.available', { version })}</span>
        <button type="button" className="ml-auto inline-flex items-center gap-1 rounded-lg bg-emerald-800 px-3 py-1.5 text-xs font-medium text-white hover:bg-emerald-900"
          onClick={() => openUrl(url).then(() => setFailed(false)).catch(() => setFailed(true))}>
          {t('update.download')} <ArrowUpRight size={14} aria-hidden="true" />
        </button>
      </div>
      {failed && <p className="mt-2 break-all select-text text-xs">{t('update.openFailed')} {url}</p>}
    </div>
  );
}
