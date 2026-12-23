import { expect, test, vi } from 'vitest';

import { menuSessions } from './menu-sessions';

test('keeps no session for a menu closed before the app answered', async () => {
  let answer: ((response: object) => void) | undefined;
  const ask = () => new Promise<object>((resolve) => (answer = resolve));
  const store = { get: async () => undefined, set: async () => {}, remove: async () => {} };
  const listeners: ((message?: unknown) => void)[] = [];
  const on = { addListener: (f: (message?: unknown) => void) => void listeners.push(f) };
  const port = {
    name: 'menu',
    sender: { tab: { id: 1 }, origin: 'https://github.com' },
    onDisconnect: on,
    onMessage: on,
    postMessage: vi.fn(),
    disconnect: vi.fn(),
  };
  menuSessions(store, ask, () => {}).connect(port as never);
  const [disconnected, received] = listeners;
  received?.({ type: 'open', kind: 'login' });
  disconnected?.();
  answer?.({ id: 1, result: [{ item_id: 'a', title: 'A', username: 'a' }] });
  await new Promise((resolve) => setTimeout(resolve));
  expect(answer).toBeDefined();
  expect(port.postMessage).not.toHaveBeenCalled();
});
