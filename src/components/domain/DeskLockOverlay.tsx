import { Lock, LogOut } from 'lucide-react';
import { useState } from 'react';
import { useAuth } from '../../context/AuthContext';
import { BrandMark } from '../BrandMark';
import { Button, Field, Input } from '../ui/Primitives';

export function DeskLockOverlay() {
  const { session, isLocked, hasDeskPin, unlockDesk, saveDeskPin, signOut, startOidcSignIn } = useAuth();
  const [pin, setPin] = useState('');
  const [error, setError] = useState<string | null>(null);

  if (!isLocked || !session) return null;

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    if (!hasDeskPin) {
      if (pin.length >= 4) {
        saveDeskPin(pin);
      }
      unlockDesk();
      setPin('');
      return;
    }
    const ok = unlockDesk(pin);
    if (!ok) {
      setError('Incorrect desk PIN. Try again or sign in with SSO.');
    } else {
      setPin('');
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-canvas/95 p-6 backdrop-blur-sm">
      <div className="w-full max-w-sm rounded-lg border border-line-strong bg-surface p-6 shadow-lg">
        <div className="flex items-center gap-2.5">
          <BrandMark className="h-6 w-6 text-ink" />
          <span className="font-display text-base font-semibold text-ink">CareLink Agents</span>
        </div>
        <div className="mt-5 flex items-center gap-2 text-ink">
          <Lock className="h-4 w-4 text-muted" aria-hidden="true" />
          <h1 className="text-lg font-semibold">Desk locked</h1>
        </div>
        <p className="mt-1 text-sm text-muted">
          Signed in as <span className="font-medium text-ink">{session.full_name}</span>.{' '}
          {hasDeskPin ? 'Enter your 4-digit desk PIN to resume.' : 'Press unlock to continue, or optionally set a quick PIN below.'}
        </p>

        <form onSubmit={handleSubmit} className="mt-5 space-y-4">
          <Field label={hasDeskPin ? 'Desk PIN' : 'Set quick PIN (optional)'} error={error || undefined}>
            <Input
              type="password"
              inputMode="numeric"
              pattern="[0-9]*"
              maxLength={8}
              value={pin}
              onChange={(e) => setPin(e.target.value.replace(/\D/g, ''))}
              placeholder={hasDeskPin ? '••••' : '4–8 digits'}
              autoFocus
            />
          </Field>
          <Button variant="primary" type="submit" className="w-full">
            Unlock console
          </Button>
        </form>

        <div className="mt-4 flex items-center justify-between border-t border-line pt-4">
          {session.mode === 'oidc' ? (
            <button type="button" onClick={() => startOidcSignIn()} className="text-xs font-medium text-primary hover:underline">
              Re-authenticate with SSO
            </button>
          ) : (
            <span className="text-xs text-muted">Review mode</span>
          )}
          <button
            type="button"
            onClick={signOut}
            className="inline-flex items-center gap-1.5 text-xs font-medium text-muted hover:text-ink"
          >
            <LogOut className="h-3.5 w-3.5" aria-hidden="true" />
            Switch user
          </button>
        </div>
      </div>
    </div>
  );
}
