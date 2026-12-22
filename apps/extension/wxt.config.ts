import { defineConfig } from 'wxt';

import { CHROME_KEY, FIREFOX_ID } from './identity';

export default defineConfig({
  manifestVersion: 3,
  manifest: ({ browser }) => ({
    name: 'Sarout',
    description: 'Fill logins and generate passwords from your local Sarout vault.',
    permissions: ['nativeMessaging', 'activeTab'],
    // 126 is the first version of both with URL.parse.
    ...(browser === 'firefox'
      ? {
          browser_specific_settings: {
            gecko: {
              id: FIREFOX_ID,
              strict_min_version: '126.0',
              data_collection_permissions: { required: ['none'] },
            },
          },
        }
      : { key: CHROME_KEY, minimum_chrome_version: '126' }),
  }),
});
