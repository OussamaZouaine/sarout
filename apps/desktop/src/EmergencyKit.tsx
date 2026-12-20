import { IconAlertTriangle, IconKey } from '@tabler/icons-react';
import { invoke } from '@tauri-apps/api/core';
import { useEffect, useRef, useState } from 'react';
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
import { Field, FieldLabel } from '@/components/ui/field';

export function EmergencyKit({ kit, onDone }: { kit: string; onDone: () => void }) {
  const [saved, setSaved] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const title = useRef<HTMLHeadingElement>(null);

  // The control that led here (a submit button) is gone; move focus so screen readers announce the kit.
  useEffect(() => title.current?.focus(), []);

  // Returning the promise keeps the ui-sdk Button pending, so a double click sends one call.
  function confirmSaved() {
    return invoke('confirm_kit_saved')
      .then(onDone)
      .catch((e: unknown) => setError(String(e)));
  }

  return (
    <Card className="w-full max-w-md" role="region" aria-labelledby="kit-title">
      <CardHeader>
        <CardTitle>
          <h2 id="kit-title" ref={title} tabIndex={-1} className="outline-none">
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
          <p className="font-mono text-sm tracking-wide break-all select-all">{kit}</p>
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
