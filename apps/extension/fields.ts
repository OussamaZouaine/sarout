// Which fields to fill, and whether the user can see them. Rules: docs/FILL.md.

type Field = Pick<HTMLInputElement, 'type' | 'autocomplete' | 'form'>;

const has = (field: Field, token: string) =>
  field.autocomplete.toLowerCase().split(/\s+/).includes(token);

/** `inputs` are the visible ones, in document order. */
export function pick<T extends Field>(inputs: T[]): { username?: T; password?: T } {
  const passwords = inputs.filter(
    (i) => i.type === 'password' && !has(i, 'new-password') && !has(i, 'one-time-code'),
  );
  const password = passwords.find((i) => has(i, 'current-password')) ?? passwords[0];
  const texts = inputs.filter((i) => ['text', 'email', 'tel'].includes(i.type));
  if (!password) return { username: texts.find((i) => has(i, 'username')) };

  const sameForm = texts.filter((i) => i.form === password.form);
  const before = sameForm.filter((i) => inputs.indexOf(i) < inputs.indexOf(password));
  return { username: sameForm.find((i) => has(i, 'username')) ?? before.at(-1), password };
}

const displayed = () => [...document.querySelectorAll('input')].filter(isDisplayed);

export function findFields() {
  return pick(displayed());
}

/** Like `findFields`, but passes over the fields that something hides. Scrolls the page. */
export async function findReachableFields() {
  let inputs = displayed();
  for (;;) {
    const picked = pick(inputs);
    const hidden = await firstUnreachable([picked.username, picked.password]);
    if (!hidden) return picked;
    inputs = inputs.filter((i) => i !== hidden);
  }
}

async function firstUnreachable(fields: (HTMLInputElement | undefined)[]) {
  for (const field of fields) if (field && !(await isReachable(field))) return field;
  return undefined;
}

export function isDisplayed(input: HTMLInputElement) {
  const { width, height } = input.getBoundingClientRect();
  return (
    input.isConnected &&
    !input.matches(':disabled') &&
    !input.readOnly &&
    width >= 8 &&
    height >= 8 &&
    input.checkVisibility({ opacityProperty: true, visibilityProperty: true })
  );
}

/** Scrolls to the field, then checks that nothing hides it. */
async function isReachable(input: HTMLInputElement) {
  input.scrollIntoView({ block: 'center', inline: 'nearest', behavior: 'instant' });
  const { left, top, width, height } = input.getBoundingClientRect();
  const hit = document.elementFromPoint(left + width / 2, top + height / 2);
  if (hit !== input) return false;
  // Measured against the tab's viewport, so it also covers a frame that is itself off-screen.
  return new Promise<boolean>((resolve) => {
    const observer = new IntersectionObserver(([entry]) => {
      observer.disconnect();
      resolve((entry?.intersectionRatio ?? 0) >= 0.5);
    });
    observer.observe(input);
  });
}
