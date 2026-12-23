// Which fields to fill, and whether the user can see them. Rules: docs/FILL.md.

export type Field = Pick<HTMLInputElement, 'type' | 'autocomplete' | 'form'> &
  Partial<Pick<HTMLInputElement, 'name' | 'id' | 'placeholder' | 'labels' | 'getAttribute'>>;

const has = (field: Field, token: string) =>
  field.autocomplete.toLowerCase().split(/\s+/).includes(token);

// Split into words, so that "dialog-inner" isn't a login and "renewalPortal" isn't new.
const words = (parts: unknown[]) =>
  parts
    .join(' ')
    .replace(/([a-z0-9])([A-Z])/g, '$1 $2')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, ' ');

const named = (field: Field) => words([field.name, field.id]);

const described = (field: Field) =>
  words([
    field.placeholder,
    field.getAttribute?.('aria-label'),
    ...[...(field.labels ?? [])].map((label) => label.textContent),
  ]);

const hint = (field: Field) => `${named(field)} ${described(field)}`;

// `getAttribute`: an input named `name` or `id` would shadow the form's property.
const formWords = (form: HTMLFormElement | null, ...attributes: string[]) =>
  words(attributes.map((name) => form?.getAttribute?.(name)));

const ONE_TIME = /\b(otp|one ?time|2 ?fa|cvv|cvc|pin|security ?code|verification ?code)\b/;
const CONFIRM = /\b(confirm(ation)?|repeat|retype|re ?enter|again)\b|\b(confirm|repeat|retype) ?(pass|pw)|(pass|password|pw|pwd) ?(confirm|repeat|again)/;
const NEW = /\b(new|create|choose)\b|\bnew ?(pass|pw)/;
const CURRENT = /\b(current|old)\b|\b(current|old) ?(pass|pw)/;
const SIGNUP = /\b(sign ?up|regist(er|ration)?|join|create ?(an )?account)(form)?\b/;
const SIGNIN = /\b(user|member)?(sign ?in|log ?in)(form)?\b/;
const USERNAME = /user|log ?in|identifier|e ?mail/;
const NAMES_AN_ACCOUNT = /user ?(name|id)|identifier/;
const NOT_USERNAME = /search|captcha|coupon|promo/;

type Kind = 'current' | 'new' | 'other';

// The class says too little about signups: "join" is a layout class in some CSS kits.
const isSignup = (form: HTMLFormElement | null) =>
  SIGNUP.test(formWords(form, 'id', 'name', 'action')) && !isSignin(form);
const isSignin = (form: HTMLFormElement | null) =>
  SIGNIN.test(formWords(form, 'id', 'name', 'action', 'class'));

function declared(field: Field): Kind | undefined {
  if (has(field, 'one-time-code')) return 'other';
  if (has(field, 'new-password')) return 'new';
  if (has(field, 'current-password')) return 'current';
  if (ONE_TIME.test(hint(field))) return 'other';
  // The name before the description: "Differs from your current password" is on a new one.
  for (const text of [named(field), described(field)]) {
    if (NEW.test(text) || CONFIRM.test(text)) return 'new';
    if (CURRENT.test(text)) return 'current';
  }
  return undefined;
}

const isText = (field: Field) => ['text', 'email', 'tel'].includes(field.type);

/** The passwords that belong together: same form, with no other text to type between them. */
function run<T extends Field>(inputs: T[], field: T): T[] {
  let current: T[] = [];
  for (const input of inputs.filter((i) => i.form === field.form)) {
    if (input.type === 'password') {
      if (declared(input) !== 'other') current.push(input);
    } else if (isText(input)) {
      if (current.includes(field)) break;
      current = [];
    }
  }
  return current;
}

function kind<T extends Field>(inputs: T[], field: T): Kind {
  const own = declared(field);
  if (own) return own;
  const together = run(inputs, field);
  if (together.length < 2) return isSignup(field.form) ? 'new' : 'current';
  const others = together.filter((p) => p !== field);
  if (others.some((p) => CONFIRM.test(hint(p)) || declared(p) === 'current')) return 'new';
  const declaredNew = together.findIndex((p) => declared(p) === 'new');
  if (declaredNew >= 0) return together.indexOf(field) < declaredNew ? 'current' : 'new';
  // Password and confirmation, or old, new and confirmation.
  return together.length > 2 && together[0] === field ? 'current' : 'new';
}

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
      if (NOT_USERNAME.test(text) || isSignup(i.form)) return false;
      return (isSignin(i.form) ? USERNAME : NAMES_AN_ACCOUNT).test(text);
    })
  );
}

/**
 * `inputs` are the displayed ones, in document order. `hidden` ones can't be picked but still say
 * what the others are: a change form doesn't become a login when its first field is covered.
 */
export function pick<T extends Field>(
  inputs: T[],
  hidden: ReadonlySet<T> = new Set(),
): { username?: T; password?: T; newPasswords: T[] } {
  const usable = inputs.filter((i) => !hidden.has(i));
  const passwords = usable.filter((i) => i.type === 'password');
  const current = passwords.filter((i) => kind(inputs, i) === 'current');
  const newPasswords = passwords.filter((i) => kind(inputs, i) === 'new');
  const password = current.find((i) => has(i, 'current-password')) ?? current[0];
  if (password) return { username: usernameFor(usable, password), password, newPasswords };
  // Names are only guessed at on a page with no password field at all.
  const username = inputs.some((i) => i.type === 'password')
    ? usable.find((i) => isText(i) && has(i, 'username'))
    : lonelyUsername(usable);
  return { username, newPasswords };
}

// Content scripts may look into closed shadow roots too, each browser in its own way.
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

/** The element acted on: a document's listener only sees the host of a shadow root. */
export function actedOn(event: Event) {
  let target = event.composedPath()[0];
  while (target instanceof Element) {
    const inner = shadowOf(target)?.activeElement;
    if (!inner) break;
    target = inner;
  }
  return target;
}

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

/**
 * Like `findFields`, but passes over the fields that something hides. Scrolls the page. `within`
 * narrows it to one form.
 */
export async function findReachableFields(
  within: (input: HTMLInputElement) => boolean = () => true,
): Promise<ReturnType<typeof findFields>> {
  const inputs = displayed().filter(within);
  const hidden = new Set<HTMLInputElement>();
  for (let i = 0; i < MAX_TRIES; i++) {
    const picked = pick(inputs, hidden);
    const covered = await firstUnreachable([picked.username, picked.password]);
    if (!covered) return picked;
    hidden.add(covered);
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
export function elementAt(x: number, y: number) {
  let hit = document.elementFromPoint(x, y);
  for (;;) {
    const inner = hit && shadowOf(hit)?.elementFromPoint(x, y);
    if (!inner || inner === hit) return hit;
    hit = inner;
  }
}

/** Sets a value the way typing would. Refuses a field that is gone or hidden by now. */
export function fillField(field: HTMLInputElement | undefined, value: string) {
  if (!field || !value || !isDisplayed(field)) return false;
  field.focus();
  field.value = value;
  for (const type of ['input', 'change']) field.dispatchEvent(new Event(type, { bubbles: true }));
  return true;
}

export async function isReachable(input: HTMLInputElement) {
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
