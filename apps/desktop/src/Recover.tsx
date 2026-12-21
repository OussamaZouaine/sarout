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

export function Recover({ notice, onUnlocked }: { notice?: string; onUnlocked: () => void }) {
  const [secretKey, setSecretKey] = useState('');
  const [password, setPassword] = useState('');
  const [khatam, setKhatam] = useState<KhatamState>('still');
  const [shake, setShake] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const keyInput = useRef<HTMLInputElement>(null);
  const passwordInput = useRef<HTMLInputElement>(null);
  const refocus = useRef<HTMLInputElement | null>(null);
  const busy = khatam !== 'still';

  // Disabling the fields while unlocking drops focus to <body>, so a failed attempt puts it back
  // once they are enabled again.
  useEffect(() => {
    if (!busy && refocus.current) {
      refocus.current.focus();
      refocus.current.select();
      refocus.current = null;
    }
  }, [busy]);

  async function submit(event: FormEvent) {
    event.preventDefault();
    setError(null);
    setKhatam('turning');
    try {
      await invoke('recover', { secretKey, password });
    } catch (e) {
      const message = String(e);
      setError(message);
      setShake((n) => n + 1);
      // Both key errors name the Secret Key alone; a failed decryption means the password.
      refocus.current = message.includes('wrong master password')
        ? passwordInput.current
        : keyInput.current;
      setKhatam('still');
      return;
    }
    setSecretKey('');
    setPassword('');
    setKhatam('open');
    if (!prefersReducedMotion()) await new Promise((r) => setTimeout(r, KHATAM_OPEN_MS));
    onUnlocked();
  }

  const describedBy = error ? 'recover-error' : undefined;
  return (
    <>
      <GateHeader
        id="recover-title"
        title="Enter your Secret Key"
        description={`${notice ? `${notice} ` : ''}This Windows account doesn't have your Secret Key. Type it from your emergency kit.`}
        khatam={khatam}
        shake={shake}
      />
      <form aria-labelledby="recover-title" onSubmit={submit}>
        <FieldGroup>
          <Field>
            <FieldLabel htmlFor="secret-key">Secret Key</FieldLabel>
            <Input
              ref={keyInput}
              id="secret-key"
              className="font-mono"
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
            {khatam === 'turning' && <Spinner data-icon="inline-start" aria-hidden />}
            {khatam === 'turning' ? 'Unlocking…' : 'Unlock'}
          </Button>
        </FieldGroup>
      </form>
    </>
  );
}
