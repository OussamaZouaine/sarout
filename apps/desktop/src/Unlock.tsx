import { IconAlertTriangle } from '@tabler/icons-react';
import { invoke } from '@tauri-apps/api/core';
import { type FormEvent, useEffect, useRef, useState } from 'react';
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';
import { Field, FieldGroup, FieldLabel } from '@/components/ui/field';
import { Input } from '@/components/ui/input';
import { Spinner } from '@/components/ui/spinner';
import { GateHeader } from './Gate';
import { KHATAM_OPEN_MS, type KhatamState, prefersReducedMotion } from './Khatam';

export function Unlock({
  notice,
  onUnlocked,
}: {
  notice?: string;
  onUnlocked: (kit: string | null) => void;
}) {
  const [password, setPassword] = useState('');
  const [khatam, setKhatam] = useState<KhatamState>('still');
  const [shake, setShake] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const passwordInput = useRef<HTMLInputElement>(null);
  const refocusPassword = useRef(false);
  const busy = khatam !== 'still';

  // Disabling the field while unlocking drops focus to <body>, so a failed attempt puts it back
  // once the field is enabled again.
  useEffect(() => {
    if (!busy && refocusPassword.current) {
      refocusPassword.current = false;
      passwordInput.current?.focus();
      passwordInput.current?.select();
    }
  }, [busy]);

  async function submit(event: FormEvent) {
    event.preventDefault();
    setError(null);
    setKhatam('turning');
    let kit: string | null;
    try {
      kit = await invoke<string | null>('unlock', { password });
    } catch (e) {
      setError(String(e));
      setShake((n) => n + 1);
      refocusPassword.current = true;
      setKhatam('still');
      return;
    }
    setPassword('');
    setKhatam('open');
    // Let the key finish turning before the vault replaces this screen.
    if (!prefersReducedMotion()) await new Promise((r) => setTimeout(r, KHATAM_OPEN_MS));
    onUnlocked(kit);
  }

  return (
    <>
      <GateHeader
        id="unlock-title"
        title="Unlock your vault"
        description={notice ? `${notice} Enter your master password.` : 'Enter your master password.'}
        khatam={khatam}
        shake={shake}
      />
      <form aria-labelledby="unlock-title" onSubmit={submit}>
        <FieldGroup>
          <Field>
            <FieldLabel htmlFor="password">Master password</FieldLabel>
            <Input
              ref={passwordInput}
              id="password"
              type="password"
              autoFocus
              autoComplete="current-password"
              value={password}
              onValueChange={setPassword}
              disabled={busy}
              aria-describedby={error ? 'unlock-error' : undefined}
              required
            />
          </Field>
          {error && (
            <Alert variant="destructive" id="unlock-error">
              <IconAlertTriangle />
              <AlertDescription>{error}</AlertDescription>
            </Alert>
          )}
          <Button type="submit" size="lg" className="w-full" disabled={busy}>
            {khatam === 'turning' && <Spinner data-icon="inline-start" aria-hidden />}
            {khatam === 'turning' ? 'Unlocking…' : 'Unlock'}
          </Button>
        </FieldGroup>
      </form>
    </>
  );
}
