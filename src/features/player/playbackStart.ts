const startupTimeoutMs = 12000
const preparationFailure = () => Object.assign(new Error('音频起始位置准备失败，请重试'), {code: 'audio_prepare_failed'})
const startupTimeout = () => Object.assign(new Error('音频起播超时，请重试'), {code: 'audio_stalled'})

// Initial positioning must finish before play(). Reusing this for a paused
// player or an audio-quality handoff would incorrectly reapply resume policy.
export async function preparePlaybackStart(element: HTMLAudioElement, choose: (duration: number) => number, valid: () => boolean, needsDuration = false) {
  const wait = (event: string, ready: () => boolean) =>
    new Promise<void>((resolve, reject) => {
      const finish = (error?: Error) => {
        clearTimeout(timer)
        clearInterval(check)
        element.removeEventListener(event, changed)
        element.removeEventListener('error', failed)
        if (error) {
          reject(error)
        } else {
          resolve()
        }
      }
      const changed = () => {
        if (!valid()) finish(new Error('播放已取消'))
        else if (ready()) finish()
      }
      const failed = () => finish(preparationFailure())
      const timer = setTimeout(() => finish(startupTimeout()), startupTimeoutMs),
        check = setInterval(changed, 50)
      element.addEventListener(event, changed)
      element.addEventListener('error', failed)
      if (element.error) failed()
      else changed()
    })
  await wait('loadedmetadata', () => element.readyState >= 1 && (!needsDuration || (Number.isFinite(element.duration) && element.duration > 0)))
  if (!valid()) throw new Error('播放已取消')
  const position = Math.max(0, choose(element.duration))
  if (Math.abs(element.currentTime - position) > 0.1) {
    element.currentTime = position
    await wait('seeked', () => !element.seeking && Math.abs(element.currentTime - position) <= 0.5)
  }
  if (!valid()) throw new Error('播放已取消')
  return position
}

export function playDesktopAudio(element: HTMLAudioElement, signal: AbortSignal) {
  return new Promise<void>((resolve, reject) => {
    const finish = () => {
      clearTimeout(timer)
      signal.removeEventListener('abort', cancelled)
      element.removeEventListener('error', failed)
    }
    const rejectStart = (error: unknown) => {
      finish()
      if (error instanceof Error || error instanceof DOMException) reject(error)
      else reject(new Error(typeof error === 'string' ? error : '音频起播失败，请重试', {cause: error}))
    }
    const cancelled = () => rejectStart(new Error('播放已取消'))
    const failed = () => rejectStart(preparationFailure())
    const timer = setTimeout(() => rejectStart(startupTimeout()), startupTimeoutMs)
    signal.addEventListener('abort', cancelled)
    element.addEventListener('error', failed)
    if (signal.aborted) cancelled()
    else if (element.error) failed()
    else {
      void element
        .play()
        .then(() => {
          finish()
          return resolve()
        })
        .catch(rejectStart)
    }
  })
}
