// DevEco supplies JSON5 for the generated project templates.
import {readFileSync, writeFileSync} from 'node:fs'
import {createRequire} from 'node:module'
import {join} from 'node:path'

const [parser, root, versionJson] = process.argv.slice(2)
const {parse} = createRequire(import.meta.url)(parser)
const version = JSON.parse(versionJson)
const {productName} = JSON.parse(readFileSync(new URL('../src-tauri/tauri.conf.json', import.meta.url), 'utf8'))
const reason = 'plugin_microphone_reason'

function edit(file, update) {
  const path = join(root, file)
  const value = parse(readFileSync(path, 'utf8'))
  update(value)
  writeFileSync(path, JSON.stringify(value, null, 2) + '\n')
}

edit('build-profile.json5', ({app}) => {
  for (const product of app.products) {
    if (!app.signingConfigs?.some(config => config.name === product.signingConfig)) delete product.signingConfig
    product.compatibleSdkVersion = '6.0.0(20)'
    product.targetSdkVersion = version.target
  }
})
edit('AppScope/app.json5', ({app}) => {
  Object.assign(app, {bundleName: 'app.bilimusic.harmony', icon: '$media:app_icon', label: '$string:app_name', versionName: version.version, versionCode: version.code})
})
edit('AppScope/resources/base/element/string.json', ({string}) => {
  const name = string.find(item => item.name === 'app_name')
  if (name) name.value = productName
  else string.push({name: 'app_name', value: productName})
})
edit('entry/src/main/module.json5', ({module}) => {
  const ability = module.abilities[0]
  Object.assign(ability, {icon: '$media:app_icon', startWindowIcon: '$media:app_icon', backgroundModes: ['audioPlayback']})
  module.requestPermissions = [{name: 'ohos.permission.INTERNET'}, {name: 'ohos.permission.GET_NETWORK_INFO'}, {name: 'ohos.permission.KEEP_BACKGROUND_RUNNING'}]
})
edit('entry/src/main/resources/base/element/string.json', resources => {
  resources.string = resources.string.filter(item => item.name !== reason)
  for (const item of resources.string) {
    if (item.name === 'EntryAbility_label' || item.name === 'module_desc') item.value = productName
  }
})
