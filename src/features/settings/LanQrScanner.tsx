import {useEffect, useEffectEvent, useRef, useState} from 'react'
import {scanLanQr} from './lanQr'

export function LanQrScanner({onRead, onError}: {readonly onRead: (code: string) => void; readonly onError: (message: string) => void}) {
  const video = useRef<HTMLVideoElement>(null)
  const [status, setStatus] = useState('正在打开相机…')
  const reportCode = useEffectEvent(onRead)
  const reportError = useEffectEvent(onError)
  useEffect(() => {
    const player = video.current
    if (!player) return
    let stopped = false
    let stream: MediaStream | undefined
    let timer: ReturnType<typeof setTimeout> | undefined
    let guidance: ReturnType<typeof setTimeout> | undefined
    let frames = 0
    const opening = setTimeout(() => setStatus('相机还没有返回画面。请检查相机权限，或从照片读取。'), 6000)
    const canvas = document.createElement('canvas')
    const start = async () => {
      try {
        const {default: qr} = await import('jsqr')
        if (stopped) return
        stream = await navigator.mediaDevices.getUserMedia({audio: false, video: {facingMode: {ideal: 'environment'}, width: {ideal: 1920}, height: {ideal: 1080}}})
        if (stopped) {
          stream.getTracks().forEach(track => track.stop())
          return
        }
        player.srcObject = stream
        await player.play()
        const read = () => {
          if (stopped) return
          try {
            if (player.readyState >= 2 && player.videoWidth > 0 && player.videoHeight > 0) {
              if (frames === 0) {
                clearTimeout(opening)
                setStatus('正在识别。请把配对码放在画面中央。')
                guidance = setTimeout(() => setStatus('尚未识别。请靠近屏幕，让二维码完整入镜，并避开反光。'), 7500)
              }
              // Keep detail in the central area, while periodically checking the entire frame.
              const area = frames++ % 3 === 2 ? 'frame' : 'center'
              const code = scanLanQr(qr, canvas, player, player.videoWidth, player.videoHeight, area)
              if (code) {
                reportCode(code)
                return
              }
            }
            timer = setTimeout(read, 200)
          } catch {
            reportError('无法读取相机画面，请重新打开扫一扫，或从照片读取。')
          }
        }
        read()
      } catch {
        if (!stopped) reportError('无法使用相机。可允许相机权限后重试，也可以从照片读取配对码。')
      }
    }
    void start()
    return () => {
      stopped = true
      clearTimeout(timer)
      clearTimeout(opening)
      clearTimeout(guidance)
      stream?.getTracks().forEach(track => track.stop())
      player.srcObject = null
    }
  }, [])
  return (
    <>
      <video ref={video} className="lan-sync-camera" muted playsInline aria-label="二维码扫描取景" />
      <p className="lan-sync-camera-status" role="status">{status}</p>
    </>
  )
}
