import type { Browser } from 'wxt/browser';

import { type Credentials, type Failure, getLogin } from './logins';

type Sender = Browser.runtime.MessageSender;

/** `login_frame`: a frame has login fields. `want_login`: they passed every check, fill them. */
export type FrameMessage = 'login_frame' | 'want_login';

interface Job {
  type: FrameMessage;
  answer: (origin: string, frame: number) => Promise<Credentials | undefined>;
}

const jobs = new Map<number, Job>();

/** Only `sender`, which the browser fills in, says which frame is asking. */
export async function onFrameMessage(type: FrameMessage, sender: Sender) {
  const tab = sender.tab?.id;
  if (tab === undefined || sender.frameId === undefined || !sender.origin) return;
  const job = jobs.get(tab);
  if (job?.type !== type) return;
  const answer = await job.answer(sender.origin, sender.frameId);
  // The time was up while the app answered.
  return jobs.get(tab) === job ? answer : undefined;
}

async function run<T>(tab: number, job: Job, work: Promise<T>, limit: number) {
  let timer;
  const late = new Promise<undefined>((r) => (timer = setTimeout(r, limit)));
  try {
    return await Promise.race([work, late]);
  } finally {
    clearTimeout(timer);
    if (jobs.get(tab) === job) jobs.delete(tab);
  }
}

/** The frames that have a login form, by origin. */
export async function findLoginFrames(tab: number, inject: () => Promise<unknown>, limit = 1000) {
  const frames = new Map<string, number[]>();
  const job: Job = {
    type: 'login_frame',
    answer: async (origin, frame) => {
      frames.set(origin, [...(frames.get(origin) ?? []), frame]);
      return undefined;
    },
  };
  jobs.set(tab, job);
  // Browser pages take no scripts, so they have no frames to offer.
  await run(tab, job, inject().catch(() => {}), limit);
  return frames;
}

export interface Pick {
  origin: string;
  item_id: string;
  frames: number[];
}

/** Tries the frames in turn and stops at the first that could be filled. */
export async function fillLogin(
  tab: number,
  { origin, item_id, frames }: Pick,
  inject: (frame: number) => Promise<{ result?: unknown }[]>,
  ask: Parameters<typeof getLogin>[2],
  limit = 4000,
): Promise<Failure | { filled: true }> {
  let current: number | undefined;
  let error: string | undefined;
  const job: Job = {
    type: 'want_login',
    answer: async (sender, frame) => {
      if (sender !== origin || frame !== current) return;
      error = 'slow';
      const answer = await getLogin(sender, item_id, ask);
      error = 'error' in answer ? answer.error : undefined;
      return 'error' in answer ? undefined : answer;
    },
  };
  const tryFrames = async () => {
    let blocked = true;
    for (const frame of frames) {
      if (jobs.get(tab) !== job) break;
      current = frame;
      try {
        const results = await inject(frame);
        blocked = false;
        if (results.some((r) => r.result === true)) return { filled: true as const };
      } catch (e) {
        console.error('could not run in the frame:', e);
      }
      if (error) break;
    }
    return { error: error ?? (blocked ? 'blocked_page' : 'no_fields') };
  };
  jobs.set(tab, job);
  return (await run(tab, job, tryFrames(), limit)) ?? { error: error ?? 'no_fields' };
}
