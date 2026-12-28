import {useLayoutEffect, useRef, useState, type CSSProperties} from 'react'

export function fitArtwork(width: number, height: number, compact: boolean) {
  if (width <= 0 || height <= 0) return undefined
  const side = compact ? Math.min(width, height) : Math.min(width * 0.88, height * 0.86, 320)
  return {width: side, height: side}
}

// The same media stage fits a square cover at every viewport size.
export function useArtworkFit(enabled: boolean, compact: boolean) {
  const stage = useRef<HTMLDivElement>(null)
  const [size, setSize] = useState({width: 0, height: 0})
  useLayoutEffect(() => {
    const element = stage.current
    if (!element) return
    const update = (width: number, height: number) => {
      setSize(previous => (Math.abs(previous.width - width) < 0.5 && Math.abs(previous.height - height) < 0.5 ? previous : {width, height}))
    }
    const style = getComputedStyle(element)
    update(element.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight), element.clientHeight - parseFloat(style.paddingTop) - parseFloat(style.paddingBottom))
    const observer = new ResizeObserver(([{contentRect}]) => update(contentRect.width, contentRect.height))
    observer.observe(element)
    return () => observer.disconnect()
  }, [enabled])
  const fit = enabled ? fitArtwork(size.width, size.height, compact) : undefined
  return {stage, style: fit ? ({...fit, flexShrink: 0} as CSSProperties) : undefined}
}
