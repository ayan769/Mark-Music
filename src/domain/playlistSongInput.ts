import {decodeSongText, songEditions, songQueries, songTitleIdentity, type SongQueryInput} from './songIdentity'
import type {Track} from './track'

const videoLabel = /^(?:[248]K|(?:1080|2160)P|高清|画质修复|Hi-?Res|无损|高音质|官方MV)/iu
const videoSuffixes = new Set(['mv', '官方mv', 'hires', 'hi-res', '无损', '高音质', '高清', '画质修复', '画质修复版', '简体', '简体字幕', '繁体', '繁体字幕'])
const videoResolution = /^(?:[248]K|1080P|2160P)(?:画质)?(?:修复|修复版)?$/iu
const albumPromotion = /\s新[专專][辑輯]\s*《[^《》]+》\s*(?:即[将將]|[现現]已)(?:[发發]行|上[线線])[!！。]?$/u

function cleanVideoTitle(caption: string) {
  const tokens = decodeSongText(caption)
    .trimEnd()
    .replace(albumPromotion, '')
    .replace(/【([^【】]*)】|\[([^[\]]*)\]/gu, (label: string, chinese?: string, square?: string) => {
      const text = (chinese ?? square ?? '').trim()
      return videoLabel.test(text) && !songEditions(text).size ? ' ' : label
    })
    .replace(/(\p{Script=Han})(?:官方)?MV(?=\s|$)/giu, '$1 MV')
    .trim()
    .split(/\s+/)
  while (tokens.length > 1) {
    const suffix = tokens.at(-1)!
    if (!videoSuffixes.has(suffix.toLowerCase()) && !videoResolution.test(suffix)) break
    tokens.pop()
  }
  const title = tokens.join(' ')
  return /歌单|歌曲合集|音乐合集|歌曲串烧|歌曲合辑/u.test(title) ? '' : title
}

export function playlistSongInput(track: Track): SongQueryInput {
  const input = {title: cleanVideoTitle(track.title), artist: track.artist, source: track.source}
  const context = track.sourceTitleContext
  if (!input.title || context?.partCount !== 1) return input

  const [query, alternate] = songQueries(input)
  if (alternate || query.artist) return input
  // A single-part collection can hide the singer from its display title.
  // Use the caption only when it explicitly names an artist for the same song and edition.
  const caption = {...input, title: cleanVideoTitle(context.videoTitle)}
  if (!caption.title || caption.title === input.title) return input
  const [sourceQuery, sourceAlternate] = songQueries(caption)
  return !sourceAlternate && sourceQuery.artist && songTitleIdentity(sourceQuery.title) === songTitleIdentity(query.title) ? caption : input
}
