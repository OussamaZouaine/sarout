import { expect, test, vi } from 'vitest';

import { view } from './menu';
import type { Store } from './save';

const ORIGIN = 'https://github.com';

function memory(): Store {
  const map = new Map<string, unknown>();
  return {
    get: async (key) => map.get(key),
    set: async (key, value) => void map.set(key, value),
    remove: async (key) => void map.delete(key),
  };
}

const app = (locked = false) =>
  vi.fn().mockImplementation(async ({ type }: { type: string }) => {
    if (type === 'status') return { id: 1, result: { locked } };
    if (locked) return { id: 1, error: 'locked' };
    if (type === 'list_logins') return { id: 1, result: [] };
    return { id: 1, result: { password: `made-${Math.random()}` } };
  });

test('opens no menu on a page without logins, and says when the vault is locked', async () => {
  expect(await view(memory(), app(), 1, ORIGIN, 'login')).toBeNull();
  expect(await view(memory(), app(true), 1, ORIGIN, 'login')).toEqual({ state: 'locked' });
});

test('keeps one generated password per tab and origin until another is asked for', async () => {
  const store = memory();
  const ask = app();
  const password = async (origin: string, again = false) => {
    const shown = await view(store, ask, 1, origin, 'signup', { again });
    return shown?.state === 'generate' ? shown.password : undefined;
  };

  const first = await password(ORIGIN);
  expect(await password(ORIGIN)).toBe(first);
  expect(await password(ORIGIN, true)).not.toBe(first);
  expect(await password('https://example.com')).not.toBe(first);
  expect(await view(store, app(true), 1, 'https://example.com', 'signup')).toEqual({
    state: 'locked',
  });
});

test('forgets a generated password in time, and replaces one too long for the field', async () => {
  const store = memory();
  const ask = app();
  const expire = vi.fn();
  const first = await view(store, ask, 1, ORIGIN, 'signup', { expire });
  expect(expire).toHaveBeenCalledWith('made:1', expect.any(Number));
  expect(await view(store, ask, 1, ORIGIN, 'signup', { maxLength: 8 })).not.toEqual(first);
});
