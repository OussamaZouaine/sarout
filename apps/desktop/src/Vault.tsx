import { IconAlertTriangle, IconLock } from '@tabler/icons-react';
import { invoke } from '@tauri-apps/api/core';
import { useEffect, useRef, useState } from 'react';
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

// Placeholder until the item list slice; it gives the unlock flow somewhere to land and a way to lock.
export function Vault({ onLocked }: { onLocked: () => void }) {
  const [error, setError] = useState<string | null>(null);
  const title = useRef<HTMLHeadingElement>(null);

  // The control that led here is gone; move focus so screen readers announce the new screen.
  useEffect(() => title.current?.focus(), []);

  // Returning the promise keeps the ui-sdk Button pending until the vault is locked.
  function lock() {
    return invoke('lock')
      .then(onLocked)
      .catch((e: unknown) => setError(String(e)));
  }

  return (
    <Card className="w-full max-w-md" role="region" aria-labelledby="vault-title">
      <CardHeader>
        <CardTitle>
          <h2 id="vault-title" ref={title} tabIndex={-1} className="outline-none">
            Vault unlocked
          </h2>
        </CardTitle>
        <CardDescription>Your logins will show here.</CardDescription>
      </CardHeader>
      {error && (
        <CardContent>
          <Alert variant="destructive">
            <IconAlertTriangle />
            <AlertDescription>{error}</AlertDescription>
          </Alert>
        </CardContent>
      )}
      <CardFooter>
        <Button variant="outline" className="w-full" onClick={lock}>
          <IconLock data-icon="inline-start" aria-hidden />
          Lock
        </Button>
      </CardFooter>
    </Card>
  );
}
