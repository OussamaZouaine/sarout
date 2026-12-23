// What the background script does with a submitted form, until the user answers the prompt.

import type { Submitted } from './capture';
import { type Ask, call, type Failure } from './logins';

/** `browser.storage.session`: in memory, and out of reach of pages and content scripts. */
export interface Store {
  get(key: string): Promise<unknown>;
  set(key: string, value: unknown): Promise<void>;
  remove(key: string): Promise<void>;
}

/** How long a submitted password is held for an answer. */
export const LIVES_MS = 120_000;

type Check =
  | { state: 'locked' }
  | { state: 'new' }
  | { state: 'changed'; item_id: string; title: string; username: string };

interface Pending extends Submitted {
  origin: string;
  at: number;
  /** A slow answer must not bring back a login that was answered or replaced meanwhile. */
  id: string;
  check: Check | { state: 'checking' };
}

/** What the prompt shows. Never the password. */
export interface Offer {
  state: Check['state'];
  site: string;
  username: string;
  title: string;
}

const saveKey = (tab: number) => `save:${tab}`;

async function fresh<T extends { at: number }>(store: Store, key: string): Promise<T | undefined> {
  const value = (await store.get(key)) as T | undefined;
  if (value && Date.now() - value.at < LIVES_MS) return value;
  if (value) await store.remove(key);
  return undefined;
}

/** Whether the tab has a prompt to show. */
export async function waiting(store: Store, tab: number) {
  const pending = await fresh<Pending>(store, saveKey(tab));
  return pending !== undefined && pending.check.state !== 'checking';
}

/** Asks the app what the stored login is. Resolves to whether there is something to offer. */
async function judge(store: Store, ask: Ask, tab: number, entry: Pending) {
  const { origin, username, password, id } = entry;
  const answer = await call(ask, { type: 'check_login', url: origin, username, password });
  const current = (await store.get(saveKey(tab))) as Pending | undefined;
  if (current?.id !== id) return false;

  let check: Check | { state: 'same' } | undefined;
  if (!('error' in answer)) check = answer.result as Check | { state: 'same' };
  else if (answer.error === 'locked') check = { state: 'locked' };
  // The user may be restarting the app in order to unlock it.
  else if (entry.check.state === 'locked' && answer.error !== 'refused_page') check = entry.check;

  if (!check || check.state === 'same') {
    await store.remove(saveKey(tab));
    return false;
  }
  await store.set(saveKey(tab), { ...entry, check } satisfies Pending);
  return true;
}

/** `origin` must come from the browser (`sender.origin`). */
export async function onSubmitted(
  store: Store,
  ask: Ask,
  tab: number,
  origin: string,
  { username, password }: Submitted,
): Promise<boolean> {
  const at = Date.now();
  // A multi-step login names the account on one page and takes the password on the next.
  if (!password) {
    await store.set(`user:${tab}`, { origin, username, at });
    return false;
  }
  if (!username) {
    const seen = await fresh<{ origin: string; username: string; at: number }>(store, `user:${tab}`);
    if (seen?.origin === origin) username = seen.username;
  }
  const entry: Pending = {
    origin,
    username,
    password,
    at,
    id: crypto.randomUUID(),
    check: { state: 'checking' },
  };
  await store.set(saveKey(tab), entry);
  return judge(store, ask, tab, entry);
}

export async function offer(store: Store, ask: Ask, tab: number): Promise<Offer | null> {
  let pending = await fresh<Pending>(store, saveKey(tab));
  // The vault may have been unlocked since.
  if (pending?.check.state === 'locked') {
    await judge(store, ask, tab, pending);
    pending = await fresh<Pending>(store, saveKey(tab));
  }
  if (!pending || pending.check.state === 'checking') return null;
  const { origin, username, check } = pending;
  return {
    state: check.state,
    site: new URL(origin).hostname,
    username: check.state === 'changed' ? check.username : username,
    title: check.state === 'changed' ? check.title : '',
  };
}

export async function accept(store: Store, ask: Ask, tab: number): Promise<Failure | { ok: true }> {
  const pending = await fresh<Pending>(store, saveKey(tab));
  if (!pending || pending.check.state === 'checking') return { error: 'expired' };
  // Taken before asking, so a second click can't save it twice.
  await store.remove(saveKey(tab));
  const { origin, username, password, check } = pending;
  const item_id = check.state === 'changed' ? check.item_id : undefined;
  const answer = await call(ask, { type: 'save_login', url: origin, username, password, item_id });
  if (!('error' in answer)) return { ok: true };
  if (!(await store.get(saveKey(tab)))) {
    const next = answer.error === 'locked' ? { state: 'locked' as const } : check;
    await store.set(saveKey(tab), { ...pending, check: next } satisfies Pending);
  }
  return answer;
}

export const dismiss = (store: Store, tab: number) => store.remove(saveKey(tab));
