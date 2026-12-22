import { defineConfig } from 'wxt';

import { CHROME_KEY, FIREFOX_ID } from './identity';

export default defineConfig({
  manifestVersion: 3,
  manifest: ({ browser }) => ({
    name: 'Sarout',
    description: 'Fill logins and generate passwords from your local Sarout vault.',
    permissions: ['nativeMessaging', 'activeTab'],
    ...(browser === 'firefox'
      ? {
          browser_specific_settings: {
            gecko: { id: FIREFOX_ID, data_collection_permissions: { required: ['none'] } },
          },
        }
      : { key: CHROME_KEY }),
  }),
});
