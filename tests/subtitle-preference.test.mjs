import assert from 'node:assert/strict'
import test from 'node:test'
import {build} from 'esbuild'

const output = await build({
  entryPoints: ['src/features/lyrics/autoAlignment.ts'],
  bundle: true,
  write: false,
  format: 'cjs',
  platform: 'node',
  plugins: [
    {
      name: 'subtitle-preference-fixture',
      setup(builder) {
        const modules = {
          mediaSources: 'export const getSubtitles=(...args)=>fixture.invoke("choices",args); export const getSubtitleLines=(...args)=>fixture.invoke("lines",args)',
          offlinePlayback: 'export const useOfflinePlayback={getState:()=>({offline:false})}'
        }
        builder.onResolve({filter: /\/(mediaSources|offlinePlayback)$/}, ({path}) => ({path: path.split('/').at(-1), namespace: 'fixture'}))
        builder.onLoad({filter: /.*/, namespace: 'fixture'}, ({path}) => ({contents: modules[path]}))
      }
    }
  ]
})
const module = {exports: {}}
const context = {track: {source: {provider: 'bilibili', bvid: 'BVsubtitle', cid: 1}}, calls: [], choices: [], captions: {}}
new Function('module', 'exports', 'fixture', output.outputFiles[0].text)(module, module.exports, {
  invoke(name, args) {
    context.calls.push([name, ...args])
    return name === 'choices' ? context.choices : context.captions[args[2]]
  }
})
const {automaticLyricBias} = module.exports
const choice = (language, languageKey, ai = false) => ({language, languageKey, label: language, ai})

test('automatic alignment prefers native cues by default and honors an exact saved choice', async () => {
  const storage = new Map()
  Object.defineProperty(globalThis, 'localStorage', {configurable: true, value: {getItem: key => storage.get(key) ?? null}})
  const tags = [choice('ai-zh', 'zh', true), choice('zh-CN', 'zh')]
  context.choices = tags
  const lines = ['远方依稀还有那山川', '月亮照在我心间', '一片晚霞染红天空', '我们再次出发吧'].map((text, i) => ({text, timeMs: 10_000 + i * 5000}))
  const shifted = offset => lines.map(line => ({...line, timeMs: line.timeMs + offset}))
  context.captions = {'ai-zh': shifted(2000), 'zh-CN': shifted(1000)}
  const calculate = () => automaticLyricBias(context.track.source, lines, () => true)
  assert.equal((await calculate()).biasMs, 1000)
  assert.deepEqual(
    context.calls.filter(([method]) => method === 'lines').map(args => args[3]),
    ['zh-CN']
  )
  context.captions['zh-CN'] = []
  assert.equal((await calculate()).biasMs, 2000)
  assert.deepEqual(
    context.calls.filter(([method]) => method === 'lines').map(args => args[3]),
    ['zh-CN', 'zh-CN', 'ai-zh']
  )

  context.captions['zh-CN'] = shifted(1000)
  storage.set('lyrics-subtitle-language', JSON.stringify(tags[0]))
  context.calls = []
  assert.equal((await calculate()).biasMs, 2000)
  assert.deepEqual(
    context.calls.filter(([method]) => method === 'lines').map(args => args[3]),
    ['ai-zh']
  )
})
