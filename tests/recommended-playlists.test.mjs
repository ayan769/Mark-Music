import {test} from 'node:test'
import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import {build} from 'esbuild'

const bundle = await build({entryPoints: ['src/services/recommendedPlaylists.ts'], bundle: true, platform: 'node', format: 'cjs', write: false})
const module = {exports: {}}
new Function('require', 'module', 'exports', bundle.outputFiles[0].text)(createRequire(import.meta.url), module, module.exports)
const {dailyRecommendedPlaylists, recommendationDay} = module.exports

const playlist = bvid => ({bvid, title: '推荐歌单', uploaderName: '音乐区', coverUrl: 'https://i0.hdslb.com/cover.jpg', durationSeconds: 1801, playCount: 250})

function setStorageAndBridge(invoke) {
  const storage = new Map()
  Object.defineProperty(globalThis, 'localStorage', {
    configurable: true,
    value: {getItem: key => storage.get(key) ?? null, setItem: (key, value) => storage.set(key, value)}
  })
  globalThis.window = {__TAURI_INTERNALS__: {invoke}}
}

test('each local day gets one successful refresh and failures can be retried', async t => {
  t.mock.timers.enable({apis: ['Date'], now: new Date(2026, 11, 9, 23, 59).getTime()})
  let requests = 0
  setStorageAndBridge(async command => {
    assert.equal(command, 'bili_recommended_playlists')
    if (++requests === 2) throw new Error('temporarily offline')
    return [playlist(`BV-${requests}`)]
  })
  const day = recommendationDay()
  assert.equal(day, '2026-12-09')
  assert.deepEqual(await dailyRecommendedPlaylists(day), [playlist('BV-1')])
  await dailyRecommendedPlaylists(day)
  assert.equal(requests, 1)

  t.mock.timers.setTime(new Date(2026, 11, 10).getTime())
  const nextDay = recommendationDay()
  assert.equal(nextDay, '2026-12-10')
  await assert.rejects(dailyRecommendedPlaylists(nextDay), /temporarily offline/)
  assert.deepEqual(await dailyRecommendedPlaylists(day), [playlist('BV-1')])
  assert.deepEqual(await dailyRecommendedPlaylists(nextDay), [playlist('BV-3')])
  await dailyRecommendedPlaylists(nextDay)
  assert.equal(requests, 3)
})

test('a response from before midnight cannot overwrite the new day', async t => {
  t.mock.timers.enable({apis: ['Date'], now: new Date(2026, 11, 31, 23, 59).getTime()})
  let finish
  let requests = 0
  setStorageAndBridge(() => (++requests === 1 ? new Promise(resolve => (finish = resolve)) : [playlist('BV-new')]))
  const pending = dailyRecommendedPlaylists(recommendationDay())
  t.mock.timers.setTime(new Date(2027, 0, 1).getTime())
  const day = recommendationDay()
  await dailyRecommendedPlaylists(day)
  finish([playlist('BV-old')])
  await pending
  assert.deepEqual(await dailyRecommendedPlaylists(day), [playlist('BV-new')])
  assert.equal(requests, 2)
})

test('an incomplete local entry is refreshed', async t => {
  t.mock.timers.enable({apis: ['Date'], now: new Date(2026, 11, 9).getTime()})
  const day = recommendationDay()
  setStorageAndBridge(() => [playlist('BV-new')])
  localStorage.setItem('recommended-playlists-v2', JSON.stringify({day, items: [{bvid: 'BV-incomplete'}]}))
  assert.deepEqual(await dailyRecommendedPlaylists(day), [playlist('BV-new')])
})

test('a snapshot sorted by play count is refreshed on upgrade even on the same day', async () => {
  const day = recommendationDay()
  setStorageAndBridge(() => [playlist('BV-new')])
  localStorage.setItem('recommended-playlists-v1', JSON.stringify({day, items: [playlist('BV-old')]}))
  assert.deepEqual(await dailyRecommendedPlaylists(day), [playlist('BV-new')])
})
