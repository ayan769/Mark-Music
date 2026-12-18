import {Info} from '../../shared/icons'
import {currentDisplayVersion} from '../../shared/version'
import {SettingsDisclosure} from './SettingsDisclosure'

export function AboutVersion() {
  return (
    <SettingsDisclosure icon={<Info aria-hidden="true" />} title="版本信息" className="about-version" summaryFocus="settings-about-version">
      <p lang="en">
        <strong>Designed for you by Jing</strong>
      </p>
      <p>当前版本：{currentDisplayVersion}</p>
    </SettingsDisclosure>
  )
}
