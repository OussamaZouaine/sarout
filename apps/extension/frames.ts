import type { Browser } from 'wxt/browser';

import { type Credentials, type Failure, getLogin } from './logins';

/** Answers a frame that found login fields. */
type Job = (origin: string) => Promise<Credentials | undefined>;

const jobs = new Map<number, Job>();

/** A frame has fields. Only `sender`, which the browser fills in, says which frame it is. */
export async function onLoginFrame(sender: Browser.runtime.MessageSender) {
  const tab = sender.tab?.id;
  const job = tab === undefined ? undefined : jobs.get(tab);
  if (tab === undefined || !job || !sender.origin) return;
  const answer = await job(sender.origin);
  // The time was up while the app answered.
  return jobs.get(tab) === job ? answer : undefined;
}

type Inject = (tab: number) => Promise<{ result?: unknown }[]>;

async function run(tab: number, job: Job, inject: Inject, limit: number) {
  jobs.set(tab, job);
  let timer;
  const late = new Promise<undefined>((r) => (timer = setTimeout(r, limit)));
  try {
    return await Promise.race([inject(tab), late]);
  } finally {
    clearTimeout(timer);
    if (jobs.get(tab) === job) jobs.delete(tab);
  }
}

/** The origins of the frames that have a login form. */
export async function findLoginFrames(tab: number, inject: Inject, limit = 1000) {
  const origins = new Set<string>();
  const job: Job = async (origin) => {
    origins.add(origin);
    return undefined;
  };
  // Pages that take no scripts (browser pages) simply have no frames to offer.
  await run(tab, job, inject, limit).catch(() => {});
  return origins;
}

/** Fills the frames of `origin`, the one the user picked. */
export async function fillLogin(
  tab: number,
  { origin, item_id }: { origin: string; item_id: string },
  inject: Inject,
  ask: Parameters<typeof getLogin>[2],
  limit = 4000,
): Promise<Failure | { filled: true }> {
  let error = 'no_fields';
  const job: Job = async (frame) => {
    if (frame !== origin) return;
    const answer = await getLogin(frame, item_id, ask);
    if (!('error' in answer)) return answer;
    error = answer.error;
    return;
  };
  const results = await run(tab, job, inject, limit);
  if (!results) return { error: 'slow' };
  return results.some((r) => r.result === true) ? { filled: true } : { error };
}
