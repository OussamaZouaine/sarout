export interface Login {
  item_id: string;
  title: string;
  username: string;
}

/** `error` is a code from docs/PROTOCOL.md, or `no_host` when the browser can't start the host. */
export type Answer = { site: string } & ({ logins: Login[] } | { error: string });

export async function listLogins(
  url: string | undefined,
  ask: (request: object) => Promise<unknown>,
): Promise<Answer> {
  const page = URL.parse(url ?? '');
  const site = page?.hostname ?? '';
  let reply: unknown;
  try {
    // Only the origin: matching needs no more, paths can carry tokens, and a URL over the
    // request limit would make the host exit.
    // Asked even without a URL (browser pages hide theirs), so a missing app is still reported.
    reply = await ask({ id: 1, type: 'list_logins', url: page?.origin ?? '' });
  } catch (e) {
    console.error('could not reach the Sarout host:', e);
    return { site, error: 'no_host' };
  }
  const { result, error } = (reply ?? {}) as { result?: unknown; error?: unknown };
  if (Array.isArray(result)) return { site, logins: result };
  return { site, error: typeof error === 'string' ? error : 'internal' };
}
