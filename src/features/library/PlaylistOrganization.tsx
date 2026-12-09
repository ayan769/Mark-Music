import {useEffect, useRef, useState} from 'react'
import {useQueryClient} from '@tanstack/react-query'
import {accountEpoch} from '../../services/accountScope'
import {accountQueryKey} from '../../services/queryKeys'
import {organizePlaylistMetadata, type PlaylistOrganizationProgress} from '../../services/playlistOrganization'
import {commandErrorMessage} from '../../services/userErrors'
import {LoaderCircle} from '../../shared/icons'
import {usePlayerStore} from '../player/playerStore'

export function usePlaylistOrganization(playlistId?: string) {
  const client = useQueryClient()
  const active = useRef<AbortController | null>(null)
  const [busy, setBusy] = useState(false)
  const [progress, setProgress] = useState<PlaylistOrganizationProgress>()
  const [notice, setNotice] = useState('')
  useEffect(() => {
    const reset = () => {
      active.current?.abort()
      active.current = null
      setBusy(false)
      setProgress(undefined)
      setNotice('')
    }
    reset()
    window.addEventListener('bilimusic-account-changing', reset)
    return () => {
      active.current?.abort()
      active.current = null
      window.removeEventListener('bilimusic-account-changing', reset)
    }
  }, [playlistId])

  const start = async () => {
    if (!playlistId || active.current) return
    const epoch = accountEpoch()
    const controller = new AbortController()
    active.current = controller
    setBusy(true)
    setProgress(undefined)
    setNotice('')
    try {
      await organizePlaylistMetadata(
        playlistId,
        controller.signal,
        state => {
          if (active.current === controller) setProgress(state)
        },
        track => usePlayerStore.getState().updateTrack(track)
      )
    } catch (error) {
      if (active.current === controller && epoch === accountEpoch()) setNotice(controller.signal.aborted ? '已停止整理' : commandErrorMessage(error))
    } finally {
      if (epoch === accountEpoch()) {
        void client.invalidateQueries({queryKey: accountQueryKey('library')})
        void client.invalidateQueries({queryKey: accountQueryKey('playlists')})
        void client.invalidateQueries({queryKey: accountQueryKey('home-recent')})
      }
      if (active.current === controller && epoch === accountEpoch()) {
        active.current = null
        setBusy(false)
      }
    }
  }
  const summary = [progress && `已整理 ${progress.matched} 首`, progress?.kept ? `保留原资料 ${progress.kept} 首` : '', progress?.unmatched ? `未找到完整资料 ${progress.unmatched} 首` : '', progress?.failed ? `失败 ${progress.failed} 首` : '']
  const runningMessage = progress ? `正在整理 ${progress.done}/${progress.total}` : '正在读取歌单…'
  const message = busy ? runningMessage : [notice, ...summary].filter(Boolean).join(' · ')
  return {busy, message, start, stop: () => active.current?.abort()}
}

export function PlaylistOrganizationStatus({organization}: {readonly organization: ReturnType<typeof usePlaylistOrganization>}) {
  if (!organization.message) return null
  return (
    <div className="batch-match-control">
      <span className="batch-match-progress" role="status">
        {organization.busy && <LoaderCircle size={14} className="spin" aria-hidden="true" />}
        {organization.message}
      </span>
      {organization.busy && (
        <button type="button" className="ui-btn ui-btn-ghost" data-focus="stop-playlist-organization" onClick={organization.stop}>
          停止整理
        </button>
      )}
    </div>
  )
}
