import {defineConfig, type Plugin} from 'vite'
import react from '@vitejs/plugin-react'
import {createHash} from 'node:crypto'
import {readdir, readFile, writeFile} from 'node:fs/promises'
import {join} from 'node:path'
import {platformBuildNumber} from './scripts/build-number.mjs'

function frontendProvenance(edition: string, platform: string): Plugin {
  let target: string | string[] | false
  let publicDir = ''
  async function publicFiles(directory: string, prefix = ''): Promise<string[]> {
    const entries = await readdir(directory, {withFileTypes: true})
    const files = await Promise.all(
      entries.map(entry => {
        const name = prefix + entry.name
        return entry.isDirectory() ? publicFiles(join(directory, entry.name), name + '/') : [name]
      })
    )
    return files.flat()
  }
  return {
    name: 'bilimusic-frontend-provenance',
    apply: 'build',
    configResolved(config) {
      target = config.build.target
      publicDir = config.build.copyPublicDir ? config.publicDir : ''
    },
    async writeBundle(options, bundle) {
      if (!options.dir) throw new Error('Missing frontend output directory')
      const folder = options.dir
      const copiedFiles = publicDir ? await publicFiles(publicDir) : []
      const filenames = [...new Set([...Object.keys(bundle), ...copiedFiles])].sort()
      const files = Object.fromEntries(
        await Promise.all(
          filenames.map(async name => [
            name,
            createHash('sha256')
              .update(await readFile(join(folder, name)))
              .digest('hex')
          ])
        )
      )
      await writeFile(
        join(folder, 'frontend-build.json'),
        JSON.stringify(
          {
            edition,
            platform,
            target,
            files
          },
          null,
          2
        )
      )
    }
  }
}

const androidWebViewPreflight: Plugin = {
  name: 'bilimusic-android-webview-preflight',
  apply: 'build',
  transformIndexHtml: {
    order: 'post',
    handler(html) {
      const entry = /<script type="module" crossorigin src="([^"]+)"><\/script>/
      if (!entry.test(html)) throw new Error('Missing module entry for Android WebView preflight')
      return html.replace(entry, '<meta name="bilimusic-android-entry" content="$1">').replace(/<link rel="modulepreload"[^>]*>/g, '')
    }
  }
}

export default defineConfig(({mode}) => {
  const tv = mode === 'android-tv'
  const largeScreen = mode === 'large-screen' || tv
  // Tauri reports the Rust target's androideabi suffix for ARMv7.
  const tauriPlatform = process.env.TAURI_ENV_PLATFORM === 'androideabi' ? 'android' : process.env.TAURI_ENV_PLATFORM
  const platform = tauriPlatform || process.env.VITE_BILIMUSIC_PLATFORM || 'shared'
  return {
    plugins: [
      react(),
      frontendProvenance(largeScreen ? 'large-screen' : 'standard', platform),
      ...(largeScreen
        ? [
            {
              name: 'bilimusic-large-screen-entry',
              transformIndexHtml: {order: 'pre' as const, handler: (html: string) => html.replace('/src/main.tsx', '/src/large-screen/main.tsx')}
            }
          ]
        : tauriPlatform === 'android'
          ? [androidWebViewPreflight]
          : [])
    ],
    define: {
      'import.meta.env.VITE_BILIMUSIC_EDITION': JSON.stringify(largeScreen ? 'large-screen' : 'standard'),
      'import.meta.env.VITE_BILIMUSIC_TV': JSON.stringify(tv ? 'true' : ''),
      __BILIMUSIC_BUILD_NUMBER__: platformBuildNumber()
    },
    clearScreen: false,
    optimizeDeps: {entries: ['index.html']},
    server: {
      host: process.env.TAURI_DEV_HOST || '127.0.0.1',
      port: 1420,
      strictPort: true,
      // The Tauri build owns src-tauri. Watching target/ crashes Vite on Windows
      // when Cargo replaces a locked .exe (EBUSY) and is wasted work everywhere else.
      watch: {ignored: ['**/artifacts/**', '**/dist-large-screen/**', '**/src-tauri/**']}
    },
    envPrefix: ['VITE_', 'TAURI_'],
    build: {
      outDir: largeScreen ? 'dist-large-screen' : 'dist',
      // Many car head units have a vendor-pinned Android WebView.
      target: largeScreen ? 'chrome66' : tauriPlatform === 'android' ? 'chrome91' : tauriPlatform === 'windows' ? 'chrome105' : 'safari13',
      minify: process.env.TAURI_ENV_DEBUG ? false : 'esbuild',
      sourcemap: Boolean(process.env.TAURI_ENV_DEBUG)
    }
  }
})
