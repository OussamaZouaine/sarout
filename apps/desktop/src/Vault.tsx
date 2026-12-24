import {
  IconAlertTriangle,
  IconDownload,
  IconKey,
  IconLayoutGrid,
  IconLock,
  IconNote,
  IconPlus,
  IconSearch,
  IconSettings,
  IconWand,
} from '@tabler/icons-react';
import { invoke } from '@tauri-apps/api/core';
import { cn } from 'cn';
import { type KeyboardEvent, type ReactNode, useEffect, useRef, useState } from 'react';
import { Alert, AlertDescription } from '@/components/ui/alert';
import { Button } from '@/components/ui/button';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Input } from '@/components/ui/input';
import { Spinner } from '@/components/ui/spinner';
import { ItemDetail, when } from './ItemDetail';
import { ItemForm } from './ItemForm';
import type { ItemSummary } from './items';
import { chord, dialogOpen } from './keys';
import { Logo } from './Logo';
import { Monogram } from './Monogram';
import { Settings } from './Settings';
import { Kbd, Shortcuts } from './Shortcuts';
import { UnreadableItem } from './UnreadableItem';

type Filter = 'all' | 'login' | 'note' | 'generated';
type Mode =
  | { kind: 'view' }
  | { kind: 'edit'; id: string }
  | { kind: 'new'; type: 'login' | 'note' }
  | { kind: 'settings' };

const FILTERS: { value: Filter; label: string; icon: typeof IconKey }[] = [
  { value: 'all', label: 'All', icon: IconLayoutGrid },
  { value: 'login', label: 'Logins', icon: IconKey },
  { value: 'note', label: 'Notes', icon: IconNote },
  { value: 'generated', label: 'Generated', icon: IconWand },
];

const isField = (target: EventTarget | null) =>
  target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement;

// "All" is the items the user made; the generator's history has its own list.
const inFilter = (item: ItemSummary, filter: Filter) =>
  filter === 'all' ? item.kind !== 'generated' : item.kind === filter;

const SIDEBAR_BUTTON =
  'flex h-8 w-full items-center gap-2 rounded-lg px-2.5 text-sm font-medium text-muted-foreground outline-none hover:bg-muted hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring aria-pressed:bg-accent aria-pressed:text-accent-foreground';

export function Vault({ onLocked }: { onLocked: () => void }) {
  const [items, setItems] = useState<ItemSummary[] | null>(null);
  const [reloads, setReloads] = useState(0);
  const [query, setQuery] = useState('');
  const [filter, setFilter] = useState<Filter>('all');
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [mode, setMode] = useState<Mode>({ kind: 'view' });
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState<{ what: string; n: number } | null>(null);
  const [announce, setAnnounce] = useState('');
  const [menuOpen, setMenuOpen] = useState(false);
  const [changingPassword, setChangingPassword] = useState(false);
  const [help, setHelp] = useState(false);
  // The item a first press of Delete asked about.
  const [deleting, setDeleting] = useState<string | null>(null);
  const details = useRef<HTMLElement>(null);
  const search = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLUListElement>(null);
  const detailTitle = useRef<HTMLHeadingElement>(null);
  const settingsButton = useRef<HTMLButtonElement>(null);
  // Where focus goes once the next render has the element: the detail heading or the list.
  const focusNext = useRef<'detail' | 'list' | null>(null);

  useEffect(() => {
    let stale = false;
    invoke<ItemSummary[]>('list_items')
      .then((l) => {
        if (stale) return;
        setItems(l);
        setError(null);
      })
      .catch((e: unknown) => !stale && setError(String(e)));
    return () => {
      stale = true;
    };
  }, [reloads]);

  // The browser extension saves items while the window is in the background.
  useEffect(() => {
    // Not the reload above: it clears the error on screen.
    const reload = () => void invoke<ItemSummary[]>('list_items').then(setItems, () => {});
    window.addEventListener('focus', reload);
    return () => window.removeEventListener('focus', reload);
  }, []);

  const q = query.trim().toLowerCase();
  function matching(text: string) {
    const found = (items ?? []).filter(
      (i) =>
        inFilter(i, filter) &&
        (!text || i.title.toLowerCase().includes(text) || i.subtitle.toLowerCase().includes(text)),
    );
    // The history reads newest first.
    if (filter === 'generated') found.sort((a, b) => b.updated_at - a.updated_at);
    return found;
  }
  const shown = matching(q);
  // From all items, not `shown`: an item just saved stays in the details even when the filter or
  // search hides it in the list (and a pending focus move to it can't fire later).
  const selected = items?.find((i) => i.id === selectedId) ?? null;
  const selectedShown = selected && shown.includes(selected);
  const viewing = mode.kind === 'view';
  // Nothing to lose: the list, search and new items work from Settings too, which they close.
  const free = viewing || (mode.kind === 'settings' && !changingPassword);

  useEffect(() => {
    if (focusNext.current === 'detail' && detailTitle.current) {
      detailTitle.current.focus();
      focusNext.current = null;
    } else if (focusNext.current === 'list') {
      // No list once the last item is gone; the search box is the next stable place.
      (list.current ?? search.current)?.focus();
      focusNext.current = null;
    }
  });

  useEffect(() => {
    if (!copied) return;
    const timer = setTimeout(() => setCopied(null), 30_000);
    return () => clearTimeout(timer);
  }, [copied]);

  useEffect(() => {
    if (selectedId) document.getElementById(`item-${selectedId}`)?.scrollIntoView({ block: 'nearest' });
  }, [selectedId]);

  // Emptied first so a second identical message is read out again.
  useEffect(() => {
    setAnnounce('');
    if (!copied) return;
    const timer = setTimeout(
      () => setAnnounce(`${copied.what} copied. The clipboard clears in 30 seconds.`),
      100,
    );
    return () => clearTimeout(timer);
  }, [copied]);

  const onCopied = (what: string) => {
    setError(null);
    setCopied((c) => ({ what, n: (c?.n ?? 0) + 1 }));
  };

  // A user's pick: drop any pending focus move and the last item's error.
  function select(id: string) {
    focusNext.current = null;
    setError(null);
    setDeleting(null);
    setSelectedId(id);
  }

  // The search box keeps the focus, with the top result picked so Enter and copy act on it.
  function searchFor(text: string) {
    setQuery(text);
    setDeleting(null);
    const needle = text.trim().toLowerCase();
    const top = needle && free ? matching(needle)[0] : undefined;
    if (top) select(top.id);
  }

  // Arrows, Home and End; null for any other key.
  function step(key: string) {
    const at = shown.findIndex((i) => i.id === selectedId);
    if (key === 'ArrowDown') return Math.min(at + 1, shown.length - 1);
    if (key === 'ArrowUp') return Math.max(at - 1, 0);
    if (key === 'Home') return 0;
    if (key === 'End') return shown.length - 1;
    return null;
  }

  function open(id: string) {
    select(id);
    if (mode.kind === 'settings') setMode({ kind: 'view' });
    // Already on screen: no render would move the focus.
    if (id === selectedId && detailTitle.current) detailTitle.current.focus();
    else focusNext.current = 'detail';
  }

  function deleteSelected(id: string) {
    if (deleting !== id) {
      setDeleting(id);
      return;
    }
    setDeleting(null);
    invoke('delete_item', { id }).then(
      () => {
        // Not `removed`: a form opened while this ran must stay.
        if (document.activeElement === list.current) focusNext.current = 'list';
        setItems((l) => l && l.filter((i) => i.id !== id));
        setSelectedId((s) => (s === id ? null : s));
        setReloads((n) => n + 1);
      },
      (e: unknown) => setError(String(e)),
    );
  }

  function toggleSettings() {
    if (mode.kind === 'edit' || mode.kind === 'new' || changingPassword) return;
    setError(null);
    setDeleting(null);
    if (mode.kind === 'settings') closeSettings();
    else setMode({ kind: 'settings' });
  }

  // Returning the promise keeps the ui-sdk Button pending until the vault is locked.
  function lock() {
    setError(null);
    return invoke('lock')
      .then(onLocked)
      .catch((e: unknown) => setError(String(e)));
  }

  function copyField(field: 'username' | 'password') {
    if (!selected || (selected.kind !== 'login' && selected.kind !== 'generated')) return;
    if (field === 'username' ? !selected.subtitle : !selected.has_password) return;
    invoke('copy_item_field', { id: selected.id, field }).then(
      () => onCopied(field === 'username' ? 'Username' : 'Password'),
      (e: unknown) => setError(String(e)),
    );
  }

  // Escape goes back one step. The form and the menu handle their own.
  function escape() {
    if (mode.kind === 'settings' && !changingPassword) closeSettings();
    else if (!viewing) return false;
    else if (deleting) setDeleting(null);
    else if (query) setQuery('');
    else if (details.current?.contains(document.activeElement)) (list.current ?? search.current)?.focus();
    else return false;
    return true;
  }

  // Returns false when the key is left to do what it normally does.
  function shortcut(pressed: string, target: EventTarget | null) {
    const filterAt = /^Ctrl\+([1-4])$/.exec(pressed);
    if (pressed === 'Ctrl+F' || pressed === 'Ctrl+K') {
      search.current?.focus();
      search.current?.select();
    } else if (pressed === 'Ctrl+L') {
      void lock();
    } else if (pressed === 'Ctrl+,') {
      toggleSettings();
    } else if (pressed === 'Ctrl+/' || pressed === 'Ctrl+Shift+/') {
      setHelp(true);
    } else if ((pressed === 'Ctrl+N' || pressed === 'Ctrl+Shift+N') && free) {
      setMode({ kind: 'new', type: pressed === 'Ctrl+N' ? 'login' : 'note' });
    } else if (filterAt && free) {
      setFilter(FILTERS[Number(filterAt[1]) - 1].value);
      setDeleting(null);
      if (mode.kind === 'settings') {
        setMode({ kind: 'view' });
        focusNext.current = 'list';
      }
    } else if (
      pressed === 'Ctrl+E' &&
      viewing &&
      (selected?.kind === 'login' || selected?.kind === 'note')
    ) {
      setMode({ kind: 'edit', id: selected.id });
    } else if ((pressed === 'Ctrl+C' || pressed === 'Ctrl+Shift+C') && viewing) {
      const inSearch = target === search.current;
      // Ctrl+C in a field, or on selected text, stays the normal copy.
      if (inSearch ? pressed === 'Ctrl+C' || !selectedShown : isField(target)) return false;
      if (window.getSelection()?.toString()) return false;
      copyField(pressed === 'Ctrl+C' ? 'username' : 'password');
    } else {
      return false;
    }
    return true;
  }

  // The shortcuts read this render's state; the listener is re-attached every render.
  useEffect(() => {
    function onKey(e: globalThis.KeyboardEvent) {
      const pressed = chord(e);
      if (!pressed || e.isComposing) return;
      if (pressed === 'Escape') {
        if (!e.defaultPrevented && !dialogOpen() && !menuOpen && escape()) e.preventDefault();
        return;
      }
      if (!e.ctrlKey || (dialogOpen() && pressed !== 'Ctrl+L')) return;
      if (!shortcut(pressed, e.target)) return;
      e.preventDefault();
      // A shortcut moves on without a click, so nothing else would close the New item menu.
      setMenuOpen(false);
    }
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  function onSearchKey(e: KeyboardEvent<HTMLInputElement>) {
    if (!shown.length || !free) return;
    // Home and End keep moving the caret.
    const next = e.key === 'ArrowDown' || e.key === 'ArrowUp' ? step(e.key) : null;
    if (next !== null) {
      e.preventDefault();
      select(shown[next].id);
    } else if (e.key === 'Enter' && !e.nativeEvent.isComposing) {
      e.preventDefault();
      open((selectedShown ? selected : shown[0]).id);
    }
  }

  function onListKey(e: KeyboardEvent<HTMLUListElement>) {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    // Typing starts a search.
    if (e.key.length === 1 && e.key !== ' ') {
      e.preventDefault();
      search.current?.focus();
      searchFor(e.key);
      return;
    }
    if (!shown.length) return;
    const next = step(e.key);
    if (next !== null) {
      e.preventDefault();
      select(shown[next].id);
    } else if (e.key === 'Enter' && selected) {
      e.preventDefault();
      detailTitle.current?.focus();
    } else if (e.key === 'Delete' && selectedShown && !e.repeat) {
      // Not on key repeat: holding the key must not confirm itself.
      e.preventDefault();
      deleteSelected(selected.id);
    }
  }

  function finishEdit(id: string | null, focus: 'detail' | 'list') {
    setMode({ kind: 'view' });
    setSelectedId(id);
    setReloads((n) => n + 1);
    focusNext.current = id ? focus : 'list';
  }

  function removed(id: string | null) {
    // Drop it now, so focus doesn't land on a list the reload is about to replace.
    setItems((l) => l && l.filter((i) => i.id !== id));
    finishEdit(null, 'list');
  }

  function closeSettings() {
    setMode({ kind: 'view' });
    settingsButton.current?.focus();
  }

  let detail: ReactNode;
  if (mode.kind === 'settings') {
    detail = (
      <Settings
        onClose={closeSettings}
        onImported={() => setReloads((n) => n + 1)}
        busy={changingPassword}
        onBusy={setChangingPassword}
      />
    );
  } else if (mode.kind !== 'view') {
    detail = (
      <ItemForm
        key={mode.kind === 'edit' ? mode.id : `new-${mode.type}`}
        target={mode.kind === 'edit' ? { id: mode.id } : { kind: mode.type }}
        updatedAt={mode.kind === 'edit' ? selected?.updated_at : undefined}
        onSaved={(id) => finishEdit(id, 'detail')}
        onDeleted={() => removed(mode.kind === 'edit' ? mode.id : null)}
        onCancel={() => finishEdit(mode.kind === 'edit' ? mode.id : selectedId, 'detail')}
        onCopied={onCopied}
      />
    );
  } else if (!items) {
    detail = error ? null : <Spinner aria-label="Loading items" className="m-auto" />;
  } else if (!items.some((i) => inFilter(i, 'all')) && filter !== 'generated' && !selected) {
    detail = (
      <Placeholder title="Your vault is empty" text="Add a login or a secure note to get started.">
        <div className="flex flex-wrap justify-center gap-2">
          <Button onClick={() => setMode({ kind: 'new', type: 'login' })}>
            <IconPlus data-icon="inline-start" aria-hidden />
            New login
          </Button>
          <Button variant="outline" onClick={() => setMode({ kind: 'new', type: 'note' })}>
            <IconNote data-icon="inline-start" aria-hidden />
            New note
          </Button>
          <Button variant="outline" onClick={toggleSettings}>
            <IconDownload data-icon="inline-start" aria-hidden />
            Import from browser
          </Button>
        </div>
      </Placeholder>
    );
  } else if (!selected) {
    detail = (
      <Placeholder title="No item selected" text="Pick an item from the list to see its details.">
        <dl className="grid grid-cols-[auto_auto] gap-x-4 gap-y-1.5 text-sm text-muted-foreground">
          {[
            ['Search', 'Ctrl+K'],
            ['New login', 'Ctrl+N'],
            ['Copy username', 'Ctrl+C'],
            ['Copy password', 'Ctrl+Shift+C'],
            ['Lock', 'Ctrl+L'],
            ['All shortcuts', 'Ctrl+/'],
          ].map(([what, keys]) => (
            <div key={what} className="contents">
              <dt className="text-right">{what}</dt>
              <dd>
                <Kbd>{keys}</Kbd>
              </dd>
            </div>
          ))}
        </dl>
      </Placeholder>
    );
  } else if (selected.kind === 'unreadable') {
    detail = (
      <UnreadableItem
        key={selected.id}
        item={selected}
        titleRef={detailTitle}
        onDeleted={() => removed(selected.id)}
        onError={setError}
      />
    );
  } else {
    detail = (
      <ItemDetail
        key={selected.id}
        item={selected}
        titleRef={detailTitle}
        onEdit={() => setMode({ kind: 'edit', id: selected.id })}
        onDeleted={() => removed(selected.id)}
        onCopied={onCopied}
        onError={setError}
      />
    );
  }

  return (
    <main className="vault-in flex h-svh bg-background text-foreground">
      <header className="flex w-45 shrink-0 flex-col gap-4 border-r bg-pane px-2 pt-4 pb-3">
        <h1 className="flex h-8 items-center gap-2 px-2.5 font-heading text-base font-semibold">
          <Logo className="size-5 text-primary" />
          Sarout
        </h1>
        {/* Inert while editing, like the list: the filter belongs to it. */}
        <div
          role="group"
          aria-label="Show"
          inert={!viewing}
          className={cn('flex flex-col gap-0.5', !viewing && 'opacity-60')}
        >
          {FILTERS.map((f) => (
            <button
              key={f.value}
              type="button"
              aria-pressed={filter === f.value}
              onClick={() => setFilter(f.value)}
              className={SIDEBAR_BUTTON}
            >
              <f.icon aria-hidden className="size-4" />
              {f.label}
              <span className="ml-auto text-xs font-normal tabular-nums">
                {(items ?? []).filter((i) => inFilter(i, f.value)).length}
              </span>
            </button>
          ))}
        </div>
        <div className="mt-auto flex flex-col gap-0.5">
          {/* Disabled while a form is open: leaving it would drop unsaved changes. */}
          <button
            ref={settingsButton}
            type="button"
            aria-pressed={mode.kind === 'settings'}
            disabled={mode.kind === 'edit' || mode.kind === 'new' || changingPassword}
            title="Settings (Ctrl+,)"
            onClick={toggleSettings}
            className={cn(SIDEBAR_BUTTON, 'disabled:pointer-events-none disabled:opacity-60')}
          >
            <IconSettings aria-hidden className="size-4" />
            Settings
          </button>
          <Button
            variant="ghost"
            title="Lock (Ctrl+L)"
            onClick={lock}
            className={cn(SIDEBAR_BUTTON, 'justify-start')}
          >
            <IconLock aria-hidden className="size-4" />
            Lock
          </Button>
        </div>
      </header>

      <div className="flex w-75 shrink-0 flex-col border-r">
        <div className="relative m-3 mt-4">
          <IconSearch
            aria-hidden
            className="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground"
          />
          <Input
            ref={search}
            type="search"
            aria-label="Search items"
            placeholder="Search"
            className="pr-14 pl-8"
            value={query}
            aria-controls="items"
            aria-activedescendant={selectedShown ? `item-${selected.id}` : undefined}
            autoFocus
            onValueChange={searchFor}
            onKeyDown={onSearchKey}
          />
          <Kbd className="pointer-events-none absolute top-1/2 right-2 -translate-y-1/2">Ctrl+K</Kbd>
        </div>
        {/* Inert while editing: picking another item there would drop unsaved changes. */}
        <nav
          aria-label="Items"
          inert={!viewing}
          className={cn('flex min-h-0 flex-1 flex-col', !viewing && 'opacity-60')}
        >
          {items && shown.length === 0 ? (
            <p className="px-4 py-6 text-center text-sm text-muted-foreground">
              {q
                ? 'Nothing matches.'
                : filter === 'generated'
                  ? 'No generated passwords yet.'
                  : 'No items yet.'}
            </p>
          ) : (
            <ul
              ref={list}
              id="items"
              role="listbox"
              aria-label="Items"
              tabIndex={0}
              aria-activedescendant={selectedShown ? `item-${selected.id}` : undefined}
              onKeyDown={onListKey}
              onBlur={() => setDeleting(null)}
              className="group/list min-h-0 flex-1 overflow-y-auto px-2 pb-2 outline-none"
            >
              {shown.map((item) => (
                <li
                  key={item.id}
                  id={`item-${item.id}`}
                  role="option"
                  aria-selected={item.id === selectedId}
                  onClick={() => select(item.id)}
                  className="flex h-13.5 cursor-default items-center gap-3 rounded-lg px-2.5 hover:bg-muted aria-selected:bg-accent aria-selected:text-accent-foreground group-focus-visible/list:aria-selected:ring-2 group-focus-visible/list:aria-selected:ring-ring/50"
                >
                  <Monogram kind={item.kind} title={item.title} className="size-8 text-sm" />
                  <span className="min-w-0">
                    <span className="block truncate text-sm font-medium">
                      {item.kind === 'unreadable' ? 'Unreadable item' : item.title || 'Untitled'}
                    </span>
                    <span className="block truncate text-xs text-muted-foreground">
                      {item.kind === 'login'
                        ? item.subtitle || 'No username'
                        : item.kind === 'note'
                          ? 'Secure note'
                          : item.kind === 'generated'
                            ? when.format(item.updated_at)
                            : 'Can’t be opened'}
                    </span>
                  </span>
                </li>
              ))}
            </ul>
          )}
        </nav>
        <div className="border-t p-3">
          <DropdownMenu open={menuOpen} onOpenChange={(open) => setMenuOpen(open)}>
            <DropdownMenuTrigger render={<Button className="w-full" disabled={!viewing} />}>
              <IconPlus data-icon="inline-start" aria-hidden />
              New item
            </DropdownMenuTrigger>
            {/* Once a form opens the trigger is disabled, and returning focus to it would land in Search. */}
            <DropdownMenuContent side="top" finalFocus={viewing ? 'trigger' : 'none'}>
              <DropdownMenuItem onClick={() => setMode({ kind: 'new', type: 'login' })}>
                <IconKey aria-hidden />
                Login
                <span className="ml-auto text-xs text-muted-foreground">Ctrl+N</span>
              </DropdownMenuItem>
              <DropdownMenuItem onClick={() => setMode({ kind: 'new', type: 'note' })}>
                <IconNote aria-hidden />
                Secure note
                <span className="ml-auto text-xs text-muted-foreground">Ctrl+Shift+N</span>
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
      </div>

      <section ref={details} aria-label="Details" className="flex min-w-0 flex-1 flex-col overflow-y-auto">
        <div className="mx-auto flex w-full max-w-2xl flex-1 flex-col gap-4 px-8 py-6">
          {error && (
            <Alert variant="destructive">
              <IconAlertTriangle />
              <AlertDescription>{error}</AlertDescription>
            </Alert>
          )}
          {viewing && selectedShown && deleting === selected.id && (
            // Scrolled to: a second press must not delete what the first never showed.
            <Alert variant="destructive" ref={(el) => el?.scrollIntoView({ block: 'nearest' })}>
              <IconAlertTriangle />
              <AlertDescription>
                Press Delete again to delete “{selected.title || 'this item'}”. This can’t be undone.
              </AlertDescription>
            </Alert>
          )}
          {detail}
        </div>
      </section>

      {help && <Shortcuts onClose={() => setHelp(false)} />}

      <p role="status" className="sr-only">
        {announce}
      </p>
      {copied && (
        // The status line above speaks for it.
        <div
          key={copied.n}
          aria-hidden
          className="toast-in pointer-events-none fixed right-0 bottom-5 left-120 mx-auto w-fit rounded-3xl border bg-popover text-sm text-popover-foreground shadow-lg"
        >
          <div className="flex items-center gap-2 px-4 py-2.5">
            <svg viewBox="0 0 20 20" className="size-5 -rotate-90" fill="none" strokeWidth="3.5">
              <circle cx="10" cy="10" r="8" className="stroke-muted" />
              <circle cx="10" cy="10" r="8" pathLength={1} className="drain stroke-primary" />
            </svg>
            <span className="font-medium">{copied.what} copied</span>
            <span className="text-muted-foreground">clears in 30 s</span>
          </div>
        </div>
      )}
    </main>
  );
}

function Placeholder({ title, text, children }: { title: string; text: string; children: ReactNode }) {
  return (
    <div className="m-auto flex flex-col items-center gap-4 text-center">
      <Logo className="size-10 text-muted-foreground opacity-40" />
      <div>
        <h2 className="font-heading text-lg font-semibold">{title}</h2>
        <p className="text-sm text-muted-foreground">{text}</p>
      </div>
      {children}
    </div>
  );
}
