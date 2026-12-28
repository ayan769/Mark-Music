import type {ComponentProps} from 'react'
import {Artwork} from '../../shared/Artwork'
import {useSeasonCover} from '../../shared/useSeasonCover'
import {LibraryEntry} from './LibraryEntry'

/** Shared cover sizing for playlists, bookmarked collections and their folders. */
export function LibraryArtworkEntry({
  coverUrl,
  seasonReference,
  artwork,
  gallery = false,
  ...entry
}: Omit<ComponentProps<typeof LibraryEntry>, 'cover'> & {
  coverUrl?: string
  seasonReference?: string
  artwork?: Omit<ComponentProps<typeof Artwork>, 'src' | 'onAspectRatio' | 'adaptAspect'>
  gallery?: boolean
}) {
  const {ref, cover} = useSeasonCover(seasonReference, coverUrl)
  const asGallery = gallery && !entry.sidebar
  return (
    <LibraryEntry {...entry} className={[entry.className, asGallery ? 'library-gallery-item' : ''].filter(Boolean).join(' ')} cover={<Artwork {...artwork} elementRef={ref ?? artwork?.elementRef} src={cover} />} />
  )
}
