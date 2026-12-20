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
import { Field, FieldGroup, FieldLabel } from '@/components/ui/field';
import { Input } from '@/components/ui/input';
import { Spinner } from '@/components/ui/spinner';

export function Unlock({
  notice,
  onUnlocked,
}: {
  notice?: string;
  onUnlocked: (kit: string | null) => void;
}) {
  const [password, setPassword] = useState('');
  const [unlocking, setUnlocking] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const passwordInput = useRef<HTMLInputElement>(null);
  const refocusPassword = useRef(false);

  // Disabling the field while unlocking drops focus to <body>, so a failed attempt puts it back
  // once the field is enabled again.
  useEffect(() => {
    if (!unlocking && refocusPassword.current) {
      refocusPassword.current = false;
      passwordInput.current?.focus();
      passwordInput.current?.select();
    }
  }, [unlocking]);

  async function submit(event: FormEvent) {
    event.preventDefault();
    setError(null);
    setUnlocking(true);
    try {
      const kit = await invoke<string | null>('unlock', { password });
      setPassword('');
      onUnlocked(kit);
    } catch (e) {
      setError(String(e));
      refocusPassword.current = true;
      setUnlocking(false);
    }
  }

  return (
    <Card className="w-full max-w-md">
      <CardHeader>
        <CardTitle>
          <h2 id="unlock-title">Unlock your vault</h2>
        </CardTitle>
        <CardDescription>
          {notice ? `${notice} Enter your master password.` : 'Enter your master password.'}
        </CardDescription>
      </CardHeader>
      <CardContent>
        <form id="unlock-vault" aria-labelledby="unlock-title" onSubmit={submit}>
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
                disabled={unlocking}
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
          </FieldGroup>
        </form>
      </CardContent>
      <CardFooter>
        <Button type="submit" form="unlock-vault" className="w-full" disabled={unlocking}>
          {unlocking && <Spinner data-icon="inline-start" aria-hidden />}
          {unlocking ? 'Unlocking…' : 'Unlock'}
        </Button>
      </CardFooter>
    </Card>
  );
}
