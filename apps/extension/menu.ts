// What the inline menu offers under a field. Rules: docs/FILL.md ("Inline menu").

import { type Ask, call, type Login } from './logins';
import type { Store } from './save';

export type Kind = 'login' | 'signup';

export type View =
  | { state: 'locked' }
  | { state: 'logins'; site: string; logins: Login[] }
  | { state: 'generate'; site: string; password: string };

// The same password for the confirmation field and after a reload. A new one each time would
// push the earlier ones out of the app's history.
const REUSE_MS = 600_000;

/** Has `key` removed from the store at `when`. */
export type Expire = (key: string, when: number) => unknown;

interface Made {
  origin: string;
  password: string;
  at: number;
}

/**
 * Null when there is nothing to offer, so no menu opens. `origin` must come from the browser
 * (`sender.origin`).
 */
export async function view(
  store: Store,
  ask: Ask,
  tab: number,
  origin: string,
  kind: Kind,
  {
    maxLength,
    again = false,
    expire,
  }: { maxLength?: number; again?: boolean; expire?: Expire } = {},
): Promise<View | null> {
  const site = new URL(origin).hostname;
  const failed = (error: string) => (error === 'locked' ? { state: 'locked' as const } : null);

  if (kind === 'login') {
    const answer = await call(ask, { type: 'list_logins', url: origin });
    if ('error' in answer) return failed(answer.error);
    const logins = answer.result as Login[];
    return Array.isArray(logins) && logins.length ? { state: 'logins', site, logins } : null;
  }

  const key = `made:${tab}`;
  const made = (await store.get(key)) as Made | undefined;
  const fits = made && (!maxLength || made.password.length <= maxLength);
  if (!again && fits && made.origin === origin && Date.now() - made.at < REUSE_MS) {
    // Not offered while locked: the menu would say something the app no longer would.
    const status = await call(ask, { type: 'status' });
    if ('error' in status) return null;
    if ((status.result as { locked?: boolean }).locked) return { state: 'locked' };
    return { state: 'generate', site, password: made.password };
  }
  const answer = await call(ask, { type: 'generate', url: origin, max_length: maxLength });
  if ('error' in answer) return failed(answer.error);
  const { password } = answer.result as { password?: unknown };
  if (typeof password !== 'string') return null;
  const at = Date.now();
  await store.set(key, { origin, password, at } satisfies Made);
  await expire?.(key, at + REUSE_MS);
  return { state: 'generate', site, password };
}
