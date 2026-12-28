import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import test from 'node:test'
import {build} from 'esbuild'
import {installDom, removeDom} from './helpers/jsdom.mjs'

test('search allows a manual retry only after the server cooldown, without fetching on expiry', async t => {
  const dom = installDom()
  const require = createRequire(import.meta.url)
  const {createElement} = require('react')
  const {QueryClient, QueryClientProvider} = require('@tanstack/react-query')
  const {act, cleanup, fireEvent, render} = require('@testing-library/react')
  const client = new QueryClient({defaultOptions: {queries: {retry: false, gcTime: Infinity}}})
  t.after(() => {
    cleanup()
    client.clear()
    removeDom(dom)
  })

  const now = Date.UTC(2026, 11, 18, 9, 9, 11)
  const retryAt = now + 5_000
  let searches = 0
  globalThis.isTauri = true
  t.after(() => delete globalThis.isTauri)
  window.matchMedia = media => ({media, matches: media === '(prefers-reduced-motion: reduce)'})
  window.__TAURI_INTERNALS__ = {
    invoke: async command => {
      if (command === 'collections_list') return {folders: [], items: []}
      if (command !== 'bili_search') return []
      if (++searches === 1) throw {code: 'bili_rate_limited', retryAt}
      return {items: [], page: 1, pageSize: 20, total: 0}
    }
  }
  const {outputFiles: [output]} = await build({
    entryPoints: ['src/features/search/SearchView.tsx'],
    bundle: true,
    write: false,
    format: 'cjs',
    platform: 'node',
    jsx: 'automatic',
    loader: {'.css': 'empty'},
    define: {'import.meta.env': '{}'},
    external: ['react', 'react-dom', '@tanstack/react-query']
  })
  const mod = {exports: {}}
  new Function('module', 'exports', 'require', output.text)(mod, mod.exports, require)

  t.mock.timers.enable({apis: ['Date'], now})
  let expire
  const setTimeout = window.setTimeout.bind(window)
  t.mock.method(window, 'setTimeout', (callback, delay, ...args) => {
    if (delay === 5_000) {
      expire = callback
      return 0
    }
    return setTimeout(callback, delay, ...args)
  })

  const view = render(createElement(QueryClientProvider, {client}, createElement(mod.exports.SearchView, {query: '歌曲', active: true})))
  const retry = await view.findByRole('button', {name: '重新尝试'})
  assert.equal(retry.disabled, true)
  assert.match(view.getByRole('status').textContent, /:\d{2}:16 后可重试/)
  fireEvent.click(retry)
  assert.equal(searches, 1)
  assert.equal(typeof expire, 'function')

  await act(async () => {
    t.mock.timers.setTime(retryAt)
    expire()
  })
  assert.equal(retry.disabled, false)
  assert.match(view.getByRole('status').textContent, /可重试$/)
  assert.equal(searches, 1)

  fireEvent.click(retry)
  await view.findByText('没有找到结果')
  assert.equal(searches, 2)
})
