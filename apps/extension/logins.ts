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
  /** Frames to fill, in order. The page itself is frame 0. */
  frames: number[];
}

/**
 * `error` is a code from docs/PROTOCOL.md, or one of ours: `no_host` (the browser can't start the
 * host), `blocked_page` (the browser takes no scripts there), `no_fields` and `slow`.
 */
export type Failure = { error: string };
export type Listing = { groups: Group[] } | Failure;

export type Ask = (request: object) => Promise<unknown>;

export async function call(ask: Ask, request: object): Promise<{ result: unknown } | Failure> {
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

/** `url` is the tab's address, `frames` the frames that have a login form, by origin. */
export async function listLogins(
  url: string | undefined,
  frames: Map<string, number[]>,
  ask: Ask,
): Promise<Listing> {
  // Only the origin: matching needs no more, paths can carry tokens, and a URL over the
  // request limit would make the host exit.
  // Asked even without a URL (browser pages hide theirs), so a missing app is still reported.
  const page = URL.parse(url ?? '')?.origin ?? '';
  const others = [...frames].filter(([origin]) => origin !== page && origin !== 'null');
  const [first, ...rest] = await Promise.all([
    // Frame 0 even if no form was found: it may have opened since.
    group(page, [...new Set([0, ...(frames.get(page) ?? [])])], ask),
    ...others.slice(0, MAX_FRAME_ORIGINS).map(([origin, ids]) => group(origin, ids, ask)),
  ]);
  const inFrames = rest.filter((g) => 'logins' in g);
  if ('logins' in first) return { groups: [first, ...inFrames] };
  // A page that can't be filled may still hold a frame that can.
  const usable = first.error === 'refused_page' && inFrames.some((g) => g.logins.length);
  return usable ? { groups: inFrames } : first;
}

async function group(origin: string, frames: number[], ask: Ask): Promise<Group | Failure> {
  const answer = await call(ask, { type: 'list_logins', url: origin });
  if ('error' in answer) return answer;
  if (!Array.isArray(answer.result)) return { error: 'internal' };
  return { origin, site: new URL(origin).hostname, logins: answer.result, frames };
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
