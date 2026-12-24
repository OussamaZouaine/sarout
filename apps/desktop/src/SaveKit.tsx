import { IconAlertTriangle, IconCheck } from '@tabler/icons-react';
import { invoke } from '@tauri-apps/api/core';
import { type MouseEvent, useState } from 'react';
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';

/** Saves the emergency kit as a PDF. The kit screen passes no password; Settings must. */
export function SaveKit({
  password,
  disabled,
  onSaved,
  onBusy,
}: {
  password?: string;
  disabled?: boolean;
  onSaved?: () => void;
  onBusy?: (busy: boolean) => void;
}) {
  const [savedTo, setSavedTo] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  // Returning the promise keeps the ui-sdk Button pending while the dialog is open.
  function save(event: MouseEvent) {
    event.preventDefault();
    setSavedTo(null);
    setError(null);
    onBusy?.(true);
    const now = new Date();
    const date = [now.getFullYear(), now.getMonth() + 1, now.getDate()]
      .map((n) => String(n).padStart(2, '0'))
      .join('-');
    return invoke<string | null>('save_kit_pdf', { date, current: password ?? null })
      .then(
        (path) => {
          setSavedTo(path);
          if (path) onSaved?.();
        },
        // Mirrors `session::ChangeError`; Tauri itself rejects with a plain string.
        (e: unknown) => setError(typeof e === 'string' ? e : (e as { message: string }).message),
      )
      .finally(() => onBusy?.(false));
  }

  return (
    <>
      <Button
        type={password === undefined ? 'button' : 'submit'}
        variant="outline"
        className="self-start"
        disabled={disabled || password === ''}
        onClick={save}
      >
        Save as PDF…
      </Button>
      {savedTo && (
        <Alert>
          <IconCheck />
          <AlertDescription className="break-all">
            Saved to {savedTo}. It shows your Secret Key to anyone who opens it: print it, then
            delete the file.
          </AlertDescription>
        </Alert>
      )}
      {error && (
        <Alert variant="destructive">
          <IconAlertTriangle />
          <AlertDescription>{error}</AlertDescription>
        </Alert>
      )}
    </>
  );
}
