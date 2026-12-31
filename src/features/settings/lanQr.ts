type QrReader = typeof import('jsqr').default

export function scanLanQr(qr: QrReader, canvas: HTMLCanvasElement, source: CanvasImageSource, width: number, height: number, area: 'frame' | 'center' = 'frame') {
  const side = Math.max(1, Math.floor(Math.min(width, height) * 0.65))
  const sourceWidth = area === 'center' ? side : width
  const sourceHeight = area === 'center' ? side : height
  const scale = Math.min(1, 1600 / Math.max(sourceWidth, sourceHeight))
  const outputWidth = Math.max(1, Math.round(sourceWidth * scale))
  const outputHeight = Math.max(1, Math.round(sourceHeight * scale))
  if (canvas.width !== outputWidth) canvas.width = outputWidth
  if (canvas.height !== outputHeight) canvas.height = outputHeight
  const context = canvas.getContext('2d', {willReadFrequently: true})
  if (!context) return
  context.drawImage(source, Math.floor((width - sourceWidth) / 2), Math.floor((height - sourceHeight) / 2), sourceWidth, sourceHeight, 0, 0, outputWidth, outputHeight)
  return qr(context.getImageData(0, 0, canvas.width, canvas.height).data, canvas.width, canvas.height, {inversionAttempts: 'dontInvert'})?.data
}

export async function readLanQrPicture(file: File) {
  if (file.size > 24 * 1024 * 1024) throw new Error('照片过大，请选择较小的照片')
  const {default: qr} = await import('jsqr')
  const url = await new Promise<string>((resolve, reject) => {
    const reader = new FileReader()
    reader.onload = () => typeof reader.result === 'string' ? resolve(reader.result) : reject(new Error('无法读取照片'))
    reader.onerror = () => reject(new Error('无法读取照片'))
    reader.readAsDataURL(file)
  })
  const image = await new Promise<HTMLImageElement>((resolve, reject) => {
    const img = new Image()
    img.onload = () => resolve(img)
    img.onerror = () => reject(new Error('无法识别图片格式'))
    img.src = url
  })
  const canvas = document.createElement('canvas')
  const width = image.naturalWidth
  const height = image.naturalHeight
  const code = scanLanQr(qr, canvas, image, width, height, 'center') ?? scanLanQr(qr, canvas, image, width, height)
  if (!code) throw new Error('照片中没有识别到二维码，请拍清楚完整的配对码')
  return code
}
