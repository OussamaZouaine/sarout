export interface Login {
  item_id: string;
  title: string;
  username: string;
}

export interface Credentials {
  username: string;
  password: string;
}

/** The logins of one origin: the tab's page, or a frame in it. */
export interface Group {
  origin: string;
  site: string;
  logins: Login[];
}

/**
 * `error` is a code from docs/PROTOCOL.md, or one of ours: `no_host` (the browser can't start the
 * host), `no_fields` and `slow`.
 */
export type Failure = { error: string };
export type Listing = { groups: Group[] } | Failure;

type Ask = (request: object) => Promise<unknown>;

async function call(ask: Ask, request: object): Promise<{ result: unknown } | Failure> {
  let reply: unknown;
  try {
    reply = await ask({ id: 1, ...request });
  } catch (e) {
    console.error('could not reach the Sarout host:', e);
    return { error: 'no_host' };
  }
  const { result, error } = (reply ?? {}) as { result?: unknown; error?: unknown };
  if (result && typeof result === 'object') return { result };
  return { error: typeof error === 'string' ? error : 'internal' };
}

// Each origin starts a host process, and the page decides how many frames it has.
const MAX_FRAME_ORIGINS = 5;

/** `url` is the tab's address, `frames` the origins of the frames that have a login form. */
export async function listLogins(
  url: string | undefined,
  frames: Iterable<string>,
  ask: Ask,
): Promise<Listing> {
  // Only the origin: matching needs no more, paths can carry tokens, and a URL over the
  // request limit would make the host exit.
  // Asked even without a URL (browser pages hide theirs), so a missing app is still reported.
  const page = URL.parse(url ?? '')?.origin ?? '';
  const others = [...new Set(frames)].filter((o) => o !== page && o !== 'null');
  const [first, ...rest] = await Promise.all(
    [page, ...others.slice(0, MAX_FRAME_ORIGINS)].map((origin) => group(origin, ask)),
  );
  if (!first || 'error' in first) return first ?? { error: 'internal' };
  return { groups: [first, ...rest.filter((g) => 'logins' in g)] };
}

async function group(origin: string, ask: Ask): Promise<Group | Failure> {
  const answer = await call(ask, { type: 'list_logins', url: origin });
  if ('error' in answer) return answer;
  if (!Array.isArray(answer.result)) return { error: 'internal' };
  return { origin, site: new URL(origin).hostname, logins: answer.result };
}

/** `origin` must come from the browser (`sender.origin`). */
export async function getLogin(
  origin: string,
  item_id: string,
  ask: Ask,
): Promise<Credentials | Failure> {
  const answer = await call(ask, { type: 'get_login', url: origin, item_id });
  if ('error' in answer) return answer;
  const { username, password } = answer.result as Partial<Credentials>;
  if (typeof username !== 'string' || typeof password !== 'string') return { error: 'internal' };
  return { username, password };
}
