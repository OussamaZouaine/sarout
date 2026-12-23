// Which fields to fill, and whether the user can see them. Rules: docs/FILL.md.

type Field = Pick<HTMLInputElement, 'type' | 'autocomplete' | 'form'> &
  Partial<Pick<HTMLInputElement, 'name' | 'id' | 'placeholder' | 'labels' | 'getAttribute'>>;

const has = (field: Field, token: string) =>
  field.autocomplete.toLowerCase().split(/\s+/).includes(token);

/** What the page calls the field, for fields that don't declare `autocomplete`. */
const hint = (field: Field) =>
  [
    field.name,
    field.id,
    field.placeholder,
    field.getAttribute?.('aria-label'),
    ...[...(field.labels ?? [])].map((label) => label.textContent),
  ]
    .join(' ')
    .toLowerCase();

// `getAttribute`: an input named `name` or `id` would shadow the form's property.
const formHint = (form: HTMLFormElement | null) =>
  ['id', 'name', 'action', 'class']
    .map((name) => form?.getAttribute?.(name))
    .join(' ')
    .toLowerCase();

const ONE_TIME = /otp|one.?time|2fa|cvv|cvc|security.?code|verification.?code/;
const NEW = /new|confirm|repeat|retype|re-?enter|again|create|choose/;
const CURRENT = /current|old.?pass|\bold\b/;
const SIGNUP = /sign.?up|regist|join|create.?account/;
const SIGNIN = /sign.?in|log.?in/;
const USERNAME = /user|log.?in|identifier|e-?mail/;
const NAMES_AN_ACCOUNT = /user.?(name|id)|identifier/;
const NOT_USERNAME = /search|captcha|coupon|promo/;

type Kind = 'current' | 'new' | 'other';

function declared(field: Field): Kind | undefined {
  if (has(field, 'one-time-code')) return 'other';
  if (has(field, 'new-password')) return 'new';
  if (has(field, 'current-password')) return 'current';
  const text = hint(field);
  if (ONE_TIME.test(text)) return 'other';
  if (CURRENT.test(text)) return 'current';
  return NEW.test(text) ? 'new' : undefined;
}

function kind(field: Field, passwords: Field[]): Kind {
  const own = declared(field);
  if (own) return own;
  const together = passwords.filter((p) => p.form === field.form && declared(p) !== 'other');
  // Password and confirmation, or old, new and confirmation.
  if (together.length > 1) {
    if (together.some((p) => declared(p) === 'current')) return 'new';
    return together.length > 2 && together[0] === field ? 'current' : 'new';
  }
  const form = formHint(field.form);
  return SIGNUP.test(form) && !SIGNIN.test(form) ? 'new' : 'current';
}

const isText = (field: Field) => ['text', 'email', 'tel'].includes(field.type);

/** The username that goes with `password`: in the same form, and before it unless declared. */
export function usernameFor<T extends Field>(inputs: T[], password: T): T | undefined {
  const sameForm = inputs.filter((i) => isText(i) && i.form === password.form);
  const before = sameForm.filter(
    (i) => inputs.indexOf(i) < inputs.indexOf(password) && !NOT_USERNAME.test(hint(i)),
  );
  return (
    sameForm.find((i) => has(i, 'username')) ??
    before.findLast((i) => i.type === 'email' || USERNAME.test(hint(i))) ??
    before.at(-1)
  );
}

/** The first step of a multi-step login: a field that says it is for signing in. */
function lonelyUsername<T extends Field>(inputs: T[]) {
  const texts = inputs.filter(isText);
  return (
    texts.find((i) => has(i, 'username')) ??
    // An email field alone is usually a newsletter box, unless its form is for signing in.
    texts.find((i) => {
      const text = hint(i);
      const form = formHint(i.form);
      if (NOT_USERNAME.test(text) || SIGNUP.test(form)) return false;
      return (SIGNIN.test(form) ? USERNAME : NAMES_AN_ACCOUNT).test(text);
    })
  );
}

/** `inputs` are the visible ones, in document order. */
export function pick<T extends Field>(
  inputs: T[],
): { username?: T; password?: T; newPasswords: T[] } {
  const passwords = inputs.filter((i) => i.type === 'password');
  const current = passwords.filter((i) => kind(i, passwords) === 'current');
  const newPasswords = passwords.filter((i) => kind(i, passwords) === 'new');
  const password = current.find((i) => has(i, 'current-password')) ?? current[0];
  if (password) return { username: usernameFor(inputs, password), password, newPasswords };
  return { username: lonelyUsername(inputs), newPasswords };
}

/** Content scripts may look into closed shadow roots too, each browser in its own way. */
export function shadowOf(element: Element): ShadowRoot | null {
  if (!(element instanceof HTMLElement)) return null;
  const { openOrClosedShadowRoot } = element as { openOrClosedShadowRoot?: ShadowRoot | null };
  const { chrome } = globalThis as {
    chrome?: { dom?: { openOrClosedShadowRoot(e: Element): ShadowRoot | null } };
  };
  return (
    element.shadowRoot ??
    openOrClosedShadowRoot ??
    chrome?.dom?.openOrClosedShadowRoot(element) ??
    null
  );
}

/** Every input of the page, those inside shadow roots included. */
export function allInputs(root: ParentNode = document): HTMLInputElement[] {
  return [...root.querySelectorAll('*')].flatMap((element) => {
    if (element instanceof HTMLInputElement) return [element];
    const shadow = shadowOf(element);
    return shadow ? allInputs(shadow) : [];
  });
}

const displayed = () => allInputs().filter(isDisplayed);

export function findFields() {
  return pick(displayed());
}

// Together they stay under the time one click is good for (fillLogin's limit).
const MAX_TRIES = 10;
const ON_SCREEN_MS = 300;

/** Like `findFields`, but passes over the fields that something hides. Scrolls the page. */
export async function findReachableFields(): Promise<ReturnType<typeof findFields>> {
  let inputs = displayed();
  for (let i = 0; i < MAX_TRIES; i++) {
    const picked = pick(inputs);
    const hidden = await firstUnreachable([picked.username, picked.password]);
    if (!hidden) return picked;
    inputs = inputs.filter((i) => i !== hidden);
  }
  return { newPasswords: [] };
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

// The document only names a shadow root's host, so look inside each one in turn.
function elementAt(x: number, y: number) {
  let hit = document.elementFromPoint(x, y);
  for (;;) {
    const inner = hit && shadowOf(hit)?.elementFromPoint(x, y);
    if (!inner || inner === hit) return hit;
    hit = inner;
  }
}

async function isReachable(input: HTMLInputElement) {
  input.scrollIntoView({ block: 'center', inline: 'nearest', behavior: 'instant' });
  const { left, top, width, height } = input.getBoundingClientRect();
  const hit = elementAt(left + width / 2, top + height / 2);
  // A floating label may sit on its own field.
  if (hit !== input && hit?.closest('label')?.control !== input) return false;
  // Measured against the tab's viewport, so it also covers a frame that is itself off-screen.
  return new Promise<boolean>((resolve) => {
    const settle = (visible: boolean) => {
      observer.disconnect();
      resolve(visible);
    };
    // Not decided on the first report: the page around a frame scrolls in another process, a
    // moment later.
    const observer = new IntersectionObserver(
      (entries) => entries.some((e) => e.intersectionRatio >= 0.5) && settle(true),
      { threshold: 0.5 },
    );
    observer.observe(input);
    setTimeout(settle, ON_SCREEN_MS, false);
  });
}
