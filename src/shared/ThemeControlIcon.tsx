import type {ReactNode} from 'react'

export function ThemeControlIcon({children}: {readonly children: ReactNode}) {
  return (
    <span className="theme-control-icon" aria-hidden="true">
      {children}
    </span>
  )
}
