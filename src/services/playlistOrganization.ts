import {invoke} from '@tauri-apps/api/core'
import type {CatalogCandidate, MetadataPatch, StoredTrack} from '../domain/library'
import {playlistSongInput} from '../domain/playlistSongInput'
import type {Track} from '../domain/track'
import {decodeSongText, primarySongTitle, songQueries, songTextIdentity, songTitleIdentity, type SongQueryInput} from '../domain/songIdentity'
import {accountEpoch} from './accountScope'
import {fromStoredTrack, listPlaylistTracks, searchMetadataCatalog} from './desktopApi'

export type PlaylistOrganizationProgress = {done: number; total: number; matched: number; kept: number; unmatched: number; failed: number}

export function choosePlaylistMetadata(input: SongQueryInput, candidates: CatalogCandidate[], album?: string): MetadataPatch | undefined {
  if (!input.title) return
  const queries = songQueries(input).map(query => ({title: songTitleIdentity(primarySongTitle(query.title)), artist: songTextIdentity(query.artist)}))
  const exact = candidates.map(candidate => ({candidate, title: songTitleIdentity(primarySongTitle(candidate.trackName)), artist: songTextIdentity(candidate.artistName)})).filter(item => item.artist && queries.some(query => query.title === item.title && (!query.artist || query.artist === item.artist)))
  if (new Set(exact.map(item => `${item.title}:${item.artist}`)).size !== 1) return
  const withAlbum = exact.map(item => item.candidate).filter(candidate => candidate.collectionName?.trim())
  const albumIdentity = songTextIdentity(album || '')
  const best = withAlbum.find(candidate => albumIdentity && songTextIdentity(candidate.collectionName!) === albumIdentity) ?? withAlbum[0]
  if (best) return {title: decodeSongText(best.trackName).trim(), artist: decodeSongText(best.artistName).trim(), album: decodeSongText(best.collectionName!).trim()}
}

async function organizeTrack(playlistId: string, track: Track, expectedAccountSession: string, check: () => void): Promise<Track | 'kept' | 'unmatched'> {
  if (track.titleOverridden) return 'kept'
  const input = playlistSongInput(track)
  if (!input.title) return 'unmatched'
  const candidates = await searchMetadataCatalog(input.title, input.artist || '', 'auto', input.source)
  check()
  const patch = choosePlaylistMetadata(input, candidates, track.album)
  if (!patch) return 'unmatched'
  if (track.title === patch.title && track.artist === patch.artist && track.album === patch.album) return 'kept'
  const saved = await invoke<StoredTrack | null>('playlist_organize_track_metadata', {playlistId, trackId: track.id, expectedAccountSession, patch})
  return saved ? fromStoredTrack(saved) : 'kept'
}

export async function organizePlaylistMetadata(playlistId: string, signal: AbortSignal, onProgress: (state: PlaylistOrganizationProgress) => void, onSaved: (track: Track) => void) {
  const epoch = accountEpoch()
  const check = () => {
    if (signal.aborted || epoch !== accountEpoch()) throw new DOMException('已停止整理', 'AbortError')
  }
  check()
  const expectedAccountSession = await invoke<string>('account_session')
  check()
  const allTracks = await listPlaylistTracks(playlistId)
  check()
  const tracks = [...new Map(allTracks.map(track => [track.id, track])).values()]
  const result: PlaylistOrganizationProgress = {done: 0, total: tracks.length, matched: 0, kept: 0, unmatched: 0, failed: 0}
  onProgress({...result})
  let changed = false
  try {
    for (const track of tracks) {
      check()
      try {
        const outcome = await organizeTrack(playlistId, track, expectedAccountSession, check)
        if (typeof outcome === 'string') result[outcome]++
        else {
          changed = true
          result.matched++
          if (epoch === accountEpoch()) onSaved(outcome)
        }
      } catch (error) {
        check()
        if (typeof error === 'object' && error && 'message' in error && error.message === 'ACCOUNT_SESSION_EXPIRED') throw error
        result.failed++
      } finally {
        result.done++
        if (epoch === accountEpoch()) onProgress({...result})
      }
    }
  } finally {
    if (changed && epoch === accountEpoch()) window.dispatchEvent(new Event('bilimusic-data-changed'))
  }
}
