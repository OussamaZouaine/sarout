import { IconCopy, IconEye, IconEyeOff, IconPencil } from '@tabler/icons-react';
import { invoke } from '@tauri-apps/api/core';
import { type ReactNode, type Ref, useEffect, useState } from 'react';
import { Button } from '@/components/ui/button';
import { Spinner } from '@/components/ui/spinner';
import { CopyButton } from './CopyButton';
import type { ItemData, ItemSummary } from './items';
import { chord, dialogOpen } from './keys';
import { Monogram } from './Monogram';
import { Secret } from './Secret';

export const when = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' });

export function ItemDetail({
  item,
  titleRef,
  onEdit,
  onDeleted,
  onCopied,
  onError,
}: {
  item: ItemSummary;
  titleRef: Ref<HTMLHeadingElement>;
  onEdit: () => void;
  onDeleted: () => void;
  onCopied: (what: string) => void;
  onError: (message: string) => void;
}) {
  const [data, setData] = useState<ItemData | null>(null);
  const [reveal, setReveal] = useState(false);
  const [failed, setFailed] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);

  useEffect(() => {
    let stale = false;
    setFailed(false);
    invoke<ItemData>('get_item', { id: item.id })
      .then((d) => !stale && setData(d))
      .catch((e: unknown) => {
        if (stale) return;
        setFailed(true);
        onError(String(e));
      });
    return () => {
      stale = true;
    };
    // onError is a fresh closure each render; listing it would refetch on every render.
  }, [item.id, item.updated_at]);

  const hidden = data?.type === 'login' || data?.type === 'generated' ? data.password : '';
  useEffect(() => {
    if (!hidden) return;
    function onKey(e: KeyboardEvent) {
      if (chord(e) !== 'Ctrl+H' || dialogOpen()) return;
      e.preventDefault();
      setReveal((r) => !r);
    }
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [hidden]);

  const title = item.title || 'Untitled';
  const login = data?.type === 'login' ? data : null;
  const secret = data?.type === 'login' || data?.type === 'generated' ? data : null;
  const notes = data && data.type !== 'generated' ? data.notes : '';
  const site = login?.urls[0];
  const copy = (field: 'username' | 'password') => () =>
    invoke('copy_item_field', { id: item.id, field });

  return (
    <article aria-labelledby="detail-title" className="flex flex-col gap-6">
      <header className="flex items-center gap-4">
        <Monogram kind={item.kind} title={title} className="size-12 text-xl" />
        <div className="min-w-0 flex-1">
          <h2
            id="detail-title"
            ref={titleRef}
            tabIndex={-1}
            className="truncate font-heading text-2xl font-semibold tracking-tight outline-none"
          >
            {title}
          </h2>
          <p className="truncate text-sm text-muted-foreground">
            {item.kind === 'note'
              ? 'Secure note'
              : item.kind === 'generated'
                ? 'Generated password'
                : site
                  ? hostOf(site)
                  : 'Login'}
          </p>
        </div>
        {item.kind === 'generated' ? (
          <Button
            variant="destructive"
            onBlur={() => setConfirmDelete(false)}
            onClick={() =>
              confirmDelete
                ? invoke('delete_item', { id: item.id }).then(onDeleted, (e: unknown) =>
                    onError(String(e)),
                  )
                : setConfirmDelete(true)
            }
          >
            {confirmDelete ? 'Confirm delete' : 'Delete'}
          </Button>
        ) : (
          <Button variant="outline" onClick={onEdit} title="Edit (Ctrl+E)">
            <IconPencil data-icon="inline-start" aria-hidden />
            Edit
          </Button>
        )}
      </header>

      {!data ? (
        // The vault's error alert says why.
        failed ? null : (
          <Spinner aria-label="Loading the item" />
        )
      ) : (
        <dl className="divide-y rounded-3xl border bg-card">
          {login && (
            <Row label="Username">
              <span className="truncate">{login.username || <Empty />}</span>
              <span className="ml-auto flex shrink-0">
                <CopyButton
                  label="Copy username"
                  what="Username"
                  icon={IconCopy}
                  disabled={!login.username}
                  copy={copy('username')}
                  onCopied={onCopied}
                  onError={onError}
                />
              </span>
            </Row>
          )}
          {secret && (
            <Row label="Password">
              {!secret.password ? (
                <Empty />
              ) : reveal ? (
                <Secret value={secret.password} />
              ) : (
                <>
                  <span aria-hidden className="tracking-widest">
                    ••••••••••••
                  </span>
                  <span className="sr-only">Hidden</span>
                </>
              )}
              <span className="ml-auto flex shrink-0">
                <Button
                  variant="ghost"
                  size="icon"
                  aria-label={reveal ? 'Hide password' : 'Show password'}
                  aria-pressed={reveal}
                  title={reveal ? 'Hide password (Ctrl+H)' : 'Show password (Ctrl+H)'}
                  disabled={!secret.password}
                  onClick={() => setReveal(!reveal)}
                >
                  {reveal ? <IconEyeOff aria-hidden /> : <IconEye aria-hidden />}
                </Button>
                <CopyButton
                  label="Copy password"
                  what="Password"
                  icon={IconCopy}
                  disabled={!secret.password}
                  copy={copy('password')}
                  onCopied={onCopied}
                  onError={onError}
                />
              </span>
            </Row>
          )}
          {login && (
            <Row label={login.urls.length > 1 ? 'Websites' : 'Website'}>
              {login.urls.length ? (
                <span className="flex min-w-0 flex-col">
                  {login.urls.map((url) => (
                    <span key={url} className="truncate">
                      {url}
                    </span>
                  ))}
                </span>
              ) : (
                <Empty />
              )}
            </Row>
          )}
          {(notes || data.type === 'note') && (
            <Row label="Notes">
              <span className="whitespace-pre-wrap">{notes || <Empty />}</span>
            </Row>
          )}
        </dl>
      )}

      <footer className="text-xs text-muted-foreground">
        {data && data.created_at > 0 && <>Created {when.format(data.created_at)} · </>}
        Edited {when.format(item.updated_at)}
      </footer>
    </article>
  );
}

function Row({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex min-h-14 flex-col justify-center gap-0.5 px-4 py-2.5">
      <dt className="text-xs text-muted-foreground">{label}</dt>
      <dd className="flex min-w-0 items-center gap-2 text-base">{children}</dd>
    </div>
  );
}

function Empty() {
  return <span className="text-muted-foreground">None</span>;
}

function hostOf(url: string) {
  try {
    return new URL(url.includes('://') ? url : `https://${url}`).host || url;
  } catch {
    return url;
  }
}
