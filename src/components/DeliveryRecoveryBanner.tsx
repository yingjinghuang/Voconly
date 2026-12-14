import { useTranslation } from 'react-i18next';

interface DeliveryRecoveryBannerProps {
  text: string;
  canRetry: boolean;
  onRetry: () => void;
  onCopy: () => void;
  onDismiss: () => void;
}

export default function DeliveryRecoveryBanner({
  text,
  canRetry,
  onRetry,
  onCopy,
  onDismiss,
}: DeliveryRecoveryBannerProps) {
  const { t } = useTranslation();
  const preview = text.length > 180 ? `${text.slice(0, 180)}…` : text;

  return (
    <div className="fixed bottom-6 left-1/2 z-[60] w-[min(680px,calc(100vw-32px))] -translate-x-1/2 rounded-2xl border border-amber-200 bg-amber-50 p-4 shadow-xl">
      <div className="flex items-start gap-3">
        <div className="mt-0.5 flex h-8 w-8 shrink-0 items-center justify-center rounded-full bg-amber-100 text-amber-700">
          <svg className="h-4 w-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
            <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M12 9v2m0 4h.01M10.3 4.3L2.7 17.5A1.7 1.7 0 004.2 20h15.6a1.7 1.7 0 001.5-2.5L13.7 4.3a1.95 1.95 0 00-3.4 0z" />
          </svg>
        </div>
        <div className="min-w-0 flex-1">
          <p className="text-sm font-semibold text-amber-900">{t('textInput.recoveryTitle')}</p>
          <p className="mt-1 text-xs text-amber-700">
            {t(canRetry ? 'textInput.recoveryRetrySafe' : 'textInput.recoveryCopyOnly')}
          </p>
          <div className="mt-2 max-h-20 overflow-auto rounded-lg border border-amber-100 bg-white/80 px-3 py-2 text-xs text-gray-700 whitespace-pre-wrap break-words">
            {preview}
          </div>
          <div className="mt-3 flex flex-wrap gap-2">
            {canRetry && (
              <button
                type="button"
                onClick={onRetry}
                className="rounded-lg bg-gray-900 px-3 py-1.5 text-xs font-semibold text-white hover:bg-gray-800"
              >
                {t('textInput.retry')}
              </button>
            )}
            <button
              type="button"
              onClick={onCopy}
              className="rounded-lg border border-amber-200 bg-white px-3 py-1.5 text-xs font-semibold text-amber-900 hover:bg-amber-100"
            >
              {t('textInput.copy')}
            </button>
            <button
              type="button"
              onClick={onDismiss}
              className="px-2 py-1.5 text-xs font-medium text-amber-700 hover:text-amber-900"
            >
              {t('textInput.dismiss')}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
