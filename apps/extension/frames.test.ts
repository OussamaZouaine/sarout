import { expect, test, vi } from 'vitest';

import { fillLogin, findLoginFrames, type FrameMessage, onFrameMessage } from './frames';

const TAB = 7;
const picked = { origin: 'https://github.com', item_id: 'a', frames: [0, 3] };
const login = { username: 'example-user', password: 'example-password' };
const app = () => vi.fn().mockResolvedValue({ id: 1, result: login });

const send = (type: FrameMessage, origin: string, frameId = 0, tab = TAB) =>
  onFrameMessage(type, { origin, frameId, tab: { id: tab } } as Parameters<
    typeof onFrameMessage
  >[1]);

test('only the frame being filled gets the login, and only with the picked origin', async () => {
  const ask = app();
  const answers: unknown[] = [];
  const inject = async () => {
    for (const origin of ['https://evil-github.com', 'null', 'https://gist.github.com']) {
      answers.push(await send('want_login', origin));
    }
    answers.push(await send('want_login', picked.origin, 3));
    answers.push(await send('want_login', picked.origin, 0, TAB + 1));
    answers.push(await send('login_frame', picked.origin));
    expect(ask).not.toHaveBeenCalled();
    answers.push(await send('want_login', picked.origin));
    return [{ result: true }];
  };

  expect(await fillLogin(TAB, picked, inject, ask)).toEqual({ filled: true });

  expect(answers).toEqual([...Array(6).fill(undefined), login]);
  expect(ask).toHaveBeenCalledExactlyOnceWith({
    id: 1,
    type: 'get_login',
    url: picked.origin,
    item_id: picked.item_id,
  });
});

test('tries the frames in turn and stops at the first it fills', async () => {
  const inject = vi.fn(async (frame: number) => [{ result: frame === 3 }]);

  const outcome = await fillLogin(TAB, { ...picked, frames: [0, 3, 5] }, inject, app());

  expect(outcome).toEqual({ filled: true });
  expect(inject.mock.calls).toEqual([[0], [3]]);
});

test('a frame gets nothing without a click, or after one is used up', async () => {
  expect(await send('want_login', picked.origin)).toBeUndefined();

  const nothing = async () => [{ result: false }];
  expect(await fillLogin(TAB, picked, nothing, app())).toEqual({ error: 'no_fields' });
  expect(await send('want_login', picked.origin)).toBeUndefined();
});

test('an answer that comes too late is dropped', async () => {
  let answer: Promise<unknown> | undefined;
  const slow = () => new Promise((r) => setTimeout(r, 40, { id: 1, result: login }));
  const inject = () => {
    answer = send('want_login', picked.origin);
    return new Promise<never>(() => {});
  };

  expect(await fillLogin(TAB, picked, inject, slow, 10)).toEqual({ error: 'slow' });
  expect(await answer).toBeUndefined();
});

test('says why nothing was filled', async () => {
  vi.spyOn(console, 'error').mockImplementation(() => {});
  const ask = async () => ({ id: 1, error: 'locked' });
  const wants = async () => [{ result: !!(await send('want_login', picked.origin)) }];
  const blocked = async () => {
    throw new Error('The extensions gallery cannot be scripted.');
  };
  const stuck = () => new Promise<never>(() => {});

  expect(await fillLogin(TAB, picked, wants, ask)).toEqual({ error: 'locked' });
  expect(await fillLogin(TAB, picked, blocked, ask)).toEqual({ error: 'blocked_page' });
  expect(await fillLogin(TAB, picked, stuck, ask, 10)).toEqual({ error: 'no_fields' });
});

test('finding frames never waits for a stuck one, and gives out no login', async () => {
  const inject = async () => {
    expect(await send('login_frame', 'https://login.example', 2)).toBeUndefined();
    expect(await send('login_frame', 'https://login.example', 4)).toBeUndefined();
    return new Promise<never>(() => {});
  };

  expect([...(await findLoginFrames(TAB, inject, 10))]).toEqual([['https://login.example', [2, 4]]]);
});
