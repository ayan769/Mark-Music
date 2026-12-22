import {useRef, useState} from 'react'
import type {RecommendedPlaylist} from '../../domain/bilibili'
import {trackSubtitle} from '../../domain/sourceTitle'
import type {Track} from '../../domain/track'
import {Artwork} from '../../shared/Artwork'
import {CoverFlow, CoverFlowToggle} from '../../shared/CoverFlow'
import {formatPlayCount} from '../../shared/count'
import {ChevronRight, Download, Heart, ListMusic, Pause, Play, Search} from '../../shared/icons'
import {ListSkeleton} from '../../shared/ListSkeleton'
import {PlayingMark} from '../../shared/PlayingMark'
import {formatDuration} from '../../shared/time'
import {useListReveal} from '../../shared/useListMotion'
import {offlineUnavailable} from '../player/offlinePlayback'
import './home-page.css'

type RecommendationProps = {
  readonly recommendations: RecommendedPlaylist[]
  readonly recommendationsLoading: boolean
  readonly recommendationsFailed: boolean
  readonly onOpenRecommendation: (item: RecommendedPlaylist) => void
}

type Props = RecommendationProps & {
  readonly current: Track | null
  readonly tracks: Track[]
  readonly playing: boolean
  readonly offline: NonNullable<Parameters<typeof offlineUnavailable>[1]>
  readonly onPlay: (id: string) => void
  readonly onToggle: () => void
  readonly onSearch: () => void
  readonly onFavorites: () => void
  readonly onDownloads: () => void
  readonly onLyrics: (trigger: HTMLButtonElement, restoreFocus: boolean) => void
}

export function HomePage({current, tracks, playing, offline, onPlay, onToggle, onSearch, onFavorites, onDownloads, onLyrics, ...recommendations}: Props) {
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

      <HomeRecommendations {...recommendations} current={current} playing={playing} offline={offline.offline} />
    </div>
  )
}

function HomeRecommendations({recommendations, recommendationsLoading, recommendationsFailed, onOpenRecommendation, offline, current, playing}: RecommendationProps & Pick<Props, 'current' | 'playing'> & {readonly offline: boolean}) {
  const list = useRef<HTMLDivElement>(null)
  const [coverFlow, setCoverFlow] = useState(true)
  const [coverId, setCoverId] = useState<string>()
  const hasRecommendations = recommendations.length > 0
  useListReveal(list, recommendationsLoading, hasRecommendations)
  let notice: string | undefined
  if (offline) notice = hasRecommendations ? '当前离线，显示已缓存的推荐。' : '联网后可查看推荐歌单。'
  else if (recommendationsFailed) notice = hasRecommendations ? '推荐歌单更新失败，显示上次的推荐。' : '推荐歌单暂时无法加载。'

  let content
  if (hasRecommendations) {
    content = (
      <>
        {notice && (
          <p className="home-recommendations-notice" role="status">
            {notice}
          </p>
        )}
        <div ref={list}>
          {coverFlow ? (
            <CoverFlow
              items={recommendations.map(item => ({id: item.bvid, title: item.title, coverUrl: item.coverUrl, subtitle: [item.uploaderName, formatDuration(item.durationSeconds), `${formatPlayCount(item.playCount)} 次播放`].filter(Boolean).join(' · ')}))}
              selectedId={coverId ?? current?.source.bvid}
              playingId={playing ? current?.source.bvid : undefined}
              onSelect={setCoverId}
              onActivate={bvid => {
                const item = recommendations.find(recommendation => recommendation.bvid === bvid)
                if (item) onOpenRecommendation(item)
              }}
              action={() => ({label: '打开歌单', icon: <ListMusic size={16} aria-hidden="true" />})}
              label="推荐歌单封面"
            />
          ) : (
            <ul className="home-albums">
              {recommendations.map(item => {
                const selected = current?.source.bvid === item.bvid
                const cardId = `home-playlist-${item.bvid}`
                return (
                  <li key={item.bvid} className="home-album" data-current-row={selected ? current?.id : undefined}>
                    <button type="button" className="home-album-open" onClick={() => onOpenRecommendation(item)} aria-label={`打开歌单 ${item.title}`} aria-describedby={`${cardId}-duration ${cardId}-plays`} aria-current={selected ? 'true' : undefined}>
                      <span className="home-album-image">
                        <Artwork src={item.coverUrl} variant="thumbnail" />
                        <span className="video-result-duration" id={`${cardId}-duration`}>
                          {formatDuration(item.durationSeconds)}
                        </span>
                        {selected && playing && <PlayingMark />}
                      </span>
                      <strong title={item.title}>{item.title}</strong>
                      {item.uploaderName && <small title={item.uploaderName}>{item.uploaderName}</small>}
                      <small id={`${cardId}-plays`}>{formatPlayCount(item.playCount)} 次播放</small>
                    </button>
                  </li>
                )
              })}
            </ul>
          )}
        </div>
      </>
    )
  } else if (recommendationsLoading) {
    content = <ListSkeleton label="正在读取推荐歌单" />
  } else {
    content = (
      <p className="home-recommendations-empty" role="status">
        <ListMusic size={18} aria-hidden="true" /> {notice ?? '今天暂无推荐歌单。'}
      </p>
    )
  }

  return (
    <section className="home-recommendations" aria-labelledby="home-recommendations-title">
      <div className="cover-flow-heading">
        <h2 id="home-recommendations-title">推荐歌单</h2>
        {hasRecommendations && <CoverFlowToggle enabled={coverFlow} onToggle={() => setCoverFlow(value => !value)} />}
      </div>
      {content}
    </section>
  )
}
