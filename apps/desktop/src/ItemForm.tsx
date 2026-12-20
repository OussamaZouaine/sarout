import {
  IconAlertTriangle,
  IconArrowLeft,
  IconCopy,
  IconEye,
  IconEyeOff,
  IconWand,
} from '@tabler/icons-react';
import { invoke } from '@tauri-apps/api/core';
import { type FormEvent, useEffect, useRef, useState } from 'react';
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';
import {
  Card,
  CardContent,
  CardFooter,
  CardHeader,
  CardTitle,
} from '@/components/ui/card';
import { Field, FieldGroup, FieldLabel } from '@/components/ui/field';
import { Input } from '@/components/ui/input';
import { Spinner } from '@/components/ui/spinner';
import { Textarea } from '@/components/ui/textarea';
import { CopyButton } from './CopyButton';
import { Generator } from './Generator';
import { type ItemData, blankItem } from './items';

type Target = { id: string } | { kind: ItemData['type'] };

export function ItemForm({ target, onBack }: { target: Target; onBack: () => void }) {
  const id = 'id' in target ? target.id : null;
  const [data, setData] = useState<ItemData | null>(() =>
    'kind' in target ? blankItem(target.kind) : null,
  );
  const [reveal, setReveal] = useState(false);
  const [generating, setGenerating] = useState(false);
  const [busy, setBusy] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const title = useRef<HTMLHeadingElement>(null);

  useEffect(() => {
    if (id === null) return;
    let stale = false;
    invoke<ItemData>('get_item', { id })
      .then((item) => !stale && setData(item))
      .catch((e: unknown) => !stale && setError(String(e)));
    return () => {
      stale = true;
    };
  }, [id]);

  // The control that led here is gone; move focus so screen readers announce the new screen.
  // A new item starts in the Title field instead.
  useEffect(() => {
    if (data && id !== null) title.current?.focus();
  }, [data === null]);

  function patch(change: Partial<ItemData>) {
    setData((d) => (d ? ({ ...d, ...change } as ItemData) : d));
  }

  async function run(action: () => Promise<unknown>) {
    setError(null);
    setBusy(true);
    try {
      await action();
      onBack();
    } catch (e) {
      setError(String(e));
      setBusy(false);
    }
  }

  function submit(event: FormEvent) {
    event.preventDefault();
    if (!data) return;
    // The Website field keeps an empty first slot while it is being edited; drop it on save.
    const clean = data.type === 'login' ? { ...data, urls: data.urls.filter(Boolean) } : data;
    void run(() => invoke('save_item', { id, data: clean }));
  }

  const heading = id ? 'Edit item' : data?.type === 'note' ? 'New note' : 'New login';

  return (
    <Card className="w-full max-w-lg" role="region" aria-labelledby="item-title">
      <CardHeader>
        <CardTitle>
          <h2 id="item-title" ref={title} tabIndex={-1} className="outline-none">
            {heading}
          </h2>
        </CardTitle>
      </CardHeader>
      <CardContent>
        {!data ? (
          error ? null : <Spinner aria-label="Loading the item" />
        ) : (
          // noValidate: the browser's URL check rejects a bare host like github.com, which is fine to store.
          <form id="item-form" aria-labelledby="item-title" onSubmit={submit} noValidate>
            <FieldGroup>
              <Field>
                <FieldLabel htmlFor="item-name">Title</FieldLabel>
                <Input
                  id="item-name"
                  value={data.title}
                  onValueChange={(title) => patch({ title })}
                  autoFocus={!id}
                  required
                />
              </Field>
              {data.type === 'login' && (
                <>
                  <Field>
                    <FieldLabel htmlFor="item-url">Website</FieldLabel>
                    <Input
                      id="item-url"
                      type="url"
                      placeholder="https://example.com"
                      value={data.urls[0] ?? ''}
                      onValueChange={(url) => patch({ urls: [url, ...data.urls.slice(1)] })}
                    />
                  </Field>
                  <Field>
                    <FieldLabel htmlFor="item-user">Username</FieldLabel>
                    <div className="flex gap-2">
                      <Input
                        id="item-user"
                        autoComplete="off"
                        className="flex-1"
                        value={data.username}
                        onValueChange={(username) => patch({ username })}
                      />
                      <CopyButton
                        label="Copy username"
                        what="Username"
                        icon={IconCopy}
                        disabled={!data.username}
                        copy={() => invoke('copy_text', { text: data.username })}
                        onResult={setError}
                      />
                    </div>
                  </Field>
                  <Field>
                    <FieldLabel htmlFor="item-password">Password</FieldLabel>
                    <div className="flex gap-2">
                      <Input
                        id="item-password"
                        type={reveal ? 'text' : 'password'}
                        autoComplete="off"
                        className="flex-1"
                        value={data.password}
                        onValueChange={(password) => patch({ password })}
                      />
                      <Button
                        type="button"
                        variant="outline"
                        size="icon"
                        aria-label={reveal ? 'Hide password' : 'Show password'}
                        aria-pressed={reveal}
                        onClick={() => setReveal(!reveal)}
                      >
                        {reveal ? <IconEyeOff aria-hidden /> : <IconEye aria-hidden />}
                      </Button>
                      <CopyButton
                        label="Copy password"
                        what="Password"
                        icon={IconCopy}
                        disabled={!data.password}
                        copy={() => invoke('copy_text', { text: data.password })}
                        onResult={setError}
                      />
                      <Button
                        type="button"
                        variant="outline"
                        size="icon"
                        aria-label="Generate a password"
                        aria-expanded={generating}
                        onClick={() => setGenerating(!generating)}
                      >
                        <IconWand aria-hidden />
                      </Button>
                    </div>
                    {generating && (
                      <Generator
                        onUse={(password) => {
                          patch({ password });
                          setReveal(true);
                          setGenerating(false);
                        }}
                      />
                    )}
                  </Field>
                </>
              )}
              <Field>
                <FieldLabel htmlFor="item-notes">Notes</FieldLabel>
                <Textarea
                  id="item-notes"
                  rows={data.type === 'note' ? 8 : 3}
                  value={data.notes}
                  onChange={(e) => patch({ notes: e.target.value })}
                />
              </Field>
            </FieldGroup>
          </form>
        )}
        {error && (
          <Alert variant="destructive" className="mt-4">
            <IconAlertTriangle />
            <AlertDescription>{error}</AlertDescription>
          </Alert>
        )}
      </CardContent>
      <CardFooter className="flex gap-2">
        <Button type="button" variant="outline" onClick={onBack} disabled={busy}>
          <IconArrowLeft data-icon="inline-start" aria-hidden />
          Back
        </Button>
        {id && data && (
          <Button
            type="button"
            variant="destructive"
            disabled={busy}
            onBlur={() => !busy && setConfirmDelete(false)}
            onClick={() =>
              confirmDelete ? void run(() => invoke('delete_item', { id })) : setConfirmDelete(true)
            }
          >
            {confirmDelete ? 'Confirm delete' : 'Delete'}
          </Button>
        )}
        <Button type="submit" form="item-form" className="ml-auto" disabled={busy || !data}>
          {busy && <Spinner data-icon="inline-start" aria-hidden />}
          Save
        </Button>
      </CardFooter>
    </Card>
  );
}
