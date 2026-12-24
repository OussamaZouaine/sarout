import { IconAlertTriangle } from '@tabler/icons-react';
import { invoke } from '@tauri-apps/api/core';
import { type FormEvent, useEffect, useRef, useState } from 'react';
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';
import { Field, FieldGroup, FieldLabel } from '@/components/ui/field';
import { Input } from '@/components/ui/input';
import { Spinner } from '@/components/ui/spinner';
import { GateHeader } from './Gate';
import { checkDrawn } from './Logo';

export function Unlock({
  notice,
  onUnlocked,
  onUseKit,
}: {
  notice?: string;
  onUnlocked: (kit: string | null) => void;
  onUseKit: () => void;
}) {
  const [hello, setHello] = useState(false);
  const [password, setPassword] = useState('');
  const [busy, setBusy] = useState(false);
  const [open, setOpen] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const passwordInput = useRef<HTMLInputElement>(null);
  const refocusPassword = useRef(false);

  // Disabling the field while unlocking drops focus to <body>, so a failed attempt puts it back
  // once the field is enabled again.
  useEffect(() => {
    if (!busy && refocusPassword.current) {
      refocusPassword.current = false;
      passwordInput.current?.focus();
      passwordInput.current?.select();
    }
  }, [busy]);

  useEffect(() => {
    // On failure the screen just doesn't mention Hello; unlocking reports the real error.
    invoke<{ on: boolean }>('hello_status').then(
      (status) => setHello(status.on),
      () => {},
    );
  }, []);

  async function submit(event: FormEvent) {
    event.preventDefault();
    setError(null);
    setBusy(true);
    let kit: string | null;
    try {
      kit = await invoke<string | null>('unlock', { password });
    } catch (e) {
      setError(String(e));
      refocusPassword.current = true;
      setBusy(false);
      return;
    }
    setPassword('');
    setOpen(true);
    await checkDrawn();
    onUnlocked(kit);
  }

  return (
    <>
      <GateHeader
        id="unlock-title"
        title="Unlock your vault"
        description={`${notice ? `${notice} ` : ''}Enter your master password${hello ? ', then confirm with Windows Hello' : ''}.`}
        keyState={open ? 'open' : error ? 'wrong' : 'idle'}
      />
      <form aria-labelledby="unlock-title" onSubmit={submit}>
        <FieldGroup>
          <Field>
            <FieldLabel htmlFor="password">Master password</FieldLabel>
            <Input
              ref={passwordInput}
              id="password"
              className={error ? 'shake' : undefined}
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
            {busy && <Spinner data-icon="inline-start" aria-hidden />}
            {busy ? 'Unlocking…' : 'Unlock'}
          </Button>
          {hello && error?.includes('Windows Hello') && (
            <Button type="button" variant="link" onClick={onUseKit}>
              Use your emergency kit instead
            </Button>
          )}
        </FieldGroup>
      </form>
    </>
  );
}
