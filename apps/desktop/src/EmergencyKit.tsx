import { IconAlertTriangle, IconKey } from '@tabler/icons-react';
import { invoke } from '@tauri-apps/api/core';
import { useEffect, useRef, useState } from 'react';
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';
import { Checkbox } from '@/components/ui/checkbox';
import { Field, FieldLabel } from '@/components/ui/field';
import { copySecret } from './copy';
import { GateHeader } from './Gate';
import { SaveKit } from './SaveKit';

export function EmergencyKit({
  kit,
  step,
  onDone,
}: {
  kit: string;
  step?: string;
  onDone: () => void;
}) {
  const [saved, setSaved] = useState(false);
  const [copied, setCopied] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const title = useRef<HTMLHeadingElement>(null);

  // The control that led here (a submit button) is gone; move focus so screen readers announce the kit.
  useEffect(() => title.current?.focus(), []);

  // On the document: Ctrl+A selects the key along with the rest of the page.
  useEffect(() => {
    const onCopy = (e: ClipboardEvent) => copySecret(e, () => setCopied(true), setError);
    document.addEventListener('copy', onCopy);
    return () => document.removeEventListener('copy', onCopy);
  }, []);

  // Returning the promise keeps the ui-sdk Button pending, so a double click sends one call.
  function confirmSaved() {
    return invoke('confirm_kit_saved')
      .then(onDone)
      .catch((e: unknown) => setError(String(e)));
  }

  return (
    <section aria-labelledby="kit-title" className="flex flex-col gap-6">
      <GateHeader
        id="kit-title"
        step={step}
        title="Save your emergency kit"
        description="Opening this vault on another device needs your Secret Key and your master password."
        titleRef={title}
      />
      <div className="flex items-center gap-3 rounded-3xl border bg-card p-4">
        <IconKey aria-hidden className="shrink-0 text-brass" />
        <p className="font-mono text-sm tracking-wide select-all">{kit}</p>
      </div>
      <p role="status" className="-mt-3 text-sm text-muted-foreground empty:hidden">
        {copied && 'Copied. The clipboard clears 30 seconds after a copy.'}
      </p>
      <SaveKit />
      {/* Static advice: the Alert's default role="alert" would talk over the focused kit title. */}
      <Alert role="note">
        <IconAlertTriangle />
        <AlertTitle>Write it down and keep it somewhere safe</AlertTitle>
        <AlertDescription>Sarout can't recover your Secret Key or master password.</AlertDescription>
      </Alert>
      <Field orientation="horizontal">
        <Checkbox id="kit-saved" checked={saved} onCheckedChange={(next) => setSaved(next === true)} />
        <FieldLabel htmlFor="kit-saved">I've saved my Secret Key somewhere safe</FieldLabel>
      </Field>
      {error && (
        <Alert variant="destructive">
          <IconAlertTriangle />
          <AlertDescription>{error}</AlertDescription>
        </Alert>
      )}
      <Button size="lg" className="w-full" disabled={!saved} onClick={confirmSaved}>
        Continue
      </Button>
    </section>
  );
}
