// What the background script does with a submitted form, until the user answers the prompt.

import type { Submitted } from './capture';
import { type Ask, call, type Failure } from './logins';

/** `browser.storage.session`: in memory, and out of reach of pages and content scripts. */
export interface Store {
  get(key: string): Promise<unknown>;
  set(key: string, value: unknown): Promise<void>;
  remove(key: string): Promise<void>;
}

// How long a submitted password is held for an answer.
const LIVES_MS = 120_000;

type Check =
  | { state: 'locked' }
  | { state: 'new' }
  | { state: 'changed'; item_id: string; title: string; username: string };

interface Pending extends Submitted {
  origin: string;
  at: number;
  check: Check;
}

/** What the prompt shows. Never the password. */
export interface Offer {
  state: Check['state'];
  site: string;
  username: string;
  title: string;
}

async function fresh<T extends { at: number }>(store: Store, key: string): Promise<T | undefined> {
  const value = (await store.get(key)) as T | undefined;
  if (value && Date.now() - value.at < LIVES_MS) return value;
  if (value) await store.remove(key);
  return undefined;
}

/** Asks the app what the submitted login is. Resolves to whether there is something to offer. */
async function judge(
  store: Store,
  ask: Ask,
  tab: number,
  { origin, username, password, at }: Omit<Pending, 'check'>,
) {
  const key = `save:${tab}`;
  const answer = await call(ask, { type: 'check_login', url: origin, username, password });
  const check =
    'error' in answer
      ? answer.error === 'locked' && { state: 'locked' as const }
      : (answer.result as Check | { state: 'same' });
  if (!check || check.state === 'same') {
    await store.remove(key);
    return false;
  }
  await store.set(key, { origin, username, password, at, check } satisfies Pending);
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
  return judge(store, ask, tab, { origin, username, password, at });
}

export async function offer(store: Store, ask: Ask, tab: number): Promise<Offer | null> {
  const key = `save:${tab}`;
  let pending = await fresh<Pending>(store, key);
  // The vault may have been unlocked since.
  if (pending?.check.state === 'locked') {
    await judge(store, ask, tab, pending);
    pending = await fresh<Pending>(store, key);
  }
  if (!pending) return null;
  const { origin, username, check } = pending;
  return {
    state: check.state,
    site: new URL(origin).hostname,
    username: check.state === 'changed' ? check.username : username,
    title: check.state === 'changed' ? check.title : '',
  };
}

export async function accept(store: Store, ask: Ask, tab: number): Promise<Failure | { ok: true }> {
  const pending = await fresh<Pending>(store, `save:${tab}`);
  if (!pending) return { error: 'expired' };
  const { origin, username, password, check } = pending;
  const item_id = check.state === 'changed' ? check.item_id : undefined;
  const answer = await call(ask, { type: 'save_login', url: origin, username, password, item_id });
  if ('error' in answer) return answer;
  await dismiss(store, tab);
  return { ok: true };
}

export const dismiss = (store: Store, tab: number) => store.remove(`save:${tab}`);
