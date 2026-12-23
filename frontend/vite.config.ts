import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';
import { fileURLToPath, URL } from 'node:url';

// Built into dist/, which the Rust program embeds and serves (crates/service/build.rs).
export default defineConfig({
  base: '/',
  plugins: [svelte(), tailwindcss()],
  resolve: { alias: { $lib: fileURLToPath(new URL('./src/lib', import.meta.url)) } },
  server: {
    proxy: { '/admin': { target: process.env.TORWACHE_DEV_BACKEND ?? 'http://127.0.0.1:8081' } },
  },
  // the policy of the page allows no data: URLs for scripts or fonts
  build: { outDir: 'dist', emptyOutDir: true, assetsInlineLimit: 0 },
});
