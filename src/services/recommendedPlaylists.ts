import {useEffect, useState} from 'react'
import {useQuery} from '@tanstack/react-query'
import {invoke, isTauri} from '@tauri-apps/api/core'
import type {RecommendedPlaylist} from '../domain/bilibili'
import {retryOnceUnlessBiliPaused} from './biliRequestStatus'

type Feed = {day: string; items: RecommendedPlaylist[]}
const storageKey = 'recommended-playlists-v2'

export function recommendationDay(date = new Date()) {
  return [date.getFullYear(), date.getMonth() + 1, date.getDate()].map(value => String(value).padStart(2, '0')).join('-')
}

function isRecommendedPlaylist(value: unknown): value is RecommendedPlaylist {
  if (!value || typeof value !== 'object') return false
  const item = value as Record<string, unknown>
  return typeof item.bvid === 'string' && typeof item.title === 'string' && typeof item.uploaderName === 'string' && typeof item.coverUrl === 'string' && typeof item.durationSeconds === 'number' && Number.isSafeInteger(item.durationSeconds) && typeof item.playCount === 'number' && Number.isSafeInteger(item.playCount)
}

function readFeed(): Feed | undefined {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(storageKey) ?? 'null')
    if (!saved || typeof saved !== 'object') return
    const {day, items} = saved as Record<string, unknown>
    if (typeof day === 'string' && Array.isArray(items) && items.every(isRecommendedPlaylist)) return {day, items}
  } catch {
    // A blocked storage area or an incomplete entry should not stop the feed.
  }
}

export async function dailyRecommendedPlaylists(day: string) {
  const saved = readFeed()
  if (saved?.day === day) return saved.items
  const items = await invoke<RecommendedPlaylist[]>('bili_recommended_playlists')
  // A refresh that finishes after midnight must not replace the new day's feed.
  if (day === recommendationDay()) {
    try {
      localStorage.setItem(storageKey, JSON.stringify({day, items}))
    } catch {
      // The current session can still use the result from the query cache.
    }
  }
  return items
}

export function useRecommendedPlaylists(active: boolean, offline: boolean) {
  const [, updateDay] = useState(recommendationDay)
  const day = recommendationDay()
  useEffect(() => {
    if (!active) return
    let timer: ReturnType<typeof setTimeout> | undefined
    const schedule = () => {
      clearTimeout(timer)
      const now = new Date()
      updateDay(recommendationDay(now))
      const midnight = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1)
      timer = setTimeout(schedule, midnight.getTime() - now.getTime())
    }
    schedule()
    window.addEventListener('focus', schedule)
    document.addEventListener('visibilitychange', schedule)
    return () => {
      clearTimeout(timer)
      window.removeEventListener('focus', schedule)
      document.removeEventListener('visibilitychange', schedule)
    }
  }, [active])

  const saved = readFeed()
  const query = useQuery({
    queryKey: ['recommended-playlists', day],
    queryFn: () => dailyRecommendedPlaylists(day),
    initialData: saved?.day === day ? saved.items : undefined,
    enabled: active && !offline && isTauri(),
    staleTime: Infinity,
    refetchOnWindowFocus: true,
    retry: retryOnceUnlessBiliPaused
  })
  return {...query, data: query.data ?? saved?.items}
}
