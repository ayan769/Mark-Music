import assert from 'node:assert/strict'
import {readFile} from 'node:fs/promises'
import test from 'node:test'
import {transform} from 'esbuild'

const source = await readFile(new URL('../src/features/settings/lanQr.ts', import.meta.url), 'utf8')
const {code} = await transform(source, {loader: 'ts', format: 'esm'})
const {scanLanQr} = await import('data:text/javascript;base64,' + Buffer.from(code).toString('base64'))

test('the central scan preserves camera pixels and the full-frame pass keeps the entire view', () => {
  const samples = []
  const context = {
    drawImage(...args) {
      samples.push(args)
    },
    getImageData() {
      return {data: new Uint8ClampedArray()}
    }
  }
  const canvas = {width: 0, height: 0, getContext: () => context}
  const frame = {}
  const decode = () => null

  scanLanQr(decode, canvas, frame, 1920, 1080, 'center')
  assert.deepEqual(samples[0], [frame, 609, 189, 702, 702, 0, 0, 702, 702])
  assert.equal(canvas.width, 702)
  assert.equal(canvas.height, 702)

  scanLanQr(decode, canvas, frame, 1920, 1080)
  assert.deepEqual(samples[1], [frame, 0, 0, 1920, 1080, 0, 0, 1600, 900])
  assert.equal(canvas.width, 1600)
  assert.equal(canvas.height, 900)
})
