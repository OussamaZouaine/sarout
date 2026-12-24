import { IconAlertTriangle } from '@tabler/icons-react';
import { invoke } from '@tauri-apps/api/core';
import { cn } from 'cn';
import { type FormEvent, useEffect, useRef, useState } from 'react';
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';
import { Field, FieldGroup, FieldLabel } from '@/components/ui/field';
import { Input } from '@/components/ui/input';
import { Spinner } from '@/components/ui/spinner';
import { GateHeader } from './Gate';
import { checkDrawn } from './Logo';

const isPasswordError = (message: string) => message.includes('wrong master password');

export function Recover({
  notice,
  onUnlocked,
  onBack,
}: {
  notice?: string;
  onUnlocked: () => void;
  // Given when the user came here from the unlock screen.
  onBack?: () => void;
}) {
  const [hello, setHello] = useState(false);
  const [secretKey, setSecretKey] = useState('');
  const [password, setPassword] = useState('');
  const [busy, setBusy] = useState(false);
  const [open, setOpen] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const keyInput = useRef<HTMLInputElement>(null);
  const passwordInput = useRef<HTMLInputElement>(null);
  const refocus = useRef<HTMLInputElement | null>(null);

  // Disabling the fields while unlocking drops focus to <body>, so a failed attempt puts it back
  // once they are enabled again.
  useEffect(() => {
    if (!busy && refocus.current) {
      refocus.current.focus();
      refocus.current.select();
      refocus.current = null;
    }
  }, [busy]);

  useEffect(() => {
    invoke<{ on: boolean }>('hello_status').then(
      (status) => setHello(status.on),
      () => {},
    );
  }, []);

  async function submit(event: FormEvent) {
    event.preventDefault();
    setError(null);
    setBusy(true);
    try {
      await invoke('recover', { secretKey, password });
    } catch (e) {
      const message = String(e);
      setError(message);
      // Both key errors name the Secret Key alone; a failed decryption means the password.
      refocus.current = isPasswordError(message) ? passwordInput.current : keyInput.current;
      setBusy(false);
      return;
    }
    setSecretKey('');
    setPassword('');
    setOpen(true);
    await checkDrawn();
    onUnlocked();
  }

  const describedBy = error ? 'recover-error' : undefined;
  return (
    <>
      <GateHeader
        id="recover-title"
        title="Enter your Secret Key"
        description={`${notice ? `${notice} ` : ''}${
          hello
            ? 'Type your Secret Key from your emergency kit. This turns Windows Hello off; you can turn it on again in Settings.'
            : "This Windows account doesn't have your Secret Key. Type it from your emergency kit."
        }`}
        keyState={open ? 'open' : error ? 'wrong' : 'idle'}
      />
      <form aria-labelledby="recover-title" onSubmit={submit}>
        <FieldGroup>
          <Field>
            <FieldLabel htmlFor="secret-key">Secret Key</FieldLabel>
            <Input
              ref={keyInput}
              id="secret-key"
              className={cn('font-mono', error && !isPasswordError(error) && 'shake')}
              placeholder="SR1-…"
              autoFocus
              autoComplete="off"
              autoCapitalize="characters"
              spellCheck={false}
              value={secretKey}
              onValueChange={(value) => {
                if (!secretKey && value) void invoke('secret_key_typed');
                setSecretKey(value);
              }}
              disabled={busy}
              aria-describedby={describedBy}
              required
            />
          </Field>
          <Field>
            <FieldLabel htmlFor="password">Master password</FieldLabel>
            <Input
              ref={passwordInput}
              id="password"
              className={error && isPasswordError(error) ? 'shake' : undefined}
              type="password"
              autoComplete="current-password"
              value={password}
              onValueChange={setPassword}
              disabled={busy}
              aria-describedby={describedBy}
              required
            />
          </Field>
          {error && (
            <Alert variant="destructive" id="recover-error">
              <IconAlertTriangle />
              <AlertDescription>{error}</AlertDescription>
            </Alert>
          )}
          <Button type="submit" size="lg" className="w-full" disabled={busy}>
            {busy && <Spinner data-icon="inline-start" aria-hidden />}
            {busy ? 'Unlocking…' : 'Unlock'}
          </Button>
          {onBack && (
            <Button type="button" variant="link" onClick={onBack} disabled={busy}>
              Back
            </Button>
          )}
        </FieldGroup>
      </form>
    </>
  );
}
