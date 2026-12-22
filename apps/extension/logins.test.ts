import { expect, test, vi } from 'vitest';

import { listLogins } from './logins';

const github = { item_id: 'a', title: 'GitHub', username: 'example-user' };
const none = async () => ({ id: 1, result: [] });

test('asks for the logins of the page, by its origin only', async () => {
  const ask = vi.fn().mockResolvedValue({ id: 1, result: [github] });

  const listing = await listLogins('https://gist.github.com/login?next=1', new Map(), ask);

  expect(ask).toHaveBeenCalledExactlyOnceWith({
    id: 1,
    type: 'list_logins',
    url: 'https://gist.github.com',
  });
  expect(listing).toEqual({
    groups: [{ origin: 'https://gist.github.com', site: 'gist.github.com', logins: [github], frames: [0] }],
  });
});

test('adds the frames of other origins, a few at most', async () => {
  const many = Array.from({ length: 50 }, (_, i) => `https://ad${i}.example`);
  const frames = new Map([
    ['null', [1]],
    ['https://a.example', [2]],
    ...many.map((origin, i): [string, number[]] => [origin, [i + 3]]),
  ]);

  const listing = await listLogins('https://a.example', frames, none);

  const found = 'groups' in listing && listing.groups.map((g) => [g.origin, g.frames]);
  expect(found).toEqual([
    ['https://a.example', [0, 2]],
    ...many.slice(0, 5).map((origin, i) => [origin, [i + 3]]),
  ]);
});

test('a refused page still offers the logins of its frames', async () => {
  const ask = (logins: object[]) => async (request: object) =>
    'url' in request && request.url === 'https://login.example'
      ? { id: 1, result: logins }
      : { id: 1, error: 'refused_page' };
  const frames = new Map([['https://login.example', [4]]]);

  const listing = await listLogins('http://shop.example', frames, ask([github]));

  expect('groups' in listing && listing.groups.map((g) => g.site)).toEqual(['login.example']);
  expect(await listLogins('http://shop.example', frames, ask([]))).toEqual({
    error: 'refused_page',
  });
});

test('a look-alike site is shown in punycode', async () => {
  const listing = await listLogins('https://gіthub.com', new Map(), none);

  expect('groups' in listing && listing.groups[0]?.site).toMatch(/^xn--/);
});

test('every failure becomes an error the popup can show', async () => {
  vi.spyOn(console, 'error').mockImplementation(() => {});
  const listing = (reply: () => unknown) => listLogins(undefined, new Map(), async () => reply());

  expect(await listing(() => ({ id: 1, error: 'locked' }))).toEqual({ error: 'locked' });
  expect(await listing(() => ({ error: 'app_unavailable' }))).toEqual({ error: 'app_unavailable' });
  expect(await listing(() => undefined)).toEqual({ error: 'internal' });
  expect(await listing(() => ({ id: 1, result: 'no' }))).toEqual({ error: 'internal' });
  const missing = () => {
    throw new Error('Specified native messaging host not found.');
  };
  expect(await listing(missing)).toEqual({ error: 'no_host' });
});
