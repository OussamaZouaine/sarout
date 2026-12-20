import { IconAlertTriangle, IconKey } from '@tabler/icons-react';
import { invoke } from '@tauri-apps/api/core';
import { type FormEvent, useEffect, useRef, useState } from 'react';
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';
import {
  Card,
  CardContent,
  CardDescription,
  CardFooter,
  CardHeader,
  CardTitle,
} from '@/components/ui/card';
import { Checkbox } from '@/components/ui/checkbox';
import { Field, FieldError, FieldGroup, FieldLabel } from '@/components/ui/field';
import { Input } from '@/components/ui/input';
import { Spinner } from '@/components/ui/spinner';

type Step = { kind: 'form' } | { kind: 'creating' } | { kind: 'kit'; kit: string };

export function Onboarding({ onDone }: { onDone: () => void }) {
  const [step, setStep] = useState<Step>({ kind: 'form' });
  const [password, setPassword] = useState('');
  const [confirm, setConfirm] = useState('');
  const [mismatch, setMismatch] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);
  const kitTitle = useRef<HTMLHeadingElement>(null);
  const passwordInput = useRef<HTMLInputElement>(null);
  const confirmInput = useRef<HTMLInputElement>(null);
  const refocusPassword = useRef(false);

  // The focused submit button disappears with the form; move focus so screen readers announce the kit.
  // Disabling the fields while creating drops focus to <body>, so a failed attempt puts it back on
  // the password once the fields are enabled again.
  useEffect(() => {
    if (step.kind === 'kit') kitTitle.current?.focus();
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

  // Returning the promise keeps the ui-sdk Button pending, so a double click sends one call.
  function confirmSaved() {
    return invoke('confirm_kit_saved')
      .then(onDone)
      .catch((e: unknown) => setError(String(e)));
  }

  if (step.kind === 'kit') {
    return (
      <Card className="w-full max-w-md" role="region" aria-labelledby="kit-title">
        <CardHeader>
          <CardTitle>
            <h2 id="kit-title" ref={kitTitle} tabIndex={-1} className="outline-none">
              Save your emergency kit
            </h2>
          </CardTitle>
          <CardDescription>
            Opening this vault on another device needs your Secret Key and your master password.
          </CardDescription>
        </CardHeader>
        <CardContent className="flex flex-col gap-4">
          <div className="flex items-center gap-3 rounded-2xl bg-muted p-4">
            <IconKey aria-hidden className="shrink-0 text-muted-foreground" />
            <p className="font-mono text-sm tracking-wide break-all select-all">{step.kit}</p>
          </div>
          {/* Static advice: the Alert's default role="alert" would talk over the focused kit title. */}
          <Alert role="note">
            <IconAlertTriangle />
            <AlertTitle>Write it down and keep it somewhere safe</AlertTitle>
            <AlertDescription>Sarout can't recover your Secret Key or master password.</AlertDescription>
          </Alert>
          <Field orientation="horizontal">
            <Checkbox
              id="kit-saved"
              checked={saved}
              onCheckedChange={(next) => setSaved(next === true)}
            />
            <FieldLabel htmlFor="kit-saved">I've saved my Secret Key somewhere safe</FieldLabel>
          </Field>
          {error && (
            <Alert variant="destructive">
              <IconAlertTriangle />
              <AlertDescription>{error}</AlertDescription>
            </Alert>
          )}
        </CardContent>
        <CardFooter>
          <Button className="w-full" disabled={!saved} onClick={confirmSaved}>
            Continue
          </Button>
        </CardFooter>
      </Card>
    );
  }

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
