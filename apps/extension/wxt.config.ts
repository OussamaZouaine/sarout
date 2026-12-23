import { readFileSync } from 'node:fs';

import { defineConfig } from 'wxt';

import { CHROME_KEY, FIREFOX_ID } from './identity';

// The version lives only in the root Cargo.toml, which the release tag is checked against.
const cargo = readFileSync(new URL('../../Cargo.toml', import.meta.url), 'utf8');
const version = /^version = "([^"]+)"/m.exec(cargo)?.[1];

export default defineConfig({
  manifestVersion: 3,
  // WXT's own version placeholder reads package.json, which has none.
  // The release's source archive is the whole repository, so WXT's own is not wanted.
  zip: { artifactTemplate: `sarout-${version}-{{browser}}.zip`, zipSources: false },
  manifest: ({ browser }) => ({
    name: 'Sarout',
    version,
    description: 'Fill logins and generate passwords from your local Sarout vault.',
    permissions: ['nativeMessaging', 'activeTab', 'scripting', 'storage', 'alarms'],
    // Login forms in frames from other sites: activeTab covers only the tab's own origin.
    host_permissions: ['https://*/*'],
    // Shown over web pages in frames.
    web_accessible_resources: [{ resources: ['menu.html', 'prompt.html'], matches: ['https://*/*'] }],
    // Chrome 126 is the first with URL.parse. Firefox 127 is the first to grant host_permissions
    // at install.
    ...(browser === 'firefox'
      ? {
          browser_specific_settings: {
            gecko: {
              id: FIREFOX_ID,
              strict_min_version: '127.0',
              data_collection_permissions: { required: ['none'] },
            },
          },
        }
      : { key: CHROME_KEY, minimum_chrome_version: '126' }),
  }),
});
