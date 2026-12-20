import { IconAlertTriangle } from '@tabler/icons-react';
import { invoke } from '@tauri-apps/api/core';
import { type FormEvent, useEffect, useRef, useState } from 'react';
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';
import {
  Card,
  CardContent,
  CardDescription,
  CardFooter,
  CardHeader,
  CardTitle,
} from '@/components/ui/card';
import { Field, FieldError, FieldGroup, FieldLabel } from '@/components/ui/field';
import { Input } from '@/components/ui/input';
import { Spinner } from '@/components/ui/spinner';
import { EmergencyKit } from './EmergencyKit';

type Step = { kind: 'form' } | { kind: 'creating' } | { kind: 'kit'; kit: string };

export function Onboarding({ onDone }: { onDone: () => void }) {
  const [step, setStep] = useState<Step>({ kind: 'form' });
  const [password, setPassword] = useState('');
  const [confirm, setConfirm] = useState('');
  const [mismatch, setMismatch] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const passwordInput = useRef<HTMLInputElement>(null);
  const confirmInput = useRef<HTMLInputElement>(null);
  const refocusPassword = useRef(false);

  // Disabling the fields while creating drops focus to <body>, so a failed attempt puts it back on
  // the password once the fields are enabled again.
  useEffect(() => {
    if (step.kind === 'form' && refocusPassword.current) {
      refocusPassword.current = false;
      passwordInput.current?.focus();
      passwordInput.current?.select();
    }
  }, [step.kind]);

  async function submit(event: FormEvent) {
    event.preventDefault();
    // The length rule lives in sarout-core and fails before the KDF runs, so it isn't repeated here.
    setError(null);
    if (password !== confirm) {
      setMismatch(true);
      confirmInput.current?.focus();
      confirmInput.current?.select();
      return;
    }
    setMismatch(false);
    setStep({ kind: 'creating' });
    try {
      const kit = await invoke<string>('create_vault', { password });
      setPassword('');
      setConfirm('');
      setStep({ kind: 'kit', kit });
    } catch (e) {
      setError(String(e));
      refocusPassword.current = true;
      setStep({ kind: 'form' });
    }
  }

  if (step.kind === 'kit') return <EmergencyKit kit={step.kit} onDone={onDone} />;

  const creating = step.kind === 'creating';
  return (
    <Card className="w-full max-w-md">
      <CardHeader>
        <CardTitle>
          <h2 id="create-title">Create your vault</h2>
        </CardTitle>
        <CardDescription>
          Your master password unlocks Sarout. Nobody can reset it, so pick one you'll remember.
        </CardDescription>
      </CardHeader>
      <CardContent>
        <form id="create-vault" aria-labelledby="create-title" onSubmit={submit}>
          <FieldGroup>
            <Field>
              <FieldLabel htmlFor="password">Master password</FieldLabel>
              <Input
                ref={passwordInput}
                id="password"
                type="password"
                autoFocus
                autoComplete="new-password"
                value={password}
                onValueChange={setPassword}
                disabled={creating}
                aria-describedby={error ? 'create-error' : undefined}
                required
              />
            </Field>
            <Field data-invalid={mismatch ? true : undefined}>
              <FieldLabel htmlFor="confirm">Repeat master password</FieldLabel>
              <Input
                ref={confirmInput}
                id="confirm"
                type="password"
                autoComplete="new-password"
                value={confirm}
                onValueChange={setConfirm}
                disabled={creating}
                aria-invalid={mismatch ? true : undefined}
                required
              />
              {mismatch && <FieldError>The passwords don't match.</FieldError>}
            </Field>
            {error && (
              <Alert variant="destructive" id="create-error">
                <IconAlertTriangle />
                <AlertDescription>{error}</AlertDescription>
              </Alert>
            )}
          </FieldGroup>
        </form>
      </CardContent>
      <CardFooter>
        <Button type="submit" form="create-vault" className="w-full" disabled={creating}>
          {creating && <Spinner data-icon="inline-start" aria-hidden />}
          {creating ? 'Creating…' : 'Create vault'}
        </Button>
      </CardFooter>
    </Card>
  );
}
