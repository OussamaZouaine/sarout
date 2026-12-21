// Phase 2 memory check (docs/notes/memory-scan.md). Uses a throwaway vault in a temp APPDATA.
// Build first: `pnpm tauri build --no-bundle` in apps/desktop, `cargo build --release -p sarout-cli`.
// Quit any running Sarout first. Run: node scripts/memory-scan/run.mjs
import { execFileSync, spawn } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../../', import.meta.url));
const appdata = mkdtempSync(join(tmpdir(), 'sarout-scan-'));
const env = {
  ...process.env,
  APPDATA: appdata,
  WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=9222',
};
const sentinel = (tag) => `${tag}-${randomBytes(12).toString('hex')}`;
const master = sentinel('Mstr');
// Only the CLI and the app's own backend ever hand this one over: the script never sends it to the
// window, so no copy in the WebView can come from the remote debugging connection.
const item = sentinel('Itm');

const cli = (args, lines) =>
  execFileSync(join(root, 'target/release/sarout.exe'), [...args, '--password-stdin'], {
    env,
    input: lines.map((l) => `${l}\n`).join(''),
  });

let app;
try {
  cli(['init'], [master, master]);
  cli(['add', '--title', 'Scan target', '--username', 'scan'], [master, item, item]);

  app = spawn(join(root, 'target/release/sarout-desktop.exe'), { env, stdio: 'ignore' });
  const page = await connect();

  const scan = (step) => {
    const out = execFileSync('python', [join(root, 'scripts/memory-scan/scan.py'), `${app.pid}`], {
      input: JSON.stringify({ item, master }),
      maxBuffer: 1 << 26,
    });
    const processes = JSON.parse(out);
    const kinds = processKinds();
    for (const p of processes) p.name = kinds[p.pid] ?? p.name;
    const total = {};
    for (const p of processes) {
      for (const [key, n] of Object.entries(p.hits ?? {})) total[key] = (total[key] ?? 0) + n;
    }
    console.log(`\n== ${step}`);
    console.log('total', JSON.stringify(total));
    for (const p of processes) {
      if (p.error) console.log(`  ${p.name} ${p.pid}: NOT SCANNED, ${p.error}`);
      else {
        const found = Object.entries(p.hits).filter(([, n]) => n);
        console.log(
          `  ${p.name} ${p.pid}: ${(p.scanned / 2 ** 20).toFixed(0)} MiB read,`,
          `${(p.unread / 2 ** 20).toFixed(0)} MiB unreadable`,
          found.length ? JSON.stringify(Object.fromEntries(found)) : '',
        );
      }
    }
    // A scan that skipped a process would read as a clean one.
    if (processes.some((p) => p.error)) throw new Error('a process could not be scanned');
    return total;
  };

  await page.waitFor('#password');
  scan('locked, never unlocked');

  await page.run(`document.querySelector('#password').focus()`);
  await page.send('Input.insertText', { text: master });
  await page.run(`document.querySelector('button[type=submit]').click()`);
  await page.waitFor('[role=option]');
  await sleep(2000);
  scan('unlocked, list only, no item opened');

  await page.click('[role=option]');
  await page.waitFor('button[aria-label="Show password"]:not([disabled])');
  await sleep(2000);
  scan('unlocked, item open, password hidden');

  await page.click('button[aria-label="Show password"]');
  await sleep(1000);
  const control = scan('unlocked, password shown (control: must find the item password)');
  if (!control['item/utf-8']) throw new Error('control failed: the scan finds nothing at all');

  await page.click('button[title="Lock (Ctrl+L)"]');
  // Locking destroys that window; connect to its replacement.
  await sleep(5000);
  await (await connect()).waitFor('#password');
  scan('locked, 5 s after Lock');

  await sleep(60_000);
  scan('locked, 65 s after Lock');
} finally {
  if (app) {
    try {
      execFileSync('taskkill', ['/pid', `${app.pid}`, '/t', '/f'], { stdio: 'ignore' });
    } catch {
      // Already gone.
    }
    await sleep(2000);
  }
  rmSync(appdata, { recursive: true, force: true, maxRetries: 5 });
}

// Tells the WebView2 processes apart: the browser process has no --type, the page's is "renderer".
function processKinds() {
  const query =
    "Get-CimInstance Win32_Process -Filter \"Name='msedgewebview2.exe'\" | " +
    'Select-Object ProcessId, CommandLine | ConvertTo-Json -Compress';
  const found = JSON.parse(execFileSync('powershell', ['-NoProfile', '-Command', query]) || '[]');
  return Object.fromEntries(
    [found].flat().map((p) => {
      const type = /--type=([\w-]+)/.exec(p.CommandLine ?? '')?.[1] ?? 'browser';
      return [p.ProcessId, `webview2 ${type}`];
    }),
  );
}

async function connect() {
  let target;
  for (let i = 0; i < 100 && !target; i++) {
    await sleep(200);
    const list = await fetch('http://127.0.0.1:9222/json').then((r) => r.json(), () => []);
    target = list.find((t) => t.type === 'page');
  }
  if (!target) throw new Error('the app window never appeared on port 9222');

  const socket = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    socket.onopen = resolve;
    socket.onerror = reject;
  });
  const pending = new Map();
  let id = 0;
  socket.onmessage = ({ data }) => {
    const message = JSON.parse(data);
    pending.get(message.id)?.(message);
  };
  const send = (method, params) =>
    new Promise((resolve) => {
      pending.set(++id, resolve);
      socket.send(JSON.stringify({ id, method, params }));
    });
  // Expressions here return booleans only, never page text.
  const run = async (expression) =>
    (await send('Runtime.evaluate', { expression, returnByValue: true })).result?.result?.value;
  const waitFor = async (selector) => {
    for (let i = 0; i < 100; i++) {
      if (await run(`!!document.querySelector(${JSON.stringify(selector)})`)) return;
      await sleep(200);
    }
    throw new Error(`never appeared: ${selector}`);
  };
  const click = async (selector) => {
    await waitFor(selector);
    await run(`document.querySelector(${JSON.stringify(selector)}).click()`);
  };
  return { send, run, waitFor, click };
}
