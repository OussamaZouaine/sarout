import { invoke } from '@tauri-apps/api/core';
import { StrictMode, useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';

function App() {
  const [exists, setExists] = useState<boolean | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    invoke<boolean>('vault_exists')
      .then(setExists)
      .catch((e: unknown) => setError(String(e)));
  }, []);

  let status = 'Checking…';
  if (error) status = `Could not check the vault: ${error}`;
  else if (exists !== null) status = exists ? 'A vault exists.' : 'No vault yet.';

  return (
    <main>
      <h1>Sarout</h1>
      <p role={error ? 'alert' : undefined}>{status}</p>
    </main>
  );
}

const root = document.getElementById('root');
if (!root) throw new Error('missing #root element');

createRoot(root).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
