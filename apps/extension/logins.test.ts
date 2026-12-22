import { expect, test, vi } from 'vitest';

import { listLogins } from './logins';

const github = { item_id: 'a', title: 'GitHub', username: 'example-user' };

test('asks for the logins of the page, by its origin only', async () => {
  const ask = vi.fn().mockResolvedValue({ id: 1, result: [github] });

  const answer = await listLogins('https://gist.github.com/login?next=1', ask);

  expect(ask).toHaveBeenCalledExactlyOnceWith({
    id: 1,
    type: 'list_logins',
    url: 'https://gist.github.com',
  });
  expect(answer).toEqual({ site: 'gist.github.com', logins: [github] });
});

test('a look-alike site is shown in punycode', async () => {
  const answer = await listLogins('https://gіthub.com', async () => ({ id: 1, result: [] }));

  expect(answer.site).toMatch(/^xn--/);
});

test('every failure becomes an error the popup can show', async () => {
  vi.spyOn(console, 'error').mockImplementation(() => {});
  const error = async (reply: () => unknown) =>
    (await listLogins(undefined, async () => reply())) as { error: string };

  expect(await error(() => ({ id: 1, error: 'locked' }))).toEqual({ site: '', error: 'locked' });
  expect((await error(() => ({ error: 'app_unavailable' }))).error).toBe('app_unavailable');
  expect((await error(() => undefined)).error).toBe('internal');
  expect((await error(() => ({ id: 1, result: 'no' }))).error).toBe('internal');
  const missing = () => {
    throw new Error('Specified native messaging host not found.');
  };
  expect((await error(missing)).error).toBe('no_host');
});
