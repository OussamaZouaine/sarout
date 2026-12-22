import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';

import { expect, test } from 'vitest';

import { CHROME_KEY, FIREFOX_ID, HOST_NAME } from './identity';

const hostManifest = (browser: string) =>
  JSON.parse(
    readFileSync(
      new URL(`../../installer/com.sarout.host.${browser}.json`, import.meta.url),
      'utf8',
    ),
  );

// Chrome's ID: the first 16 bytes of the key's SHA-256, each hex digit moved to a-p.
const chromeId = createHash('sha256')
  .update(Buffer.from(CHROME_KEY, 'base64'))
  .digest('hex')
  .slice(0, 32)
  .replace(/./g, (digit) => String.fromCharCode(97 + parseInt(digit, 16)));

test('the host accepts our extension and no other', () => {
  expect(hostManifest('chrome').allowed_origins).toEqual([`chrome-extension://${chromeId}/`]);
  expect(hostManifest('firefox').allowed_extensions).toEqual([FIREFOX_ID]);
  expect(hostManifest('chrome').name).toBe(HOST_NAME);
  expect(hostManifest('firefox').name).toBe(HOST_NAME);
});
