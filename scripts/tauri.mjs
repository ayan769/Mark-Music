import {spawnSync} from 'node:child_process'
import {createRequire} from 'node:module'
import {platformBuildNumber} from './build-number.mjs'

const require = createRequire(import.meta.url)
// Tauri forwards TAURI-prefixed variables to the Rust compiler launched by Xcode and Gradle.
const env = {...process.env, TAURI_BILIMUSIC_BUILD_NUMBER: String(platformBuildNumber())}
const args = process.argv.slice(2)

const result = spawnSync(process.execPath, [require.resolve('@tauri-apps/cli/tauri.js'), ...args], {env, stdio: 'inherit'})
if (result.error) throw result.error
process.exitCode = result.status ?? 1
