// Build a disposable source snapshot. Never rewrite the phone's generated app.
import {cp, mkdir, readFile, readdir, realpath, rm, symlink, writeFile} from 'node:fs/promises'
import {spawnSync} from 'node:child_process'
import {basename, join, resolve} from 'node:path'
import {fileURLToPath} from 'node:url'
import {androidLargeScreenTarget} from './android-target.mjs'
import {androidTvConfig} from './android-manifest.mjs'
import {verifyFrontendBuild} from './verify-frontend-build.mjs'

const root = fileURLToPath(new URL('..', import.meta.url))
const args = process.argv.slice(2)
const tv = args.includes('--tv')
const windows = process.platform === 'win32'
const selected = androidLargeScreenTarget(args.filter(arg => arg !== '--tv'))
const buildRoot = join(root, 'artifacts/build', tv ? 'android-tv' : 'large-screen')
const workspace = join(root, tv ? 'artifacts/build/android-tv/source' : 'artifacts/build/large-screen/source', selected.label)
const cache = process.env.CARGO_TARGET_DIR ? resolve(root, process.env.CARGO_TARGET_DIR) : join(buildRoot, 'cargo')
const env = {...process.env, CARGO_TARGET_DIR: cache}
const excluded = new Set(['.git', '.env', 'node_modules', 'target', 'gen', 'build', '.gradle', '.build', '.swiftpm', '.tauri', '.android-icons', '.ios-icons', '.DS_Store'])
function run(command, args, cwd = workspace) {
  const result = spawnSync(command, args, {cwd, env, stdio: 'inherit'})
  if (result.error) throw result.error
  if (result.status !== 0) throw Error(`Build command failed (${result.status}): ${command}`)
}
await mkdir(workspace, {recursive: true})
if (await realpath(workspace) !== workspace) throw new Error(`Unexpected build snapshot path: ${workspace}`)
await rm(workspace, {recursive: true, force: true})
await mkdir(workspace, {recursive: true})
for (const name of ['package.json', 'package-lock.json', 'tsconfig.json', 'vite.config.ts', 'index.html', 'large-screen.html', 'src', 'src-tauri', 'native', 'public', 'assets', 'scripts']) {
  await cp(join(root, name), join(workspace, name), {recursive: true, filter: path => !excluded.has(basename(path)) && !basename(path).startsWith('.env.')})
}
await symlink(join(root, 'node_modules'), join(workspace, 'node_modules'), windows ? 'junction' : 'dir')
run('node', ['scripts/mobile-version.mjs', 'large-screen'])
// Each Gradle ABI task starts Tauri with the platform configuration.
const largeConfig = JSON.parse(await readFile(join(workspace, 'src-tauri/tauri.large-screen.conf.json'), 'utf8'))
await writeFile(join(workspace, 'src-tauri/tauri.android.conf.json'), JSON.stringify(tv ? androidTvConfig(largeConfig) : largeConfig, null, 2) + '\n')
run('node', ['scripts/tauri.mjs', 'android', 'init', '--ci', '--skip-targets-install'])
run('node', ['scripts/android-prepare.mjs', tv ? '--tv' : '--large-screen'])
const debug = selected.args.includes('--debug') || selected.args.includes('-d')
// Tauri's build script writes Kotlin into the generated project. A cached
// build from another snapshot can leave those files missing in this one.
for (const rust of selected.rust) {
  run('cargo', ['clean', '--manifest-path', 'src-tauri/Cargo.toml', '-p', 'tauri', '--target', rust, ...(debug ? [] : ['--release'])])
}
const generated = join(workspace, 'src-tauri/gen/android')
if (windows) {
  // The Tauri CLI requires symlink privileges before it can launch Gradle.
  // If the Rust build succeeded, Gradle can package the same libraries from regular files.
  const profiles = debug ? 'debug' : 'release'
  const variant = debug ? 'Debug' : 'Release'
  const arches = selected.targets.map(target => target === 'aarch64' ? 'arm64' : 'arm')
  for (const [index, target] of selected.targets.entries()) {
    const result = spawnSync('node', ['scripts/tauri.mjs', 'android', 'build', '--apk', '--target', target, ...selected.args], {cwd: workspace, env, encoding: 'utf8', maxBuffer: 32 * 1024 * 1024})
    if (result.error) throw result.error
    process.stdout.write(result.stdout)
    process.stderr.write(result.stderr)
    if (result.status !== 0 && !result.stderr.includes('Failed to create a symbolic link')) throw new Error(`Android Rust build failed for ${target}`)
    const directory = join(generated, 'app/src/main/jniLibs', selected.abis[index])
    const library = 'libbilimusic_lib.so'
    await mkdir(directory, {recursive: true})
    await rm(join(directory, library), {force: true})
    await cp(join(cache, selected.rust[index], profiles, library), join(directory, library))
  }
  const skipRust = arches.flatMap(arch => ['-x', `:app:rustBuild${arch[0].toUpperCase()}${arch.slice(1)}${variant}`])
  const offline = process.env.BILIMUSIC_ANDROID_GRADLE_OFFLINE === '1' ? ['--offline'] : []
  run('cmd.exe', ['/d', '/c', 'gradlew.bat', `:app:assembleUniversal${variant}`, `-PabiList=${selected.abis.join(',')}`, `-ParchList=${arches.join(',')}`, `-PtargetList=${selected.targets.join(',')}`, '--no-daemon', '--console=plain', ...skipRust, ...offline], generated)
} else {
  run('node', ['scripts/tauri.mjs', 'android', 'build', '--apk', '--target', ...selected.targets, ...selected.args])
}
const {edition, platform, target: browserTarget, files} = await verifyFrontendBuild(join(workspace, 'dist-large-screen'), 'large-screen', 'chrome66', 'android')
console.log(`${edition} · ${platform} · ${browserTarget} · ${Object.keys(files).length} assets verified`)
const {version} = JSON.parse(await readFile(join(root, 'package.json'), 'utf8'))
const outputs = join(generated, 'app/build/outputs/apk/universal', debug ? 'debug' : 'release')
const apks = (await readdir(outputs)).filter(name => name.endsWith('.apk'))
if (apks.length !== 1) throw new Error(`Expected one large-screen APK in ${outputs}`)
const apk = join(outputs, apks[0])
const zip = windows ? spawnSync(join(env.JAVA_HOME, 'bin/jar.exe'), ['tf', apk], {encoding: 'utf8'}) : spawnSync('unzip', ['-Z1', apk], {encoding: 'utf8'})
if (zip.error) throw zip.error
const entries = zip.stdout?.split(/\r?\n/) ?? []
const abis = new Set(entries.map(name => /^lib\/([^/]+)\/[^/]+\.so$/.exec(name)?.[1]).filter(Boolean))
if (zip.status !== 0 || abis.size !== selected.abis.length || !selected.abis.every(abi => entries.includes(`lib/${abi}/libbilimusic_lib.so`))) {
  throw new Error(`APK must contain exactly these native builds: ${selected.abis.join(', ')}`)
}
const destination = join(root, tv ? 'artifacts/android-tv' : `artifacts/BiliMusic-${version}-Android-LargeScreen`)
await mkdir(destination, {recursive: true})
const name = tv ? `Mark-Music-TV-${version}-${selected.label}` : `BiliMusic_${version}_Android_LargeScreen_${selected.label}`
const target = join(destination, `${name}${debug ? '-debug' : '-unsigned'}.apk`)
await cp(apk, target)
console.log(`Large-screen APK: ${target}`)
