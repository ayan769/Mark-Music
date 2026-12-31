import {useEffect, useEffectEvent, useRef, useState, type ChangeEvent, type ReactNode} from 'react'
import {QRCodeSVG} from 'qrcode.react'
import {LargeDialog} from '../../large-screen/LargeDialog'
import {CollectionDialog} from '../../shared/CollectionDialog'
import {DialogScrollRegion} from '../../shared/DialogScrollRegion'
import {ArrowDownToLine, ArrowUpFromLine} from '../../shared/icons'
import {commandErrorMessage} from '../../services/userErrors'
import {
  advertiseLanReceiver, answerLanPairing, browseLanReceivers, cancelLanReceiver,
  pairLanDevice, pollLanDiscovery, pollLanReceiver, requestLanPairing, sendLanBackup, startLanReceiver, stopLanDiscovery
} from '../../services/lanSync'
import type {DiscoveredLanDevice, LanDevice, LanReceiver, LanRequest, LanSelection} from '../../services/lanSync'
import {LanQrScanner} from './LanQrScanner'
import {readLanQrPicture} from './lanQr'

type Target = LanDevice & {code: string; name: string; selected: boolean; delivery?: string; delivered?: boolean}
type NearbySelection = DiscoveredLanDevice & {verification?: string; code?: string}
const deviceNames = {car: '车机', tv: '电视', phone: '手机', windows: 'Windows 电脑'}

export function LanSyncActions({large, disabled, onReceived}: {readonly large: boolean; readonly disabled: boolean; readonly onReceived: (selection: LanSelection) => void}) {
  const [mode, setMode] = useState<'send' | 'receive'>()
  useEffect(() => {
    const reset = () => setMode(undefined)
    window.addEventListener('bilimusic-account-changing', reset)
    return () => window.removeEventListener('bilimusic-account-changing', reset)
  }, [])
  const close = () => setMode(undefined)
  return (
    <div className="local-data-actions lan-sync-entry">
      <button className="collection-flat-button" disabled={disabled} type="button" onClick={() => setMode('send')}>
        <ArrowUpFromLine aria-hidden="true" /> 发送资料
      </button>
      <button className="collection-flat-button" disabled={disabled} type="button" onClick={() => setMode('receive')}>
        <ArrowDownToLine aria-hidden="true" /> 接收资料
      </button>
      {mode === 'send' && <LanSendDialog large={large} close={close} />}
      {mode === 'receive' && <LanReceiveDialog large={large} close={close} onReceived={selection => {
        close()
        onReceived(selection)
      }} />}
    </div>
  )
}

type DialogProps = {
  readonly large: boolean; readonly title: string; readonly close: () => void; readonly children: ReactNode;
  readonly footer?: ReactNode; readonly receive?: boolean; readonly canClose?: () => boolean; readonly className?: string
}

function LanDialog({large, title, close, children, footer, receive, canClose, className}: DialogProps) {
  const dialogClass = ['local-data-dialog', receive ? 'lan-sync-receive-dialog' : 'lan-sync-dialog', className].filter(Boolean).join(' ')
  if (large) {
    return (
      <LargeDialog title={title} className={dialogClass} onClose={() => {
        if (!canClose || canClose()) close()
      }}>
        <DialogScrollRegion label={title}>{children}</DialogScrollRegion>
        {footer && <footer className="dialog-scroll-footer local-data-footer">{footer}</footer>}
      </LargeDialog>
    )
  }
  return <CollectionDialog title={title} className={dialogClass} onClose={close} canClose={canClose} scrollLayout={{label: title, footer}}>{children}</CollectionDialog>
}

function LanReceiveDialog({large, close, onReceived}: {readonly large: boolean; readonly close: () => void; readonly onReceived: (selection: LanSelection) => void}) {
  const [session, setSession] = useState<LanReceiver>()
  const [request, setRequest] = useState<LanRequest | null>()
  const [visibility, setVisibility] = useState('正在开启设备发现…')
  const [acceptedVerification, setAcceptedVerification] = useState<string>()
  const [error, setError] = useState<string>()
  const [answering, setAnswering] = useState(false)
  const responding = useRef(false)
  const answeredRequest = useRef<string>(undefined)
  const received = useEffectEvent(onReceived)
  useEffect(() => {
    let closed = false
    let handedOff = false
    let id: string | undefined
    let poll: ReturnType<typeof setTimeout> | undefined
    const check = async (sessionId: string) => {
      try {
        const [status, nearby] = await Promise.all([pollLanReceiver(sessionId), pollLanDiscovery(sessionId).catch(() => undefined)])
        if (closed) return
        if (status.status === 'received') {
          handedOff = true
          received({lanId: sessionId, preview: status.preview})
          return
        }
        setRequest(status.request?.id === answeredRequest.current ? undefined : status.request)
        if (nearby?.status === 'active') setVisibility('同一网络中的发送端可以发现此设备。')
        if (nearby?.status === 'error') setVisibility(nearby.error || '自动发现不可用，请使用二维码。')
        poll = setTimeout(() => void check(sessionId), 750)
      } catch (failure) {
        if (!closed) {
          setSession(undefined)
          setRequest(undefined)
          setError(commandErrorMessage(failure))
          void stopLanDiscovery(sessionId).catch(() => undefined)
        }
      }
    }
    const start = async () => {
      try {
        const current = await startLanReceiver()
        id = current.id
        if (closed) {
          await cancelLanReceiver(id)
          return
        }
        setSession(current)
        void check(id)
        if (!current.discoveryCode) {
          setVisibility('此设备可以通过二维码配对。')
          return
        }
        try {
          await advertiseLanReceiver(current)
          if (closed) await stopLanDiscovery(id)
        } catch {
          if (!closed) setVisibility('自动发现不可用，请使用二维码。')
        }
      } catch (failure) {
        if (!closed) setError(commandErrorMessage(failure))
      }
    }
    void start()
    return () => {
      closed = true
      clearTimeout(poll)
      if (id) {
        void stopLanDiscovery(id).catch(() => undefined)
        if (!handedOff) void cancelLanReceiver(id).catch(() => undefined)
      }
    }
  }, [])

  async function answer(accept: boolean) {
    if (!request || !session || responding.current) return
    responding.current = true
    setAnswering(true)
    setError(undefined)
    try {
      await answerLanPairing(session.id, request.id, accept)
      answeredRequest.current = request.id
      setRequest(current => current?.id === request.id ? undefined : current)
      if (accept) setAcceptedVerification(request.verification)
    } catch (failure) {
      setError(commandErrorMessage(failure))
    } finally {
      responding.current = false
      setAnswering(false)
    }
  }

  if (request && session) {
    const footer = (
      <>
        <button className="collection-flat-button" type="button" disabled={answering} onClick={() => void answer(false)}>拒绝</button>
        <button className="collection-primary-button" type="button" disabled={answering} onClick={() => void answer(true)}>允许连接</button>
      </>
    )
    return (
      <LanDialog key={request.id} large={large} title="连接请求" className="lan-sync-request-dialog" close={() => void answer(false)} canClose={() => !responding.current} footer={footer}>
        <div className="lan-sync-request">
          <p><strong>{request.deviceName}</strong> 请求连接并发送资料。</p>
          <p className="lan-sync-verification">连接验证码 <strong>{request.verification}</strong></p>
          {error && <SyncError text={error} />}
        </div>
      </LanDialog>
    )
  }

  return (
    <LanDialog key="receive" large={large} title="接收资料" receive close={close}>
      <div className="lan-sync-receive">
        {session && <>
          <QRCodeSVG value={session.code} size={224} level="L" boostLevel={false} marginSize={4} title="Mark Music 局域网配对二维码" />
          <div className="lan-sync-receive-info">
            <p role="status">{acceptedVerification ? '已允许连接，等待发送资料。' : visibility}</p>
            <p className="local-data-message">也可以在发送端扫描此二维码。接收窗口 5 分钟内有效，只能接收一次。</p>
            {acceptedVerification && <p className="lan-sync-verification">连接验证码 <strong>{acceptedVerification}</strong></p>}
          </div>
        </>}
        {!session && !error && <p role="status">正在开启接收…</p>}
      </div>
      {error && <SyncError text={error} />}
    </LanDialog>
  )
}

function SyncError({text}: {readonly text: string}) {
  return <p className="local-data-message" data-error role="alert">{text}</p>
}

function useNearbyReceivers() {
  const [devices, setDevices] = useState<DiscoveredLanDevice[]>([])
  const [note, setNote] = useState('正在搜索附近的接收设备…')
  useEffect(() => {
    const id = Array.from(crypto.getRandomValues(new Uint32Array(4)), word => word.toString(16)).join('')
    let closed = false
    let poll: ReturnType<typeof setTimeout> | undefined
    const update = async (start = false) => {
      try {
        const snapshot = await (start ? browseLanReceivers(id) : pollLanDiscovery(id))
        if (closed) {
          if (start) await stopLanDiscovery(id)
          return
        }
        setDevices(snapshot.devices)
        if (snapshot.status === 'error' || snapshot.status === 'stopped') {
          setNote(snapshot.error || '自动搜索不可用，可扫描接收设备的二维码。')
          return
        }
        setNote(snapshot.devices.length ? '选择接收设备' : '正在搜索，请在另一台设备上打开「接收资料」。')
        poll = setTimeout(() => void update(), 900)
      } catch (failure) {
        if (!closed) setNote(commandErrorMessage(failure, '自动搜索不可用，可扫描接收设备的二维码。'))
      }
    }
    void update(true)
    return () => {
      closed = true
      clearTimeout(poll)
      void stopLanDiscovery(id).catch(() => undefined)
    }
  }, [])
  return {devices, note}
}

function LanSendDialog({large, close}: {readonly large: boolean; readonly close: () => void}) {
  const {devices, note} = useNearbyReceivers()
  const [targets, setTargets] = useState<Target[]>([])
  const [nearby, setNearby] = useState<NearbySelection>()
  const [scan, setScan] = useState(false)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string>()
  const photo = useRef<HTMLInputElement>(null)
  const pending = useRef(false)
  const selected = targets.filter(target => target.selected && !target.delivered)

  async function run(action: () => Promise<void>) {
    if (pending.current) return
    pending.current = true
    setBusy(true)
    setError(undefined)
    try {
      await action()
    } catch (failure) {
      setError(commandErrorMessage(failure))
    } finally {
      pending.current = false
      setBusy(false)
    }
  }

  async function pair(value: string, name?: string) {
    setScan(false)
    setNearby(undefined)
    const code = value.trim()
    const device = await pairLanDevice(code)
    setTargets(previous => [...previous.filter(target => target.code !== code), {...device, name: name || deviceNames[device.device], code, selected: true}])
  }

  function selectPicture(event: ChangeEvent<HTMLInputElement>) {
    const file = event.currentTarget.files?.[0]
    event.currentTarget.value = ''
    if (!file) return
    setScan(false)
    void run(async () => pair(await readLanQrPicture(file)))
  }

  function selectNearby(device: DiscoveredLanDevice) {
    setScan(false)
    void run(async () => {
      setNearby(device)
      try {
        const code = await requestLanPairing(device.offer, verification => {
          setNearby(current => current?.offer === device.offer ? {...current, verification} : current)
        })
        setNearby(current => current?.offer === device.offer ? {...current, code} : current)
      } catch (failure) {
        setNearby(undefined)
        throw failure
      }
    })
  }

  function confirmVerification() {
    if (!nearby?.code || !nearby.verification) return
    const {code, name} = nearby
    void run(() => pair(code, name))
  }

  function selectTarget(code: string, selected: boolean) {
    setTargets(previous => previous.map(target => target.code === code ? {...target, selected} : target))
  }

  function send() {
    if (!selected.length || selected.length > 2) return
    void run(async () => {
      setScan(false)
      const results = await sendLanBackup(selected.map(target => target.code))
      const deliveries = new Map(selected.map((target, index) => [target.code, results[index]]))
      setTargets(targets.map(target => {
        const result = deliveries.get(target.code)
        return result ? {...target, delivered: !result.error, delivery: result.error ?? '已送达，请在设备上确认导入'} : target
      }))
    })
  }

  const footer = <button type="button" className="collection-primary-button" disabled={busy || !selected.length || selected.length > 2} onClick={send}>{busy ? '处理中…' : '发送资料'}</button>
  const waitingLabel = nearby?.verification ? '等待对方确认…' : '正在生成验证码…'
  return (
    <LanDialog large={large} title="发送资料" close={close} canClose={() => !pending.current} footer={footer}>
      <div className="lan-sync-send">
        <p role="status">{note}</p>
        <div className="local-data-actions">
          <button type="button" className="collection-flat-button" disabled={busy} onClick={() => {
            setError(undefined)
            setNearby(undefined)
            setScan(value => !value)
          }}>{scan ? '关闭扫码' : '扫一扫'}</button>
          <button type="button" className="collection-flat-button" disabled={busy} onClick={() => photo.current?.click()}>从照片读取</button>
          <input type="file" accept="image/*" hidden ref={photo} onChange={selectPicture} />
        </div>
        {scan && <LanQrScanner onRead={code => void run(() => pair(code))} onError={message => {
          setError(message)
          setScan(false)
        }} />}
        {devices.length > 0 && <div className="lan-sync-devices" aria-label="发现的接收设备">
          {devices.map(device => <button type="button" className="collection-flat-button" key={device.id} disabled={busy} onClick={() => selectNearby(device)}>{device.name}</button>)}
        </div>}
        {nearby && <div className="lan-sync-connection" role="group" aria-label="核对设备">
          <p>与 <strong>{nearby.name}</strong> 核对连接验证码</p>
          <button type="button" className="collection-primary-button lan-sync-verification lan-sync-verify-button" disabled={busy || !nearby.code || !nearby.verification} onClick={confirmVerification}>
            <span>{nearby.code && nearby.verification ? '确认验证码' : waitingLabel}</span>
            {nearby.verification && <strong>{nearby.verification}</strong>}
          </button>
        </div>}
        {targets.length > 0 && <fieldset className="local-data-modes" disabled={busy}>
          <legend>已连接的接收设备</legend>
          {targets.map(target => <label key={target.code}>
            <input type="checkbox" checked={target.selected && !target.delivered} disabled={target.delivered} onChange={event => selectTarget(target.code, event.target.checked)} />
            <strong>{target.name} · {target.address}</strong>
            <small role={target.delivery ? 'status' : undefined}>{target.delivery ?? '已配对'}</small>
          </label>)}
          {selected.length > 2 && <p className="local-data-message" role="status">一次最多发送给两台设备。</p>}
        </fieldset>}
        {error && <SyncError text={error} />}
      </div>
    </LanDialog>
  )
}
