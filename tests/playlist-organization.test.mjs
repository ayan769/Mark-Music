import assert from 'node:assert/strict'
import {createRequire} from 'node:module'
import {test} from 'node:test'
import {build} from 'esbuild'

const bundle = await build({
  stdin: {
    contents: 'export * from "./src/services/playlistOrganization"; export {playlistSongInput} from "./src/domain/playlistSongInput"; export {songQueries} from "./src/domain/songIdentity";',
    resolveDir: process.cwd()
  },
  bundle: true,
  write: false,
  platform: 'node',
  format: 'cjs',
  plugins: [
    {
      name: 'playlist-metadata-bridge',
      setup(builder) {
        builder.onResolve({filter: /^\.\/desktopApi$|^@tauri-apps\/api\/core$/}, ({path}) => ({path, namespace: 'playlist-test'}))
        builder.onLoad({filter: /.*/, namespace: 'playlist-test'}, ({path}) => ({
          contents:
            path === './desktopApi'
              ? 'export const fromStoredTrack = row => row; export const listPlaylistTracks = id => fixture.list(id); export const searchMetadataCatalog = (title, artist, source, context) => fixture.search(title, artist, context);'
              : 'export const invoke = (command, payload) => fixture.invoke(command, payload);'
        }))
      }
    }
  ]
})
const mod = {exports: {}}
new Function('exports', 'require', 'module', bundle.outputFiles[0].text)(mod.exports, createRequire(import.meta.url), mod)
const {playlistSongInput, choosePlaylistMetadata, organizePlaylistMetadata, songQueries} = mod.exports
const track = (id, title, extra = {}) => ({id, title, source: {uploaderName: '4K 音乐修复馆'}, ...extra})
const match = (trackName, artistName, collectionName) => ({trackName, artistName, collectionName, source: 'netease', trackId: trackName})

test('playlist organization strips video presentation and verifies title, artist and album', () => {
  const rows = [
    ['周杰伦 - 发如雪', '发如雪', '周杰伦', '十一月的萧邦'],
    ['【4K修复】周杰伦 - 稻香 MV 2160P修复版 简体', '稻香', '周杰伦', '魔杰座'],
    ['【4K修复 中国风神曲】周杰伦 费玉清 - 千里之外 MV 2160P修复版', '千里之外', '周杰伦 / 费玉清', '依然范特西']
  ]
  for (const [videoTitle, title, artist, album] of rows) {
    const input = playlistSongInput(track('x', videoTitle, {artist: '4K 音乐修复馆'}))
    assert.deepEqual(choosePlaylistMetadata(input, [match(title, '其他歌手', '其他专辑'), match(title, artist, album)]), {title, artist, album})
  }
  assert.equal(choosePlaylistMetadata({title: '后来'}, [match('后来', '刘若英', '我等你'), match('后来', '其他歌手', '其他专辑')]), undefined)
  assert.equal(choosePlaylistMetadata({title: '红豆 (现场版)', artist: '王菲'}, [match('红豆', '王菲', '唱游')]), undefined)
  assert.equal(choosePlaylistMetadata({title: '红豆', artist: '王菲'}, [match('红豆', '王菲')]), undefined)
  assert.equal(playlistSongInput(track('x', '推荐歌单 周杰伦歌曲合集')).title, '')
})

test('organization recovers the singer from a matching single-part caption and keeps the edited video title', async () => {
  const caption = '王力宏《爱错》百万豪装录音棚大声听【Hi-res】'
  const wrongLove = track('wrong-love', '《愛錯》百万豪装录音棚大声听【Hi-res】', {
    sourceTitleContext: {videoTitle: caption, partTitle: caption, partCount: 1, season: {title: '王力宏'}}
  })
  const nocturneTitle = '【4K修复】周杰伦 - 夜曲 MV 2160P修复版'
  const nocturne = track('nocturne', nocturneTitle, {titleOverridden: true})
  const nocturneMatch = match('夜曲', '周杰伦', '十一月的萧邦')
  for (const title of [nocturneTitle, nocturneTitle + ' 新专辑《最伟大的作品》即将发行']) {
    assert.deepEqual(choosePlaylistMetadata(playlistSongInput({...nocturne, title}), [nocturneMatch]), {title: '夜曲', artist: '周杰伦', album: '十一月的萧邦'})
  }

  for (const videoTitle of ['王力宏《花田错》录音棚大声听', '王力宏《爱错》 (Live)', '王力宏《爱错》《花田错》']) {
    const input = playlistSongInput({...wrongLove, sourceTitleContext: {...wrongLove.sourceTitleContext, videoTitle}})
    assert.deepEqual(songQueries(input), [{title: '愛錯', artist: ''}])
  }
  assert.deepEqual(songQueries(playlistSongInput({...wrongLove, sourceTitleContext: {...wrongLove.sourceTitleContext, partCount: 2}})), [{title: '愛錯', artist: ''}])

  const writes = []
  const progress = []
  globalThis.window = {dispatchEvent() {}}
  globalThis.fixture = {
    list: async () => [nocturne, wrongLove],
    search: async (title, artist, source) => {
      assert.deepEqual(songQueries({title, artist, source}), [{title: '爱错', artist: '王力宏'}])
      return [match('爱错', 'en（王翊恩）', '爱错'), match('爱错(Live)', '王力宏', '2008世界巡回演唱会'), match('愛錯', '王力宏', '心中的日月')]
    },
    invoke: async (command, payload) => {
      if (command === 'account_session') return 'account-1'
      assert.equal(command, 'playlist_organize_track_metadata')
      writes.push(payload)
      return {id: payload.trackId, ...payload.patch}
    }
  }
  await organizePlaylistMetadata(
    'playlist',
    new AbortController().signal,
    state => progress.push(state),
    () => {}
  )
  assert.deepEqual(writes, [{playlistId: 'playlist', trackId: 'wrong-love', expectedAccountSession: 'account-1', patch: {title: '愛錯', artist: '王力宏', album: '心中的日月'}}])
  assert.deepEqual(progress.at(-1), {done: 2, total: 2, matched: 1, kept: 1, unmatched: 0, failed: 0})
})

test('organizing uses the complete playlist, preserves existing overrides, and reports partial success', async () => {
  const writes = []
  const notifications = []
  globalThis.window = {dispatchEvent: event => notifications.push(event.type)}
  globalThis.fixture = {
    list: async id => {
      assert.equal(id, 'system:favorites')
      return [track('1', '周杰伦 - 稻香'), track('2', '手动编辑', {titleOverridden: true}), track('3', '找不到的歌曲')]
    },
    search: async title => (title.includes('稻香') ? [match('稻香', '周杰伦', '魔杰座')] : []),
    invoke: async (command, payload) => {
      if (command === 'account_session') return 'account-1'
      assert.equal(command, 'playlist_organize_track_metadata')
      writes.push(payload)
      return {id: payload.trackId, ...payload.patch}
    }
  }
  const updates = []
  const progress = []
  await organizePlaylistMetadata(
    'system:favorites',
    new AbortController().signal,
    state => progress.push(state),
    saved => updates.push(saved)
  )
  assert.deepEqual(writes, [{playlistId: 'system:favorites', trackId: '1', expectedAccountSession: 'account-1', patch: {title: '稻香', artist: '周杰伦', album: '魔杰座'}}])
  assert.deepEqual(updates, [{id: '1', title: '稻香', artist: '周杰伦', album: '魔杰座'}])
  assert.deepEqual(progress.at(-1), {done: 3, total: 3, matched: 1, kept: 1, unmatched: 1, failed: 0})
  assert.deepEqual(notifications, ['bilimusic-data-changed'])
})

test('a catalog response received after stopping cannot write song information', async () => {
  const controller = new AbortController()
  let commits = 0
  globalThis.fixture = {
    list: async () => [track('1', '周杰伦 - 稻香')],
    search: async () => {
      controller.abort()
      return [match('稻香', '周杰伦', '魔杰座')]
    },
    invoke: async command => {
      if (command === 'account_session') return 'account-1'
      commits++
    }
  }
  await assert.rejects(
    organizePlaylistMetadata(
      'playlist',
      controller.signal,
      () => {},
      () => {}
    ),
    {name: 'AbortError'}
  )
  assert.equal(commits, 0)
})
