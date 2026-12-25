import { IconAlertTriangle, IconCopy, IconEye, IconEyeOff, IconWand } from '@tabler/icons-react';
import { invoke } from '@tauri-apps/api/core';
import { type ClipboardEvent, type FormEvent, useEffect, useState } from 'react';
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';
import { Field, FieldGroup, FieldLabel } from '@/components/ui/field';
import { Input } from '@/components/ui/input';
import { Spinner } from '@/components/ui/spinner';
import { Textarea } from '@/components/ui/textarea';
import { copySecret } from './copy';
import { CopyButton } from './CopyButton';
import { Generator } from './Generator';
import { type Editable, blankItem } from './items';
import { chord, dialogOpen } from './keys';

type Target = { id: string } | { kind: Editable['type'] };

// The empty website slot the field keeps while typing is not a change.
const snapshot = (item: Editable) =>
  JSON.stringify(item.type === 'login' ? { ...item, urls: item.urls.filter(Boolean) } : item);

export function ItemForm({
  target,
  updatedAt,
  onSaved,
  onDeleted,
  onCancel,
  onCopied,
}: {
  target: Target;
  /** Of the item being edited, so a save doesn't undo a newer one from the browser. */
  updatedAt?: number;
  onSaved: (id: string) => void;
  onDeleted: () => void;
  onCancel: () => void;
  onCopied: (what: string) => void;
}) {
  const id = 'id' in target ? target.id : null;
  // As it was when the form opened: the list reloads underneath.
  const [loaded] = useState(updatedAt);
  const [data, setData] = useState<Editable | null>(() =>
    'kind' in target ? blankItem(target.kind) : null,
  );
  // As opened, to tell whether leaving would lose anything.
  const [original, setOriginal] = useState(() => (data ? snapshot(data) : ''));
  const [discarding, setDiscarding] = useState(false);
  const [reveal, setReveal] = useState(false);
  const [generating, setGenerating] = useState(false);
  const [busy, setBusy] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (id === null) return;
    let stale = false;
    invoke<Editable>('get_item', { id })
      .then((item) => {
        if (stale) return;
        setData(item);
        setOriginal(snapshot(item));
      })
      .catch((e: unknown) => !stale && setError(String(e)));
    return () => {
      stale = true;
    };
  }, [id]);

  function patch(change: Partial<Editable>) {
    setDiscarding(false);
    setData((d) => (d ? ({ ...d, ...change } as Editable) : d));
  }

  async function run<T>(action: () => Promise<T>, then: (result: T) => void) {
    setError(null);
    setBusy(true);
    let result: T;
    try {
      result = await action();
    } catch (e) {
      setError(String(e));
      setBusy(false);
      return;
    }
    then(result);
  }

  function submit(event: FormEvent) {
    event.preventDefault();
    if (!data) return;
    // The Website field keeps an empty first slot while it is being edited; drop it on save.
    const clean = data.type === 'login' ? { ...data, urls: data.urls.filter(Boolean) } : data;
    void run(() => invoke<string>('save_item', { id, data: clean, loaded }), onSaved);
  }

  // With unsaved changes, the first try only warns.
  function leave() {
    if (data && !discarding && snapshot(data) !== original) setDiscarding(true);
    else onCancel();
  }

  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      const pressed = chord(e);
      if (!pressed || e.isComposing || dialogOpen()) return;
      if (pressed === 'Escape') {
        if (e.defaultPrevented) return;
        // Not on key repeat: holding the key must not discard.
        if (e.repeat || busy) return;
        if (generating) {
          setGenerating(false);
          document.getElementById('item-password')?.focus();
        } else leave();
      } else if (pressed === 'Ctrl+S') {
        if (!busy) document.querySelector<HTMLFormElement>('#item-form')?.requestSubmit();
      } else if (pressed === 'Ctrl+G' && data?.type === 'login') {
        setGenerating(!generating);
      } else if (pressed === 'Ctrl+H' && data?.type === 'login') {
        setReveal(!reveal);
      } else {
        return;
      }
      e.preventDefault();
    }
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  const copyPassword = (e: ClipboardEvent) => copySecret(e, () => onCopied('Password'), setError);

  const heading = id ? 'Edit item' : data?.type === 'note' ? 'New note' : 'New login';

  return (
    <section aria-labelledby="item-title" className="flex flex-col gap-6">
      <h2 id="item-title" className="font-heading text-xl font-semibold">
        {heading}
      </h2>
      <div>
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
                  // Mounts only once the item has loaded, so this works for edits too.
                  autoFocus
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
                        onCopied={onCopied}
                        onError={setError}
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
                        // Hidden, the browser refuses to copy it at all.
                        onCopy={reveal ? copyPassword : undefined}
                        onCut={reveal ? copyPassword : undefined}
                      />
                      <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        aria-label={reveal ? 'Hide password' : 'Show password'}
                        aria-pressed={reveal}
                        title={reveal ? 'Hide password (Ctrl+H)' : 'Show password (Ctrl+H)'}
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
                        onCopied={onCopied}
                        onError={setError}
                      />
                      <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        aria-label="Generate a password"
                        title="Generate a password (Ctrl+G)"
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
      </div>
      <div className="flex gap-2">
        {id && data && (
          <Button
            type="button"
            variant="destructive"
            disabled={busy}
            onBlur={() => !busy && setConfirmDelete(false)}
            onClick={() =>
              confirmDelete
                ? void run(() => invoke('delete_item', { id }), onDeleted)
                : setConfirmDelete(true)
            }
          >
            {confirmDelete ? 'Confirm delete' : 'Delete'}
          </Button>
        )}
        <Button
          type="button"
          variant="outline"
          className="ml-auto"
          // The second click of a double click must not confirm the discard.
          onClick={(e) => e.detail < 2 && leave()}
          disabled={busy}
        >
          {discarding ? 'Discard changes' : 'Cancel'}
        </Button>
        <Button type="submit" form="item-form" title="Save (Ctrl+S)" disabled={busy || !data}>
          {busy && <Spinner data-icon="inline-start" aria-hidden />}
          Save
        </Button>
      </div>
      <p role="status" className="-mt-3 text-right text-sm text-muted-foreground empty:hidden">
        {discarding && 'Unsaved changes. Press Esc again to discard them.'}
      </p>
    </section>
  );
}
