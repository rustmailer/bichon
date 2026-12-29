/// <reference types="vitest" />
import { execFileSync } from 'node:child_process'
import { mkdirSync, writeFileSync } from 'node:fs'
import path from 'path'
import { defineConfig } from 'vitest/config'
import type { Plugin } from 'vite'
import react from '@vitejs/plugin-react-swc'
import { TanStackRouterVite } from '@tanstack/router-plugin/vite'

/**
 * Record which commit the SPA bundle was built from.
 *
 * The Pro server embeds `web/dist` into its release binary. Without this
 * file, a stale `dist` can be shipped and there is no way to tell which
 * source produced the UI. The Pro build script refuses release builds when
 * the recorded commit does not match the `bichon-vendor` submodule HEAD.
 */
function buildMetaPlugin(): Plugin {
  return {
    name: 'bichon-build-meta',
    closeBundle() {
      const vendorRoot = path.resolve(__dirname, '..')
      let commit = ''
      // Fail closed: if git is unavailable, release provenance cannot be
      // established, and the Pro build will reject the bundle.
      let dirty = true
      try {
        commit = execFileSync('git', ['rev-parse', 'HEAD'], { cwd: vendorRoot })
          .toString()
          .trim()
        dirty =
          execFileSync(
            'git',
            ['status', '--porcelain', '--untracked-files=no', '--', 'web'],
            { cwd: vendorRoot },
          )
            .toString()
            .trim().length > 0
      } catch {
        // Leave commit empty and dirty=true; the build metadata records that
        // provenance is unknown instead of guessing.
      }
      const meta = {
        commit,
        dirty,
        built_at: new Date().toISOString(),
        app_version: process.env.npm_package_version ?? null,
      }
      const dist = path.resolve(__dirname, 'dist')
      mkdirSync(dist, { recursive: true })
      writeFileSync(path.resolve(dist, 'build-meta.json'), JSON.stringify(meta, null, 2) + '\n')
    },
  }
}

// https://vite.dev/config/
export default defineConfig({
  base: '',
  plugins: [react(), TanStackRouterVite(), buildMetaPlugin()],
  server: {
    proxy: {
      // Development: forward API calls to the local Poem backend so the
      // browser sees same-origin requests and no CORS setup is needed.
      '/api': {
        target: 'http://127.0.0.1:15630',
        changeOrigin: false,
      },
      // Only the backend OIDC/OAuth2 callback belongs to the server; the SPA
      // routes `/oauth2` and `/oauth2-result` must still be served by Vite.
      // A leading `^` makes Vite treat the key as a regular expression.
      '^/oauth2/callback': {
        target: 'http://127.0.0.1:15630',
        changeOrigin: false,
      },
    },
  },
  resolve: {
    dedupe: ['react', 'react-dom'],
    alias: {
      '@': path.resolve(__dirname, './src'),

      // fix loading all icon chunks in dev mode
      // https://github.com/tabler/tabler-icons/issues/1233
      '@tabler/icons-react': '@tabler/icons-react/dist/esm/icons/index.mjs',
    },
  },
  test: {
    globals: true,
    environment: 'jsdom',
    setupFiles: './src/test/setup.ts',
    css: false,
  },
})
