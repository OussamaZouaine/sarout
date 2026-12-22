import { expect, test, vi } from 'vitest';

import { fillLogin, findLoginFrames, onLoginFrame } from './frames';

const TAB = 7;
const picked = { origin: 'https://github.com', item_id: 'a' };
const login = { username: 'example-user', password: 'example-password' };
const app = () => vi.fn().mockResolvedValue({ id: 1, result: login });

const frame = (origin: string, tab = TAB) =>
  onLoginFrame({ origin, tab: { id: tab } } as Parameters<typeof onLoginFrame>[0]);

test('only the frame of the picked origin gets the login', async () => {
  const ask = app();
  const answers: unknown[] = [];
  const inject = async () => {
    for (const origin of ['https://evil-github.com', 'null', 'https://gist.github.com']) {
      answers.push(await frame(origin));
    }
    answers.push(await frame(picked.origin, TAB + 1));
    expect(ask).not.toHaveBeenCalled();
    answers.push(await frame(picked.origin));
    return [{ result: false }, { result: true }];
  };

  expect(await fillLogin(TAB, picked, inject, ask)).toEqual({ filled: true });

  expect(answers).toEqual([undefined, undefined, undefined, undefined, login]);
  expect(ask).toHaveBeenCalledExactlyOnceWith({
    id: 1,
    type: 'get_login',
    url: picked.origin,
    item_id: picked.item_id,
  });
});

test('a frame gets nothing without a click, or after one is used up', async () => {
  expect(await frame(picked.origin)).toBeUndefined();

  const nothing = async () => [{ result: false }];
  expect(await fillLogin(TAB, picked, nothing, app())).toEqual({ error: 'no_fields' });
  expect(await frame(picked.origin)).toBeUndefined();
});

test('an answer that comes too late is dropped', async () => {
  let answer: Promise<unknown> | undefined;
  const slow = () => new Promise((r) => setTimeout(r, 40, { id: 1, result: login }));
  const inject = () => {
    answer = frame(picked.origin);
    return new Promise<never>(() => {});
  };

  expect(await fillLogin(TAB, picked, inject, slow, 10)).toEqual({ error: 'slow' });
  expect(await answer).toBeUndefined();
});

test('says why the app refused', async () => {
  const inject = async () => [{ result: !!(await frame(picked.origin)) }];
  const locked = async () => ({ id: 1, error: 'locked' });

  expect(await fillLogin(TAB, picked, inject, locked)).toEqual({ error: 'locked' });
});

test('finding frames never waits for a stuck one, and gives out no login', async () => {
  const inject = async () => {
    expect(await frame('https://login.example')).toBeUndefined();
    return new Promise<never>(() => {});
  };

  expect([...(await findLoginFrames(TAB, inject, 10))]).toEqual(['https://login.example']);
});
