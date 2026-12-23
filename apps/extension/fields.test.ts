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

const named = (type: string, name: string, form: HTMLFormElement | null = login) =>
  ({ type, autocomplete: '', name, form }) as HTMLInputElement;
const formCalled = (id: string) =>
  ({ getAttribute: (a: string) => (a === 'id' ? id : null) }) as HTMLFormElement;

test('without a password field, only a username for signing in counts', () => {
  const newsletter = input('email', 'email');
  const step = input('email', 'username');
  const inSignin = named('email', 'email', formCalled('signin-form'));

  expect(pick([newsletter, step]).username).toBe(step);
  expect(pick([newsletter]).username).toBeUndefined();
  expect(pick([named('email', 'email')]).username).toBeUndefined();
  expect(pick([inSignin]).username).toBe(inSignin);
  expect(pick([named('text', 'userId')]).username).toBeDefined();
  expect(pick([named('text', 'search_username')]).username).toBeUndefined();
});

test('a confirmed password is a new one, whatever it is called', () => {
  const [first, second] = [named('password', 'pw'), named('password', 'pw2')];
  const picked = pick([first, second]);

  expect(picked.password).toBeUndefined();
  expect(picked.newPasswords).toEqual([first, second]);
});

test('a change form keeps the current password apart', () => {
  const [old, next, again] = ['a', 'b', 'c'].map((n) => named('password', n));
  const picked = pick([old, next, again] as HTMLInputElement[]);

  expect(picked.password).toBe(old);
  expect(picked.newPasswords).toEqual([next, again]);
});

test('names tell signup from login', () => {
  const signup = named('password', 'password', formCalled('register'));
  const both = named('password', 'password', formCalled('login-or-signup'));
  const hinted = named('password', 'new_password');
  const code = named('password', 'otp');

  expect(pick([signup]).newPasswords).toEqual([signup]);
  expect(pick([both]).password).toBe(both);
  expect(pick([hinted]).newPasswords).toEqual([hinted]);
  expect(pick([code]).password).toBeUndefined();
  expect(pick([code]).newPasswords).toEqual([]);
});

test('prefers the field that names the account over the one next to the password', () => {
  const email = named('text', 'email');
  const company = named('text', 'company');

  expect(pick([email, company, named('password', 'password')]).username).toBe(email);
});
