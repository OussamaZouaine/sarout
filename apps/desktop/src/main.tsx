import { invoke } from '@tauri-apps/api/core';
import { StrictMode, useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { Onboarding } from './Onboarding';
import './styles.css';

function App() {
  const [exists, setExists] = useState<boolean | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    invoke<boolean>('vault_exists')
      .then(setExists)
      .catch((e: unknown) => setError(String(e)));
  }, []);

  let body;
  if (error) body = <p role="alert">Could not check the vault: {error}</p>;
  else if (exists === null) body = <p>Checking…</p>;
  else if (exists) body = <p>A vault exists.</p>;
  else body = <Onboarding onDone={() => setExists(true)} />;

  return (
    <main>
      <h1>Sarout</h1>
      {body}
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
