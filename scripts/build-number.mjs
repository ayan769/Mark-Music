import {readFileSync} from 'node:fs'

export function platformBuildNumber(env = process.env) {
  const build = env.BILIMUSIC_BUILD_NUMBER || env.TAURI_BILIMUSIC_BUILD_NUMBER || readFileSync(new URL('../src-tauri/build-number.txt', import.meta.url), 'utf8').trim()
  if (!/^(?:[1-9]|[1-4]\d|50)$/.test(build)) throw new Error('BILIMUSIC_BUILD_NUMBER must be an integer from 1 to 50.')
  return Number(build)
}
