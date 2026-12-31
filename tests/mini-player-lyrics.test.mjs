import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import test from 'node:test'
import {build} from 'esbuild'
import {createElement} from 'react'
import {renderToStaticMarkup} from 'react-dom/server'

const require = createRequire(import.meta.url)
const {QueryClient, QueryClientProvider} = require('@tanstack/react-query')

const boundaries = new Map([
  ['playerStore', 'export const usePlayerStore = selector => selector(globalThis.miniPlayback)'],
  ['desktopApi', 'export const inDesktopShell = true; export const getStoredLyrics = async () => null; export const commandErrorMessage = String'],
  ['immersiveWindow', 'export const setMiniPlayerPanel = async () => {}']
])

const output = await build({
  stdin: {
    contents: `export { MiniPlayer } from './src/features/player/MiniPlayer';
      export { accountQueryKey } from './src/services/queryKeys';`,
    resolveDir: process.cwd()
  },
  bundle: true,
  write: false,
  format: 'cjs',
  platform: 'node',
  jsx: 'automatic',
  external: ['react', '@tanstack/react-query', 'zustand'],
  plugins: [
    {
      name: 'mini-player-boundaries',
      setup(builder) {
        builder.onResolve({filter: /\/(playerStore|desktopApi|immersiveWindow)$/}, ({path}) => ({
          path: path.split('/').at(-1),
          namespace: 'fixture'
        }))
        builder.onLoad({filter: /.*/, namespace: 'fixture'}, ({path}) => ({contents: boundaries.get(path)}))
      }
    }
  ]
})
const module = {exports: {}}
new Function('require', 'module', 'exports', output.outputFiles[0].text)(require, module, module.exports)
const {MiniPlayer, accountQueryKey} = module.exports

const track = {id: 'bilibili:BVfixture:1', title: '测试歌曲', artist: '', source: {provider: 'bilibili', bvid: 'BVfixture', cid: 1}}
const saved = {rawText: '[00:01.00]第一句歌词\n[00:02.50]第二句歌词', biasMs: 1500}

function renderLyric({current = track, position = 3, matchedLyrics} = {}) {
  globalThis.miniPlayback = {current, progressSeconds: position, durationSeconds: 30, volume: 1, status: 'paused'}
  const client = new QueryClient()
  if (matchedLyrics) client.setQueryData(accountQueryKey('mini-lyrics', current.id), matchedLyrics)
  const noop = () => {}
  const html = renderToStaticMarkup(
    createElement(
      QueryClientProvider,
      {client},
      createElement(MiniPlayer, {
        busy: false,
        onRestore: noop,
        onFavorite: noop,
        favoritePending: false,
        onError: noop
      })
    )
  )
  return html.match(/class="mini-marquee(?: scrolling)?" title="([^"]+)"/)?.[1]
}

test('the mini player shows matched lyrics with their saved offset and falls back to the artist', () => {
  assert.equal(renderLyric({current: {...track, artist: '歌手'}}), '歌手')
  assert.equal(renderLyric({matchedLyrics: saved, position: 2.4}), '歌手未知')
  assert.equal(renderLyric({matchedLyrics: saved, position: 3}), '第一句歌词')
  assert.equal(renderLyric({matchedLyrics: saved, position: 4}), '第二句歌词')
})
