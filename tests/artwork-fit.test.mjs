import {test} from 'node:test'
import assert from 'node:assert/strict'
import {build} from 'esbuild'
const output = await build({entryPoints: ['src/features/lyrics/useArtworkFit.ts'], bundle: true, write: false, format: 'esm', platform: 'node'})
const {fitArtwork} = await import(`data:text/javascript;base64,${Buffer.from(output.outputFiles[0].text).toString('base64')}`)
test('歌曲大封面使用可用宽高内的固定方形画框', () => {
  for (const [width, height, compact] of [
    [320, 390, false],
    [500, 180, false],
    [342, 192, true],
    [200, 342, true]
  ]) {
    const fit = fitArtwork(width, height, compact)
    assert.ok(fit.width <= width && fit.height <= height)
    assert.equal(fit.width, fit.height)
  }
  assert.deepEqual(fitArtwork(342, 192, true), {width: 192, height: 192})
  assert.equal(fitArtwork(0, 192, true), undefined)
  assert.deepEqual(fitArtwork(1000, 800, false), {width: 320, height: 320})
})
