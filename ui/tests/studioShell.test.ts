import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createServer } from 'vite';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { fileURLToPath } from 'node:url';

test('keyboard users can reach all primary workspaces and theme settings without opening an inspector', async () => {
  const vite = await createServer({
    root: fileURLToPath(new URL('../', import.meta.url)),
    server: { middlewareMode: true, hmr: false, ws: false, watch: null },
    optimizeDeps: { noDiscovery: true },
  });
  const savedStorage = Object.getOwnPropertyDescriptor(globalThis, 'localStorage');
  Object.defineProperty(globalThis, 'localStorage', {configurable:true, value:{getItem:() => null}});
  try {
    const { App } = await vite.ssrLoadModule('/src/App.tsx');
    const html = renderToStaticMarkup(createElement(App));
    const header = html.match(/<header[^>]*>(.*?)<\/header>/s)?.[1] ?? '';
    const nav = header.match(/<nav[^>]*>(.*?)<\/nav>/s)?.[1] ?? '';
    assert.equal(nav.match(/<button\b/g)?.length ?? 0, 5);
    assert.equal(nav.match(/aria-current="page"/g)?.length ?? 0, 1);
    assert.ok(header.includes('aria-pressed="false"'), 'theme state must be exposed');
  } finally {
    if (savedStorage) Object.defineProperty(globalThis, 'localStorage', savedStorage);
    else Reflect.deleteProperty(globalThis, 'localStorage');
    await vite.close();
  }
});
