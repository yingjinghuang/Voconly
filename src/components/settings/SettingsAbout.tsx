import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { openUrl } from '@tauri-apps/plugin-opener';
import { ArrowUpRight, RefreshCw } from 'lucide-react';
import { getBuildInfo, type BuildInfo, type ReleaseCheck } from '../../services/updater';
import { MAINTAINER, PROFILE_URL, REPOSITORY_URL, RELEASES_URL } from '../../services/distribution';
import ReleaseNotice from '../ReleaseNotice';

export default function SettingsAbout({ release }: { release: ReleaseCheck }) {
  const { t } = useTranslation();
  const [build, setBuild] = useState<BuildInfo | null>(null);
  const [failedLink, setFailedLink] = useState('');
  const checking = release.status === 'checking';
  useEffect(() => {
    getBuildInfo().then(setBuild).catch(() => setBuild(null));
  }, []);

  return (
    <div className="mx-auto max-w-3xl space-y-6">
      <div className="flex items-center gap-3">
        <img src="/logo.png" width={46} height={46} alt="" />
        <div>
          <h1 className="text-xl font-semibold text-gray-900">Voconly · Personal</h1>
          <p className="mt-1 text-sm text-gray-500">{t('settings.about.subtitle')}</p>
        </div>
      </div>
      <section>
        {release.version && <ReleaseNotice version={release.version} />}
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-gray-200 bg-gray-50 p-4">
          <div>
            <p className="text-sm font-semibold text-gray-900">
              {t('settings.about.currentVersion', { version: build?.version || '—' })}
            </p>
            {build && <p className="mt-1 text-xs text-gray-500">
              {t('settings.about.buildIdentity', { channel: build.channel, commit: build.commit })}
            </p>}
          </div>
          <button type="button" onClick={release.check} disabled={checking}
            className="flex items-center gap-2 rounded-lg bg-gray-900 px-3 py-2 text-xs font-medium text-white hover:bg-gray-800 disabled:opacity-50">
            <RefreshCw size={14} className={checking ? 'animate-spin' : ''} aria-hidden="true" />
            {t(checking ? 'settings.about.checking' : 'settings.about.checkUpdate')}
          </button>
        </div>
        <p role="status" className="mt-2 text-xs text-gray-500">
          {release.status === 'failed' ? t('settings.about.checkFailed')
            : release.status === 'complete' && !release.version ? t('settings.about.latestVersion')
            : t('settings.about.codexReleaseHint')}
        </p>
      </section>
      <section className="divide-y divide-gray-100 rounded-xl border border-gray-200 px-4">
        {[
          [t('about.maintainer'), '@' + MAINTAINER, PROFILE_URL],
          [t('about.repository'), MAINTAINER + '/Voconly', REPOSITORY_URL],
          [t('settings.about.update'), 'GitHub Releases', RELEASES_URL],
        ].map(([label, name, url]) => (
          <button key={url} type="button" onClick={() => openUrl(url).then(() => setFailedLink('')).catch(() => setFailedLink(url))}
            className="flex w-full items-center gap-2 py-3 text-sm text-gray-700 hover:text-emerald-800">
            <span className="mr-auto text-gray-500">{label}</span>
            <span className="font-medium">{name}</span><ArrowUpRight size={15} aria-hidden="true" />
          </button>
        ))}
      </section>
      {failedLink && <p role="alert" className="select-text break-all text-xs">{t('update.openFailed')} {failedLink}</p>}
      <p className="text-sm leading-relaxed text-gray-600">{t('settings.about.privacyFlow')}</p>
      <p className="border-t border-gray-100 pt-4 text-xs text-gray-500">{t('about.credit')}</p>
    </div>
  );
}
