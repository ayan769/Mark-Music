import {useEffect, useRef, type KeyboardEvent, type PointerEvent, type ReactNode} from 'react'
import {Artwork} from './Artwork'
import {ChevronLeft, ChevronRight, Layers} from './icons'
import {swipeAxis, trackSwipeDirection} from './gestureRelease'
import {PlayingMark} from './PlayingMark'
import './cover-flow.css'

export type CoverFlowItem = {id: string; title: string; coverUrl?: string; subtitle?: string; unavailable?: boolean}
type CoverAction = {label: string; icon?: ReactNode; disabled?: boolean; playbackToggle?: boolean}

export function CoverFlowToggle({enabled, disabled, onToggle}: {readonly enabled: boolean; readonly disabled?: boolean; readonly onToggle: () => void}) {
  return (
    <button type="button" className="ui-btn ui-btn-ghost cover-flow-toggle" aria-pressed={enabled} onClick={onToggle} disabled={disabled}>
      <Layers size={16} aria-hidden="true" />
      Cover Flow
    </button>
  )
}

export function CoverFlow({
  items,
  selectedId,
  playingId,
  onSelect,
  onActivate,
  action,
  label
}: {
  readonly items: readonly CoverFlowItem[]
  readonly selectedId?: string
  readonly playingId?: string
  readonly onSelect: (id: string) => void
  readonly onActivate: (id: string) => void
  readonly action: (item: CoverFlowItem) => CoverAction
  readonly label: string
}) {
  const stage = useRef<HTMLDivElement>(null)
  const currentCard = useRef<HTMLButtonElement>(null)
  const wheelAt = useRef(0)
  const suppressClickUntil = useRef(0)
  const pointer = useRef<{id: number; x: number; y: number; at: number; dragging: boolean} | undefined>(undefined)
  const selected = Math.max(
    0,
    items.findIndex(item => item.id === selectedId)
  )
  const item = items[selected]
  const move = (index: number) => {
    const target = items[index]
    if (target && index !== selected) onSelect(target.id)
  }

  useEffect(() => {
    const element = stage.current
    if (!element) return
    const wheel = (event: WheelEvent) => {
      const horizontal = Math.abs(event.deltaX) > Math.abs(event.deltaY)
      if (event.ctrlKey || (!horizontal && !event.shiftKey && !element.contains(document.activeElement))) return
      const direction = Math.sign(horizontal ? event.deltaX : event.deltaY)
      const next = items[selected + direction]
      if (!direction || !next || !event.cancelable) return
      event.preventDefault()
      if (event.timeStamp - wheelAt.current < 200) return
      wheelAt.current = event.timeStamp
      onSelect(next.id)
    }
    element.addEventListener('wheel', wheel, {passive: false})
    return () => element.removeEventListener('wheel', wheel)
  }, [items, onSelect, selected])

  const onKeyDown = (event: KeyboardEvent<HTMLButtonElement>) => {
    let next: number
    switch (event.key) {
      case 'ArrowLeft':
        next = selected - 1
        break
      case 'ArrowRight':
        next = selected + 1
        break
      case 'Home':
        next = 0
        break
      case 'End':
        next = items.length - 1
        break
      default:
        return
    }
    event.preventDefault()
    move(next)
    requestAnimationFrame(() => currentCard.current?.focus({preventScroll: true}))
  }

  const startDrag = (event: PointerEvent<HTMLDivElement>) => {
    if (event.isPrimary && event.button === 0) pointer.current = {id: event.pointerId, x: event.clientX, y: event.clientY, at: event.timeStamp, dragging: false}
  }
  const drag = (event: PointerEvent<HTMLDivElement>) => {
    const start = pointer.current
    if (!start || start.id !== event.pointerId) return
    const dx = event.clientX - start.x
    if (!start.dragging) {
      const axis = swipeAxis(dx, event.clientY - start.y)
      if (axis === 'vertical') pointer.current = undefined
      if (axis !== 'horizontal') return
      start.dragging = true
      event.currentTarget.setPointerCapture?.(event.pointerId)
      event.currentTarget.dataset.dragging = ''
    }
    const offset = items[selected - Math.sign(dx)] ? dx * 0.72 : dx * 0.22
    event.currentTarget.style.setProperty('--cover-flow-drag', `${Math.max(-180, Math.min(180, offset))}px`)
  }
  const finishDrag = (event: PointerEvent<HTMLDivElement>) => {
    const start = pointer.current
    if (!start || start.id !== event.pointerId) return
    pointer.current = undefined
    if (!start.dragging) return
    delete event.currentTarget.dataset.dragging
    event.currentTarget.style.removeProperty('--cover-flow-drag')
    suppressClickUntil.current = performance.now() + 120
    if (event.type === 'pointerup') move(selected - trackSwipeDirection(event.clientX - start.x, event.timeStamp - start.at))
  }

  if (!item) return null
  const activeAction = action(item)
  const activate = () => {
    if (!activeAction.disabled) onActivate(item.id)
  }
  const first = Math.max(0, selected - 3)
  return (
    <div className="cover-flow" role="group" aria-label={label}>
      <div
        className="cover-flow-stage"
        data-cover-flow
        ref={stage}
        onPointerDown={startDrag}
        onPointerMove={drag}
        onPointerUp={finishDrag}
        onPointerCancel={finishDrag}
        onLostPointerCapture={event => {
          if (event.target === event.currentTarget) finishDrag(event)
        }}
        onPointerLeave={event => {
          if (!pointer.current?.dragging) finishDrag(event)
        }}
      >
        {items.slice(first, selected + 4).map((cover, offset) => {
          const index = first + offset
          const side = Math.sign(index - selected)
          const distance = Math.abs(index - selected)
          const x = side * (68 + (distance - 1) * 40)
          const z = distance ? -116 - distance * 16 : 0
          return (
            <button
              key={cover.id}
              type="button"
              className="cover-flow-card"
              aria-label={side || activeAction.disabled ? cover.title : `${activeAction.label} ${cover.title}`}
              aria-current={side === 0 ? 'true' : undefined}
              tabIndex={side === 0 ? 0 : -1}
              ref={side === 0 ? currentCard : undefined}
              onKeyDown={onKeyDown}
              onClick={() => {
                if (performance.now() < suppressClickUntil.current) return
                if (side) move(index)
                else activate()
              }}
              style={{
                zIndex: 4 - distance,
                opacity: 1 - distance * 0.15,
                transform: `translateX(${x - 50}%) translateX(var(--cover-flow-drag, 0px)) translateZ(${z}px) rotateY(${side * -54}deg)`
              }}
            >
              <Artwork src={cover.coverUrl} variant={side ? 'thumbnail' : 'progressive'} />
              {cover.id === playingId && <PlayingMark />}
            </button>
          )
        })}
      </div>
      <div className="cover-flow-caption">
        <button type="button" className="ui-btn ui-btn-ghost cover-flow-step" aria-label="上一张封面" onClick={() => move(selected - 1)} disabled={selected === 0}>
          <ChevronLeft size={18} aria-hidden="true" />
        </button>
        <div className="cover-flow-copy" aria-live="polite">
          <strong title={item.title}>{item.title}</strong>
          {item.subtitle && <small title={item.subtitle}>{item.subtitle}</small>}
        </div>
        <button type="button" className="ui-btn ui-btn-ghost cover-flow-step" aria-label="下一张封面" onClick={() => move(selected + 1)} disabled={selected === items.length - 1}>
          <ChevronRight size={18} aria-hidden="true" />
        </button>
      </div>
      <button type="button" className="ui-btn ui-btn-primary cover-flow-action" disabled={activeAction.disabled} data-playback-toggle={activeAction.playbackToggle || undefined} onClick={activate}>
        {activeAction.icon}
        {activeAction.label}
      </button>
    </div>
  )
}
