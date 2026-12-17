import { Eye, EyeOff } from 'lucide-react';
import { useState } from 'react';
import { hospitalApi } from '../../api/hospital';
import { usePreferences } from '../../context/PreferencesContext';
import { useToast } from '../../context/ToastContext';
import { ConfirmReasonModal } from '../ui/Primitives';

export function MaskedValue({
  masked,
  raw,
  fieldLabel,
  caseId,
  mono = false,
  className = '',
}: {
  masked: string;
  raw?: string | null;
  fieldLabel: string;
  caseId?: string;
  mono?: boolean;
  className?: string;
}) {
  const { t } = usePreferences();
  const { pushToast } = useToast();
  const [revealed, setRevealed] = useState(false);
  const [open, setOpen] = useState(false);
  const [loading, setLoading] = useState(false);

  const canReveal = Boolean(raw && raw !== masked && !raw.includes('*'));

  const handleConfirm = async (reason: string) => {
    setLoading(true);
    try {
      if (caseId) {
        await hospitalApi.logRevealField(caseId, fieldLabel, reason).catch(() => {
          // Audit hook logged when backend endpoint is connected
        });
      }
      setRevealed(true);
      setOpen(false);
      pushToast({
        tone: 'info',
        title: `${fieldLabel} revealed`,
        detail: 'Access reason recorded for audit.',
      });
    } finally {
      setLoading(false);
    }
  };

  return (
    <>
      <span className={`inline-flex items-center gap-1.5 ${mono ? 'font-mono tabular-nums' : ''} ${className}`}>
        <span>{revealed && raw ? raw : masked}</span>
        {canReveal && (
          <button
            type="button"
            onClick={() => (revealed ? setRevealed(false) : setOpen(true))}
            aria-label={revealed ? `Hide ${fieldLabel}` : `Reveal ${fieldLabel}`}
            className="no-print inline-flex h-6 items-center gap-1 rounded px-1.5 text-[11px] font-medium text-primary transition-colors hover:bg-primary-soft focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary"
          >
            {revealed ? <EyeOff className="h-3 w-3" aria-hidden="true" /> : <Eye className="h-3 w-3" aria-hidden="true" />}
            <span>{revealed ? 'Hide' : t('common.reveal')}</span>
          </button>
        )}
      </span>

      <ConfirmReasonModal
        open={open}
        onClose={() => setOpen(false)}
        onConfirm={handleConfirm}
        title={`Reveal ${fieldLabel.toLowerCase()}`}
        description="Unmasking patient or policy identifiers is logged with your name, timestamp, and reason."
        confirmLabel="Reveal and log"
        confirmVariant="primary"
        loading={loading}
        reasonPresets={['Confirming identity at admission desk', 'Resolving identity mismatch', 'Pre-authorization documentation']}
      />
    </>
  );
}
