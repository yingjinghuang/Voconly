import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { listUaiModels } from '../services/llm';
import type { ProviderConfigModalProps } from './ProviderConfigModal';

export default function UaiConfigModal({ provider, onClose, onSave }: ProviderConfigModalProps) {
  const { t } = useTranslation();
  const saved = !!provider.instance?.defaultModel;
  const [id, setId] = useState('');
  const [secret, setSecret] = useState('');
  const [models, setModels] = useState<string[]>([]);
  const [selected, setSelected] = useState('');
  const [busy, setBusy] = useState<'connect' | 'save' | null>(null);
  const [error, setError] = useState('');
  const reuse = saved && !id.trim() && !secret.trim();
  const ready = reuse || (!!id.trim() && !!secret.trim());
  const credentials = reuse ? undefined : { clientId: id.trim(), clientSecret: secret.trim() };

  const reset = () => {
    setModels([]);
    setSelected('');
    setError('');
  };

  const connect = async () => {
    if (busy || !ready) return;
    reset();
    setBusy('connect');
    try {
      const names = await listUaiModels(credentials);
      if (!names.length) throw 'uai_models';
      setModels(names);
      const previous = provider.instance?.defaultModel;
      setSelected(previous && names.includes(previous) ? previous : names.length === 1 ? names[0] : '');
    } catch (e) {
      setError(typeof e === 'string' && /^uai_[a-z]+$/.test(e) ? e : 'uai_response');
    } finally {
      setBusy(null);
    }
  };

  const save = async () => {
    if (busy || !ready || !models.includes(selected)) return;
    setBusy('save');
    setError('');
    try {
      await onSave('uai', {
        metaId: 'uai', enabled: true, baseUrl: provider.meta.baseUrl, defaultModel: selected,
      }, credentials);
    } catch (e) {
      setError(e === 'uai_vault' || e === 'uai_missing' ? e : 'uai_save');
    } finally {
      setBusy(null);
    }
  };

  const field = 'mt-1.5 w-full rounded-xl border border-gray-200 bg-gray-50 px-3 py-2.5 text-sm focus:border-gray-600 focus:outline-none disabled:opacity-60';
  return (
    <div className="fixed inset-0 z-[70] flex items-center justify-center bg-black/50 p-4">
      <section role="dialog" aria-modal="true" aria-labelledby="uai-title"
        className="max-h-full w-full max-w-md overflow-auto rounded-2xl bg-white p-6 text-sm text-gray-800 shadow-xl"
        onKeyDown={e => { if (e.key === 'Escape' && busy !== 'save') onClose(); }}>
        <h2 id="uai-title" className="text-lg font-semibold">u:ai · {t('uai.university')}</h2>
        <p className="mt-1 text-xs leading-relaxed text-gray-500">{t(saved ? 'uai.reuse' : 'uai.help')}</p>
        <label className="mt-5 block font-medium">Client ID
          <input autoFocus type="text" autoComplete="off" autoCapitalize="none" spellCheck={false}
            value={id} disabled={!!busy} className={field}
            onChange={e => { setId(e.target.value); reset(); }} />
        </label>
        <label className="mt-4 block font-medium">Client Secret
          <input type="password" autoComplete="new-password" spellCheck={false}
            value={secret} disabled={!!busy} className={field}
            onChange={e => { setSecret(e.target.value); reset(); }} />
        </label>
        <button type="button" disabled={!!busy || !ready} onClick={connect}
          className="mt-4 rounded-lg border border-gray-300 px-3 py-2 font-medium hover:bg-gray-50 disabled:opacity-50">
          {t(busy === 'connect' ? 'uai.connecting' : models.length ? 'uai.refresh' : 'uai.connect')}
        </button>
        {models.length > 0 && (
          <label className="mt-4 block font-medium">{t('uai.model')}
            <select className={field} disabled={!!busy} value={selected} onChange={e => setSelected(e.target.value)}>
              <option value="" disabled>{t('uai.choose')}</option>
              {models.map(name => <option key={name} value={name}>{name}</option>)}
            </select>
          </label>
        )}
        {error && <p role="alert" className="mt-3 text-xs leading-relaxed text-red-700">
          {t(`uai.errors.${error}`, { defaultValue: t('uai.errors.uai_response') })}
        </p>}
        <p className="mt-4 text-xs leading-relaxed text-gray-500">{t('uai.scope')}</p>
        <div className="mt-5 flex items-center justify-end gap-4">
          <button type="button" disabled={busy === 'save'} onClick={onClose}>{t('common.cancel')}</button>
          <button type="button" onClick={save} disabled={!!busy || !models.includes(selected)}
            className="rounded-lg bg-gray-900 px-4 py-2.5 font-medium text-white hover:bg-gray-800 disabled:opacity-40">
            {t(busy === 'save' ? 'common.saving' : 'uai.save')}
          </button>
        </div>
      </section>
    </div>
  );
}
