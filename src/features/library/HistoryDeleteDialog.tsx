import {useEffect, useRef, useState, type ReactNode} from 'react'
import type {Track} from '../../domain/track'
import {accountEpoch} from '../../services/accountScope'
import {commandErrorMessage, removeHistoryRecords} from '../../services/desktopApi'
import {CollectionDialog} from '../../shared/CollectionDialog'

export function HistoryDeleteDialog({tracks, onClose, onDeleted, renderDialog}: {readonly tracks: Track[]; readonly onClose: () => void; readonly onDeleted: () => void; readonly renderDialog?: (body: ReactNode, close: () => void) => ReactNode}): ReactNode {
  const epoch = useRef(accountEpoch()).current
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const deleting = useRef(false)
  const alive = useRef(false)
  useEffect(() => {
    alive.current = true
    return () => {
      alive.current = false
    }
  }, [])
  const close = () => {
    if (!deleting.current) onClose()
  }
  const remove = async () => {
    if (deleting.current || epoch !== accountEpoch()) return
    const current = () => alive.current && epoch === accountEpoch()
    deleting.current = true
    setBusy(true)
    setError('')
    try {
      await removeHistoryRecords(tracks.map(track => track.id))
      if (current()) onDeleted()
    } catch (cause) {
      if (current()) setError(commandErrorMessage(cause))
    } finally {
      deleting.current = false
      if (current()) setBusy(false)
    }
  }

  const body = <HistoryDeletePanel count={tracks.length} busy={busy} error={error} onCancel={close} onRemove={() => void remove()} />
  if (renderDialog) return <>{renderDialog(body, close)}</>
  return (
    <CollectionDialog title="删除播放记录" mobileSheet canClose={() => !deleting.current} onClose={close}>
      {body}
    </CollectionDialog>
  )
}

export function HistoryDeletePanel({count, busy, error, onCancel, onRemove}: {readonly count: number; readonly busy: boolean; readonly error: string; readonly onCancel: () => void; readonly onRemove: () => void}) {
  return (
    <>
      <p>从最近播放中删除 {count} 首歌曲？</p>
      {error && (
        <p role="alert" className="inline-error">
          {error}
        </p>
      )}
      <footer className="collection-actions history-delete-actions">
        <button type="button" className="collection-flat-button" data-dialog-autofocus disabled={busy} onClick={onCancel}>
          取消
        </button>
        <button type="button" className="collection-flat-button action-danger" disabled={busy} onClick={onRemove}>
          {busy ? '正在删除…' : '删除'}
        </button>
      </footer>
    </>
  )
}
