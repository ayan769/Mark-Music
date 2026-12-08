import {trackSubtitle} from '../../domain/sourceTitle'
import type {Track} from '../../domain/track'
import {Artwork} from '../../shared/Artwork'
import {ChevronRight, Download, Heart, Music2, Pause, Play, Search} from '../../shared/icons'
import {ListSkeleton} from '../../shared/ListSkeleton'
import {PlayingMark} from '../../shared/PlayingMark'
import {TrackMenuButton} from '../library/TrackMenuButton'
import {showTrackMenu} from '../library/trackActionStore'
import {offlineUnavailable} from '../player/offlinePlayback'
import './home-page.css'

type Props = {
  readonly current: Track | null
  readonly tracks: Track[]
  readonly loading: boolean
  readonly playing: boolean
  readonly offline: Parameters<typeof offlineUnavailable>[1]
  readonly onPlay: (id: string) => void
  readonly onToggle: () => void
  readonly onSearch: () => void
  readonly onHistory: () => void
  readonly onFavorites: () => void
  readonly onDownloads: () => void
  readonly onLyrics: (trigger: HTMLButtonElement, restoreFocus: boolean) => void
}

export function HomePage({current, tracks, loading, playing, offline, onPlay, onToggle, onSearch, onHistory, onFavorites, onDownloads, onLyrics}: Props) {
  const featured = current ?? tracks.at(0)
  const artwork = featured && <Artwork src={featured.coverUrl} className="home-feature-artwork" variant="progressive" />
  const title = featured?.displayTitle || featured?.title
  const active = Boolean(current && playing)

  return (
    <div className="music-home">
      <h1 className="music-page-title">主页</h1>
      <section className="home-feature" aria-labelledby="home-feature-title" data-feature-track={featured ? '' : undefined}>
        {featured?.coverUrl ? <Artwork src={featured.coverUrl} className="home-feature-ambient" variant="thumbnail" fallback={null} /> : <span className="home-feature-ambient home-feature-illustration" aria-hidden="true" />}
        <div className="home-feature-copy">
          {featured && <p className="home-feature-status">{active ? '正在播放' : '继续播放'}</p>}
          <h2 id="home-feature-title">{title || '找到下一首喜欢的歌'}</h2>
          <p className="home-feature-description">{featured ? [trackSubtitle(featured), featured.album].filter(Boolean).join(' · ') : '搜索 B 站歌曲、歌手或视频。'}</p>
          <button
            type="button"
            className="ui-btn ui-btn-primary home-feature-action"
            disabled={!current && Boolean(featured && offlineUnavailable(featured, offline))}
            data-playback-toggle={current ? true : undefined}
            onClick={() => {
              if (current) onToggle()
              else if (featured) onPlay(featured.id)
              else onSearch()
            }}
          >
            {active ? <Pause size={17} fill="currentColor" /> : featured ? <Play size={17} fill="currentColor" /> : <Search size={17} />}
            {active ? '暂停' : featured ? '播放' : '搜索音乐'}
          </button>
        </div>
        {current ? (
          <button type="button" className="home-feature-cover" aria-label="打开当前歌曲歌词" onClick={event => onLyrics(event.currentTarget, event.detail === 0)}>
            {artwork}
          </button>
        ) : (
          artwork && <div className="home-feature-cover">{artwork}</div>
        )}
      </section>

      <div className="home-shortcuts">
        <button type="button" className="ui-btn ui-btn-ghost" onClick={onFavorites}>
          <Heart size={17} aria-hidden="true" />
          <span>我喜欢</span>
          <ChevronRight size={15} aria-hidden="true" />
        </button>
        <button type="button" className="ui-btn ui-btn-ghost" onClick={onDownloads}>
          <Download size={17} aria-hidden="true" />
          <span>下载</span>
          <ChevronRight size={15} aria-hidden="true" />
        </button>
      </div>

      <section className="home-recent" aria-labelledby="home-recent-title">
        <header>
          <h2 id="home-recent-title">最近播放</h2>
          {tracks.length > 0 && (
            <button type="button" className="ui-btn ui-btn-ghost" onClick={onHistory}>
              查看全部 <ChevronRight size={16} aria-hidden="true" />
            </button>
          )}
        </header>
        {loading ? (
          <ListSkeleton label="正在读取最近播放" />
        ) : tracks.length ? (
          <ul className="home-albums">
            {tracks.slice(0, 5).map(track => {
              const trackTitle = track.displayTitle || track.title
              const selected = current?.id === track.id
              const unavailable = offlineUnavailable(track, offline)
              return (
                <li key={track.id} className="home-album" data-current-row={selected ? track.id : undefined} data-offline-unavailable={unavailable || undefined} onContextMenu={event => showTrackMenu(event, track, undefined, tracks)}>
                  <button type="button" className="home-album-play" disabled={unavailable} onClick={() => onPlay(track.id)} aria-label={`播放 ${trackTitle}`} aria-current={selected ? 'true' : undefined}>
                    <span className="home-album-image">
                      <Artwork src={track.coverUrl} variant="thumbnail" />
                      {selected && playing ? (
                        <PlayingMark />
                      ) : (
                        <span className="home-album-play-glyph">
                          <Play size={18} fill="currentColor" />
                        </span>
                      )}
                    </span>
                    <strong title={trackTitle}>{trackTitle}</strong>
                    <small>{trackSubtitle(track) || '未知歌手'}</small>
                  </button>
                  <div className="home-album-actions">
                    <TrackMenuButton track={track} tracks={tracks} label={`更多操作，${trackTitle}`} />
                  </div>
                </li>
              )
            })}
          </ul>
        ) : (
          <p className="home-recent-empty">
            <Music2 size={18} aria-hidden="true" /> 播放过的歌曲会显示在这里。
          </p>
        )}
      </section>
    </div>
  )
}
