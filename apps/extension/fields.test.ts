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

const described = (type: string, name: string, placeholder: string) =>
  ({ type, autocomplete: '', name, placeholder, form: login }) as HTMLInputElement;

test('a covered field still says what the others are', () => {
  const old = input('password', 'current-password');
  const next = named('password', 'pw2');

  const picked = pick([old, next], new Set([old]));

  expect(picked.password).toBeUndefined();
  expect(picked.newPasswords).toEqual([next]);
});

test('the name of a field counts before its description', () => {
  const next = described('password', 'new_password', 'Must differ from your current password');

  expect(pick([next]).newPasswords).toEqual([next]);
});

test('a signup form gets no guessed username', () => {
  const user = named('text', 'username');

  const picked = pick([
    user,
    named('password', 'password'),
    named('password', 'password_confirm'),
  ]);

  expect(picked.username).toBeUndefined();
  expect(picked.password).toBeUndefined();
});

test('matches words, not parts of words', () => {
  const email = named('email', 'email', formCalled('dialog-inner'));
  const renewal = named('password', 'renewal-portal-password');
  const forgot = named('password', 'forgotpassword');
  const action = (value: string) =>
    ({ getAttribute: (a: string) => (a === 'class' ? value : null) }) as HTMLFormElement;
  const joined = named('password', 'password', action('join join-vertical'));

  expect(pick([email]).username).toBeUndefined();
  for (const password of [renewal, forgot, joined]) {
    expect(pick([password]).password).toBe(password);
  }
});

test('separate panels without a form are not a password and its confirmation', () => {
  const [a, b] = [named('password', 'one', null), named('password', 'two', null)];
  const panels = [named('email', 'a', null), a, named('email', 'b', null), b];

  expect(pick(panels).password).toBe(a);
  expect(pick(panels).newPasswords).toEqual([]);
});

test('a password before a declared new one, or next to a PIN, is the current one', () => {
  const password = named('password', 'password');
  const next = input('password', 'new-password');
  const pin = named('password', 'pin');

  expect(pick([password, next]).password).toBe(password);
  expect(pick([password, pin]).password).toBe(password);
});

test('the email step of a combined sign-in and signup form counts', () => {
  const email = named('email', 'email', formCalled('login-or-signup'));

  expect(pick([email]).username).toBe(email);
});

test('prefers the field that names the account over the one next to the password', () => {
  const email = named('text', 'email');
  const company = named('text', 'company');

  expect(pick([email, company, named('password', 'password')]).username).toBe(email);
});
