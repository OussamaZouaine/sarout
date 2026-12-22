import { expect, test } from 'vitest';

import { pick } from './fields';

const login = {} as HTMLFormElement;
const search = {} as HTMLFormElement;
const input = (type: string, autocomplete = '', form = login) =>
  ({ type, autocomplete, form }) as HTMLInputElement;

test('takes the text field before the password, in the same form', () => {
  const query = input('text', '', search);
  const email = input('email');
  const password = input('password');
  const code = input('text');

  const picked = pick([query, email, password, code]);

  expect(picked.username).toBe(email);
  expect(picked.password).toBe(password);
  expect(pick([query, password]).username).toBeUndefined();
});

test('autocomplete wins over position', () => {
  const user = input('text', 'section-a username webauthn');
  const current = input('password', 'current-password');

  const picked = pick([user, input('text', 'organization'), input('password'), current]);

  expect(picked.username).toBe(user);
  expect(picked.password).toBe(current);
});

test('never picks a new password or a one-time code', () => {
  const picked = pick([input('password', 'new-password'), input('password', 'one-time-code')]);

  expect(picked.password).toBeUndefined();
});

test('without a password field, only a declared username counts', () => {
  const newsletter = input('email', 'email');
  const step = input('email', 'username');

  expect(pick([newsletter, step]).username).toBe(step);
  expect(pick([newsletter]).username).toBeUndefined();
});
