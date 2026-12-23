import { afterEach, expect, test, vi } from 'vitest';

import { submission } from './capture';
import { accept, dismiss, offer, onSubmitted, type Store, waiting } from './save';

const TAB = 7;
const ORIGIN = 'https://github.com';
const typed = { username: 'example-user', password: 'example-password' };

function memory(): Store {
  const map = new Map<string, unknown>();
  return {
    get: async (key) => map.get(key),
    set: async (key, value) => void map.set(key, value),
    remove: async (key) => void map.delete(key),
  };
}

const answers = (...replies: object[]) => {
  const ask = vi.fn();
  for (const reply of replies) ask.mockResolvedValueOnce({ id: 1, ...reply });
  return ask;
};

afterEach(() => vi.useRealTimers());

test('offers to update a changed login, then saves it under its item', async () => {
  const store = memory();
  const changed = { state: 'changed', item_id: 'a', title: 'GitHub', username: 'Example-User' };
  const ask = answers({ result: changed }, { result: { item_id: 'a' } });

  expect(await onSubmitted(store, ask, TAB, ORIGIN, typed)).toBe(true);
  const shown = await offer(store, ask, TAB);
  expect(shown).toEqual({
    state: 'changed',
    site: 'github.com',
    username: 'Example-User',
    title: 'GitHub',
  });
  expect(await accept(store, ask, TAB)).toEqual({ ok: true });
  expect(ask).toHaveBeenLastCalledWith({
    id: 1,
    type: 'save_login',
    url: ORIGIN,
    ...typed,
    item_id: 'a',
  });
  expect(await offer(store, ask, TAB)).toBeNull();
});

test('says nothing about a login that is already saved', async () => {
  const store = memory();
  const ask = answers({ result: { state: 'same' } });

  expect(await onSubmitted(store, ask, TAB, ORIGIN, typed)).toBe(false);
  expect(await offer(store, ask, TAB)).toBeNull();
});

test('a locked vault holds the login until it is unlocked, for two minutes', async () => {
  vi.useFakeTimers();
  const store = memory();
  const ask = answers({ error: 'locked' }, { error: 'locked' }, { result: { state: 'new' } });

  expect(await onSubmitted(store, ask, TAB, ORIGIN, typed)).toBe(true);
  expect((await offer(store, ask, TAB))?.state).toBe('locked');
  expect((await offer(store, ask, TAB))?.state).toBe('new');

  vi.advanceTimersByTime(120_000);
  expect(await offer(store, ask, TAB)).toBeNull();
  expect(await accept(store, ask, TAB)).toEqual({ error: 'expired' });
});

test('the username of the first step goes with the password of the second, on one site', async () => {
  const store = memory();
  const ask = answers({ result: { state: 'new' } }, { result: { state: 'new' } });
  const first = { username: 'example-user', password: '' };
  const second = { username: '', password: 'example-password' };

  expect(await onSubmitted(store, ask, TAB, ORIGIN, first)).toBe(false);
  await onSubmitted(store, ask, TAB, ORIGIN, second);
  await onSubmitted(store, ask, TAB, 'https://evil.example', second);

  expect(ask.mock.calls.map(([request]) => request.username)).toEqual(['example-user', '']);
});

test('a second click saves nothing twice, and a failed save can be tried again', async () => {
  const store = memory();
  const ask = answers(
    { result: { state: 'new' } },
    { error: 'locked' },
    { error: 'app_unavailable' },
    { result: { state: 'new' } },
    { result: { item_id: 'a' } },
  );
  await onSubmitted(store, ask, TAB, ORIGIN, typed);

  expect(await accept(store, ask, TAB)).toEqual({ error: 'locked' });
  // Restarting the app to unlock it doesn't lose the login.
  expect((await offer(store, ask, TAB))?.state).toBe('locked');
  expect((await offer(store, ask, TAB))?.state).toBe('new');
  expect(await accept(store, ask, TAB)).toEqual({ ok: true });
  expect(await accept(store, ask, TAB)).toEqual({ error: 'expired' });
});

test('a slow check does not bring back a login that was dismissed', async () => {
  const store = memory();
  const ask = vi.fn().mockImplementation(async () => {
    await dismiss(store, TAB);
    return { id: 1, result: { state: 'new' } };
  });

  expect(await onSubmitted(store, ask, TAB, ORIGIN, typed)).toBe(false);
  expect(await waiting(store, TAB)).toBe(false);
});

const input = (type: string, name: string, value: string) =>
  ({ type, autocomplete: '', name, value, form: null }) as HTMLInputElement;

test('reads the new password of a signup or change form, when both entries match', () => {
  const user = input('email', 'email', 'a@example.com');
  const signup = [user, input('password', 'password', 'x1'), input('password', 'confirm', 'x1')];
  const change = [
    input('password', 'current_password', 'old'),
    input('password', 'new_password', 'x2'),
    input('password', 'confirm', 'x2'),
  ];

  expect(submission(signup)).toEqual({ username: 'a@example.com', password: 'x1' });
  expect(submission(change)).toEqual({ username: '', password: 'x2' });
  expect(submission([...change.slice(0, 2), input('password', 'confirm', 'typo')])).toBeUndefined();
});

test('reads a login, and nothing from a password field left empty', () => {
  const user = input('text', 'username', 'example-user');

  expect(submission([user, input('password', 'password', 'pw')])).toEqual({
    username: 'example-user',
    password: 'pw',
  });
  expect(submission([user, input('password', 'password', '')])).toBeUndefined();
});
