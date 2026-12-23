// What a form was submitted with. Rules: docs/FILL.md ("Saving").

import { type Field, pick, usernameFor } from './fields';

export interface Submitted {
  username: string;
  /** Empty on the first step of a multi-step login. */
  password: string;
}

/** `inputs` are the displayed ones of the submitted form, in document order. */
export function submission<T extends Field & { value: string }>(
  inputs: T[],
): Submitted | undefined {
  const { username, password, newPasswords } = pick(inputs);
  const [first, ...others] = newPasswords.filter((i) => i.value);
  if (first) {
    // A mistyped confirmation: the page will refuse it too.
    if (others.some((i) => i.value !== first.value)) return undefined;
    return { username: usernameFor(inputs, first)?.value ?? '', password: first.value };
  }
  if (password?.value) return { username: username?.value ?? '', password: password.value };
  if (!password && username?.value) return { username: username.value, password: '' };
  return undefined;
}
