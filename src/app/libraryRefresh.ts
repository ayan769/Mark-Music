import type {QueryClient} from '@tanstack/react-query'
import type {Track} from '../domain/track'
import {accountEpoch} from '../services/accountScope'
import {inDesktopShell, fromStoredTrack, getLibraryTrack, commandErrorMessage} from '../services/desktopApi'
import {hydrateSources} from '../services/sourceHydration'
import {usePlayerStore} from '../features/player/playerStore'

export async function refreshLocalLibrary(client: QueryClient) {
  const epoch = accountEpoch()
  window.dispatchEvent(new Event('bilimusic-library-reloaded'))
  await Promise.all(['library', 'playlists', 'home-recent', 'collections', 'collection-progress', 'linked-bili-folder', 'list-preferences'].map(key => client.invalidateQueries({queryKey: [key]})))
  if (epoch !== accountEpoch()) return
  const current = usePlayerStore.getState().current
  if (current) {
    const stored = await getLibraryTrack(current.id)
    const player = usePlayerStore.getState()
    if (stored && epoch === accountEpoch() && player.current === current) player.updateTrack(fromStoredTrack(stored))
  }
}
export function installLibraryRefresh(client: QueryClient) {
  let refreshing = false
  const refresh = async () => {
    if (refreshing) return
    refreshing = true
    const epoch = accountEpoch()
    const publish = (detail: string) => window.dispatchEvent(new CustomEvent('bilimusic-library-refresh-status', {detail}))
    try {
      publish('正在刷新…')
      await client.invalidateQueries({refetchType: 'active'})
      if (epoch === accountEpoch()) publish('已刷新')
    } catch (error) {
      if (epoch === accountEpoch()) publish(commandErrorMessage(error))
    } finally {
      refreshing = false
    }
  }
  const onRefresh = () => void refresh()
  window.addEventListener('bilimusic-refresh-requested', onRefresh)
  return () => window.removeEventListener('bilimusic-refresh-requested', onRefresh)
}

export async function hydrateVisibleTracks(tracks: Track[] | undefined, client: QueryClient) {
  if (!inDesktopShell || !tracks?.length) return
  const ids = tracks
    .filter(t => t.source.provider === 'bilibili' && !t.durationSeconds)
    .slice(0, 10)
    .map(t => t.id)
  if (!ids.length) return
  const epoch = accountEpoch()
  const changed = await hydrateSources(epoch, {trackIds: ids})
  if (changed && epoch === accountEpoch()) await refreshLocalLibrary(client)
}
