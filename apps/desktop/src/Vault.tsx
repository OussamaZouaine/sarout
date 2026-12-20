import {
  IconAlertTriangle,
  IconKey,
  IconLock,
  IconNote,
  IconPassword,
  IconPlus,
  IconUser,
} from '@tabler/icons-react';
import { invoke } from '@tauri-apps/api/core';
import { useEffect, useRef, useState } from 'react';
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Spinner } from '@/components/ui/spinner';
import { CopyButton } from './CopyButton';
import { ItemForm } from './ItemForm';
import type { ItemSummary } from './items';

type View =
  | { kind: 'list' }
  | { kind: 'form'; target: { id: string } | { kind: 'login' | 'note' } };

export function Vault({ onLocked }: { onLocked: () => void }) {
  const [view, setView] = useState<View>({ kind: 'list' });
  const [items, setItems] = useState<ItemSummary[] | null>(null);
  const [query, setQuery] = useState('');
  const [error, setError] = useState<string | null>(null);
  const title = useRef<HTMLHeadingElement>(null);
  const listing = view.kind === 'list';

  // Reloading on every return to the list also picks up what the form just saved or deleted.
  useEffect(() => {
    if (!listing) return;
    let stale = false;
    invoke<ItemSummary[]>('list_items')
      .then((list) => {
        if (stale) return;
        setItems(list);
        setError(null);
      })
      .catch((e: unknown) => !stale && setError(String(e)));
    return () => {
      stale = true;
    };
  }, [listing]);

  // The control that led here is gone; move focus so screen readers announce the new screen.
  useEffect(() => {
    if (listing) title.current?.focus();
  }, [listing]);

  // Returning the promise keeps the ui-sdk Button pending until the vault is locked.
  function lock() {
    setError(null);
    return invoke('lock')
      .then(onLocked)
      .catch((e: unknown) => setError(String(e)));
  }

  if (view.kind === 'form') {
    return <ItemForm target={view.target} onBack={() => setView({ kind: 'list' })} />;
  }

  const q = query.trim().toLowerCase();
  const shown = items?.filter(
    (i) => !q || i.title.toLowerCase().includes(q) || i.subtitle.toLowerCase().includes(q),
  );

  return (
    <Card className="w-full max-w-lg" role="region" aria-labelledby="vault-title">
      <CardHeader className="flex flex-row items-center justify-between gap-2">
        <CardTitle>
          <h2 id="vault-title" ref={title} tabIndex={-1} className="outline-none">
            Your items
          </h2>
        </CardTitle>
        <div className="flex gap-2">
          <Button onClick={() => setView({ kind: 'form', target: { kind: 'login' } })}>
            <IconPlus data-icon="inline-start" aria-hidden />
            Login
          </Button>
          <Button
            variant="outline"
            onClick={() => setView({ kind: 'form', target: { kind: 'note' } })}
          >
            <IconPlus data-icon="inline-start" aria-hidden />
            Note
          </Button>
          <Button variant="outline" size="icon" aria-label="Lock" onClick={lock}>
            <IconLock aria-hidden />
          </Button>
        </div>
      </CardHeader>
      <CardContent className="flex flex-col gap-4">
        <Input
          type="search"
          aria-label="Search items"
          placeholder="Search"
          value={query}
          onValueChange={setQuery}
        />
        {error && (
          <Alert variant="destructive">
            <IconAlertTriangle />
            <AlertDescription>{error}</AlertDescription>
          </Alert>
        )}
        {!shown ? (
          error ? null : <Spinner aria-label="Loading items" />
        ) : shown.length === 0 ? (
          <p className="py-6 text-center text-sm text-muted-foreground">
            {items?.length ? 'Nothing matches your search.' : 'No items yet. Add your first login.'}
          </p>
        ) : (
          <ul className="flex flex-col gap-1">
            {shown.map((item) => (
              <li key={item.id} className="flex items-center gap-1">
                <button
                  type="button"
                  className="flex min-w-0 flex-1 items-center gap-3 rounded-xl px-3 py-2 text-left outline-none hover:bg-muted focus-visible:ring-3 focus-visible:ring-ring/30"
                  onClick={() => setView({ kind: 'form', target: { id: item.id } })}
                >
                  {item.kind === 'login' ? (
                    <IconKey className="size-5 shrink-0 text-muted-foreground" aria-hidden />
                  ) : (
                    <IconNote className="size-5 shrink-0 text-muted-foreground" aria-hidden />
                  )}
                  <span className="min-w-0">
                    <span className="block truncate text-sm font-medium">
                      {item.title || 'Untitled'}
                    </span>
                    {item.subtitle && (
                      <span className="block truncate text-xs text-muted-foreground">
                        {item.subtitle}
                      </span>
                    )}
                  </span>
                </button>
                {item.kind === 'login' && (
                  <>
                    <CopyButton
                      label={`Copy username for ${item.title || 'Untitled'}`}
                      what="Username"
                      icon={IconUser}
                      disabled={!item.subtitle}
                      copy={() => invoke('copy_item_field', { id: item.id, field: 'username' })}
                      onResult={setError}
                    />
                    <CopyButton
                      label={`Copy password for ${item.title || 'Untitled'}`}
                      what="Password"
                      icon={IconPassword}
                      disabled={!item.has_password}
                      copy={() => invoke('copy_item_field', { id: item.id, field: 'password' })}
                      onResult={setError}
                    />
                  </>
                )}
              </li>
            ))}
          </ul>
        )}
      </CardContent>
    </Card>
  );
}
