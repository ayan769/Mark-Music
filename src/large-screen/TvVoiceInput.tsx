import {invoke} from '@tauri-apps/api/core'
import {useState, type RefObject} from 'react'
import {Mic} from '../shared/icons'
import {isAndroidTv} from '../services/platform'
import {accountEpoch} from '../services/accountScope'
import {commandErrorMessage} from '../services/userErrors'

export type VoiceField = HTMLInputElement | HTMLTextAreaElement

export function isVoiceField(element: EventTarget | null): element is VoiceField {
  return (element instanceof HTMLInputElement && ['text', 'search'].includes(element.type) || element instanceof HTMLTextAreaElement) && !element.disabled && !element.readOnly
}

// The Android activity callback is shared by the entire window.
let recognitionPending = false

export function TvVoiceInput({input, insert = false}: {readonly input: RefObject<VoiceField | null>; readonly insert?: boolean}) {
  const [busy, setBusy] = useState(false)
  const [message, setMessage] = useState('')
  if (!isAndroidTv) return null

  const recognize = async () => {
    const field = input.current
    if (!isVoiceField(field) || recognitionPending) return
    const epoch = accountEpoch()
    const original = field.value
    const start = field.selectionStart ?? original.length
    const end = field.selectionEnd ?? start
    const current = () => accountEpoch() === epoch && input.current === field && field.isConnected && !field.closest('[hidden],[inert]')
    recognitionPending = true
    setBusy(true)
    setMessage('')
    try {
      const {text} = await invoke<{text: string}>('plugin:android-player|recognize_voice_input')
      if (!text || !current() || field.value !== original || !isVoiceField(field)) return
      const available = field.maxLength < 0 ? text.length : Math.max(0, field.maxLength - (insert ? original.length - (end - start) : 0))
      const dictated = text.slice(0, available)
      const value = insert ? original.slice(0, start) + dictated + original.slice(end) : dictated
      if (value === original) return
      // Using the native setter allows React to observe the subsequent input event.
      const prototype = field instanceof HTMLInputElement ? HTMLInputElement.prototype : HTMLTextAreaElement.prototype
      Object.getOwnPropertyDescriptor(prototype, 'value')?.set?.call(field, value)
      const cursor = insert ? start + dictated.length : dictated.length
      field.setSelectionRange(cursor, cursor)
      field.dispatchEvent(new Event('input', {bubbles: true}))
    } catch (cause) {
      if (current()) setMessage(commandErrorMessage(cause))
    } finally {
      recognitionPending = false
      setBusy(false)
    }
  }

  return (
    <span className="tv-voice-control">
      <button type="button" className="large-icon" aria-label="语音输入" title="语音输入" aria-busy={busy} aria-disabled={busy || undefined} onClick={() => void recognize()}>
        <Mic size={22} aria-hidden="true" />
      </button>
      {message && <span className="tv-voice-message" role="status">{message}</span>}
    </span>
  )
}
