import {TextSizeSettings} from './TextSizeSettings'
import {LocalDataSettings} from './LocalDataSettings'
import {AutoMatchLinkedSetting} from './AutoMatchLinkedSetting'
import {LoudnessSettings} from './LoudnessSettings'
import {SystemTitleLyricsSettings} from './SystemTitleLyricsSettings'
import {WindowCloseSettings} from './WindowCloseSettings'
import {ShortcutSettings} from './ShortcutSettings'
import {FloatingLyricsSettings} from './FloatingLyricsSettings'
import {DiagnosticsSettings} from './DiagnosticsSettings'
import {AboutVersion} from './AboutVersion'
import {PlaybackCacheSettings} from './PlaybackCacheSettings'
import {ResumeSettings} from './ResumeSettings'
import {isMobile, isIOS, isOHOS, isAndroid} from '../../services/platform'
import {AndroidDownloadDestinationField} from '../downloads/AndroidDownloadDestination'
import {Download, FolderOpen, HardDrive, LoaderCircle, Moon, Sun} from '../../shared/icons'
import {SettingsDisclosure} from './SettingsDisclosure'
import {systemThemeSupported, useThemeStore} from '../../services/theme'
import {ThemeSystemIcon} from '../../shared/ThemeSystemIcon'
import {useEffect, useState} from 'react'
import {commandErrorMessage, inDesktopShell} from '../../services/desktopApi'
import {chooseDownloadDirectory, getDownloadDirectory} from '../../services/settings'

export function SettingsView({embedded = false}: {readonly embedded?: boolean}) {
  const themePreference = useThemeStore(state => state.preference),
    setTheme = useThemeStore(state => state.setTheme),
    followsSystem = systemThemeSupported()
  const desktopDownloadDirectory = !isMobile && inDesktopShell
  const [downloadDirectory, setDownloadDirectory] = useState('')
  const [loading, setLoading] = useState(true),
    [error, setError] = useState('')
  useEffect(() => {
    if (!desktopDownloadDirectory) return
    void getDownloadDirectory()
      .then(setDownloadDirectory)
      .catch(cause => setError(commandErrorMessage(cause)))
      .finally(() => setLoading(false))
  }, [desktopDownloadDirectory])
  const chooseDirectory = async () => {
    setError('')
    try {
      const selected = await chooseDownloadDirectory()
      if (selected) setDownloadDirectory(selected)
    } catch (cause) {
      setError(commandErrorMessage(cause))
    }
  }
  return (
    <section className="settings-view settings-organized">
      {!embedded && (
        <header>
          <h2>设置</h2>
          <p>让音乐按你的习惯播放。</p>
        </header>
      )}
      <section className="settings-group" aria-labelledby="settings-appearance">
        <h3 id="settings-appearance">外观</h3>
        <div className="settings-group-body">
          <div className="settings-card">
            <div className="settings-icon">
              <Sun />
            </div>
            <div>
              <strong>主题</strong>
              <small>选择你喜欢的明暗</small>
            </div>
            <div className="theme-options" role="group" aria-label="主题外观">
              <button type="button" className={themePreference === 'dark' ? 'selected' : ''} aria-pressed={themePreference === 'dark'} onClick={() => setTheme('dark')}>
                <Moon size={14} />
                <span>深色</span>
              </button>
              <button type="button" className={themePreference === 'light' ? 'selected' : ''} aria-pressed={themePreference === 'light'} onClick={() => setTheme('light')}>
                <Sun size={14} />
                <span>浅色</span>
              </button>
              {followsSystem && (
                <button type="button" className={themePreference === 'system' ? 'selected' : ''} aria-pressed={themePreference === 'system'} onClick={() => setTheme('system')}>
                  <ThemeSystemIcon size={14} />
                  <span>跟随系统</span>
                </button>
              )}
            </div>
          </div>
          <TextSizeSettings />
        </div>
      </section>
      <section className="settings-group" aria-labelledby="settings-playback">
        <h3 id="settings-playback">播放与歌词</h3>
        <div className="settings-group-body">
          <WindowCloseSettings />
          <ResumeSettings />
          <LoudnessSettings />
          {isMobile && !isIOS && <SystemTitleLyricsSettings />}
          {!isIOS && !isOHOS && <FloatingLyricsSettings />}
          {!isMobile && <ShortcutSettings />}
        </div>
      </section>
      <section className="settings-group" aria-labelledby="settings-library">
        <h3 id="settings-library">音乐资料</h3>
        <div className="settings-group-body">
          <LocalDataSettings />
          <AutoMatchLinkedSetting />
          <SettingsDisclosure icon={<HardDrive />} title="播放缓存" description="管理缓存容量，清理已听片段">
            <PlaybackCacheSettings embedded />
          </SettingsDisclosure>
          {isAndroid ? (
            <SettingsDisclosure icon={<Download />} title="下载目录" description="管理下载音乐的保存文件夹">
              <AndroidDownloadDestinationField />
            </SettingsDisclosure>
          ) : (
            desktopDownloadDirectory && (
              <div className="settings-card">
                <div className="settings-icon">
                  <Download />
                </div>
                <div>
                  <strong>下载目录</strong>
                  <small>{loading ? '正在读取…' : downloadDirectory || '下载时选择保存位置'}</small>
                </div>
                <button className="ui-btn ui-btn-secondary" type="button" onClick={() => void chooseDirectory()} disabled={loading}>
                  {loading ? <LoaderCircle className="spin" /> : <FolderOpen />}
                  更改
                </button>
              </div>
            )
          )}
          {error && (
            <p className="settings-error" role="alert">
              {error}
            </p>
          )}
        </div>
      </section>
      <section className="settings-group" aria-labelledby="settings-about">
        <h3 id="settings-about">关于 Mark Music</h3>
        <div className="settings-group-body">
          <AboutVersion />
          <DiagnosticsSettings />
        </div>
      </section>
    </section>
  )
}
