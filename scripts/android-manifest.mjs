// Refresh the two labels Tauri initializes when generating an Android project.
export function appLabelResources(xml, productName) {
  const label = JSON.stringify(productName).replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;')
  return xml.replace(/(<string\b[^>]*\bname="(?:app_name|main_activity_title)"[^>]*>)[\s\S]*?(<\/string>)/g, (_, start, end) => `${start}${label}${end}`)
}

// Used by both editions and unit-tested without an SDK or generated project.
export const tvPackage = 'app.bilimusic.tv'

export function androidTvConfig(config) {
  const productName = 'Mark Music TV'
  return {
    ...config,
    productName,
    identifier: tvPackage,
    build: {...config.build, beforeDevCommand: 'npm run dev:tv', beforeBuildCommand: 'npm run build:tv'},
    app: {...config.app, windows: config.app.windows.map(window => ({...window, title: productName}))}
  }
}

export function editionManifest(xml, large = false, tv = false) {
  xml = xml
    .replace(/\s?<service\b(?=[^>]*android:name="app\.bilimusic\.plugins\.PluginSurfaceService")[^>]*\/>/g, '')
    .replace(/\s?<uses-permission\b[^>]*android:name="android\.permission\.RECORD_AUDIO"[^>]*\/>/g, '')
    .replace(/\s?<uses-feature\b[^>]*android:name="android\.hardware\.microphone"[^>]*\/>/g, '')
    .replace(/\s?<uses-permission\b[^>]*android:name="android\.permission\.CAMERA"[^>]*\/>/g, '')
    .replace(/\s?<uses-permission\b[^>]*android:name="android\.permission\.ACCESS_LOCAL_NETWORK"[^>]*\/>/g, '')
    .replace(/\s?<uses-feature\b[^>]*android:name="android\.hardware\.camera(?:\.autofocus)?"[^>]*\/>/g, '')
    .replace(/\s?<uses-feature\b[^>]*android:name="(?:android\.software\.leanback|android\.hardware\.touchscreen)"[^>]*\/>/g, '')
    .replace(/\s?<category\s+android:name="android\.intent\.category\.LEANBACK_LAUNCHER"\s*\/>/g, '')
    .replace(/\s?<uses-permission\b(?=[^>]*android:name="android.permission.SYSTEM_ALERT_WINDOW")(?=[^>]*tools:node="remove")[^>]*\/>/g, '')
  xml = xml.replace(/\s?<application/, '\n<uses-permission android:name="android.permission.ACCESS_LOCAL_NETWORK" />\n<application')
  xml = xml.replace(/\s?<application/, '\n<uses-permission android:name="android.permission.CAMERA" />\n<uses-feature android:name="android.hardware.camera" android:required="false" />\n<uses-feature android:name="android.hardware.camera.autofocus" android:required="false" />\n<application')
  if (!large) return xml
  if (!xml.includes('xmlns:tools=')) xml = xml.replace('<manifest ', '<manifest xmlns:tools="http://schemas.android.com/tools" ')
  xml = xml.replace(
    /\s?<application/,
    `\n<uses-feature android:name="android.software.leanback" android:required="${tv}" />\n<uses-feature android:name="android.hardware.touchscreen" android:required="false" />\n<uses-permission android:name="android.permission.SYSTEM_ALERT_WINDOW" tools:node="remove" />\n<application`
  )
  xml = xml.replace(/<application\b[^>]*>/, tag => tag.replace(/\sandroid:banner="[^"]*"/g, '').replace('<application', '<application android:banner="@drawable/tv_banner"'))
  xml = xml.replace(/<activity\b[^>]*>/g, tag => (/android:name="[^"]*MainActivity"/.test(tag) ? tag.replace(/\sandroid:screenOrientation="[^"]*"/g, '').replace('<activity', '<activity android:screenOrientation="sensorLandscape"') : tag))
  xml = xml.replace(/(<category\s+android:name="android\.intent\.category\.LAUNCHER"\s*\/>)/, '$1\n<category android:name="android.intent.category.LEANBACK_LAUNCHER" />')
  if (!xml.includes('android:name=".CarPlayerActivity"')) {
    // Keep the existing launcher component and move WebView creation behind it.
    const main = xml.match(/<activity\b[^>]*android:name="[^"]*MainActivity"[^>]*>/)?.[0]
    if (!main) throw new Error('Missing Android MainActivity')
    const player = main
      .replace(/android:name="[^"]*MainActivity"/, 'android:name=".CarPlayerActivity"')
      .replace(/\sandroid:exported="[^"]*"/, '')
      .replace(/>$/, ' android:exported="false" />')
    xml = xml.replace('</application>', `    ${player}\n    </application>`)
  }
  // Let the player receive night-mode configuration updates without recreating the WebView.
  return xml.replace(/<activity\b[^>]*android:name="\.CarPlayerActivity"[^>]*>/, tag => {
    const existing = tag.match(/android:configChanges="([^"]*)"/)
    const changes = new Set([...(existing ? existing[1].split('|') : []), 'uiMode'])
    const attribute = `android:configChanges="${[...changes].join('|')}"`
    return existing ? tag.replace(existing[0], attribute) : tag.replace('<activity', `<activity ${attribute}`)
  })
}
