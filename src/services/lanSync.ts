import {Channel, invoke} from '@tauri-apps/api/core'
import {accountEpoch} from './accountScope'
import type {LocalBackupMode, LocalBackupPreview} from './desktopApi'
import {isWindows} from './platform'

export type LanDevice = {device: 'car' | 'tv' | 'phone' | 'windows'; address: string}
export type LanSelection = {lanId: string; preview: LocalBackupPreview}
export type LanRequest = {id: string; deviceName: string; verification: string}
export type DiscoveredLanDevice = {id: string; name: string; offer: string}
export type LanReceiver = {id: string; code: string; discoveryCode: string; port: number}
type LanStatus = {status: 'waiting'; request?: LanRequest | null} | {status: 'received'; preview: LocalBackupPreview}
type DiscoveryStatus = {status: 'starting' | 'active' | 'error' | 'stopped'; devices: DiscoveredLanDevice[]; error?: string}

const localNetworkPermission = () => isWindows ? Promise.resolve() : invoke('plugin:android-player|allow_local_network')
function discovery<T = DiscoveryStatus>(action: string, values?: {id: string; port?: number; offer?: string}) {
  const request = {action, ...values}
  return isWindows ? invoke<T>('lan_sync_discovery', {request}) : invoke<T>('plugin:android-player|lan_discovery', request)
}

async function expectedEpoch() {
  const epoch = accountEpoch()
  const session = await invoke<string>('account_session')
  if (epoch !== accountEpoch()) throw new Error('账号已切换，请重新配对')
  return session
}

export async function startLanReceiver() {
  const epoch = await expectedEpoch()
  await localNetworkPermission()
  return invoke<LanReceiver>('lan_sync_start', {expectedEpoch: epoch})
}

export const pollLanReceiver = (id: string) => invoke<LanStatus>('lan_sync_poll', {id})
export const cancelLanReceiver = (id: string) => invoke('lan_sync_cancel', {id})
export const pairLanDevice = (code: string) => invoke<LanDevice>('lan_sync_pair', {code})
export const advertiseLanReceiver = ({id, port, discoveryCode: offer}: LanReceiver) => discovery('advertise', {id, port, offer})
export const pollLanDiscovery = (id: string) => discovery('poll', {id})
export const stopLanDiscovery = (id: string) => discovery('stop', {id})
export const answerLanPairing = (id: string, requestId: string, accept: boolean) => invoke('lan_sync_answer_pairing', {id, requestId, accept})

export async function browseLanReceivers(id: string) {
  await localNetworkPermission()
  return discovery('browse', {id})
}

export async function requestLanPairing(offer: string, onCode: (code: string) => void) {
  const epoch = await expectedEpoch()
  const {name: deviceName} = await discovery<{name: string}>('name')
  const onVerification = new Channel<string>()
  onVerification.onmessage = onCode
  return invoke<string>('lan_sync_request_pairing', {offer, deviceName, expectedEpoch: epoch, onVerification})
}

export async function sendLanBackup(codes: string[]) {
  const epoch = await expectedEpoch()
  await localNetworkPermission()
  return invoke<{error: string | null}[]>('lan_sync_send', {codes, expectedEpoch: epoch})
}

export function importLanBackup({lanId: id, preview}: LanSelection, mode: LocalBackupMode) {
  return invoke<{safetySnapshotPath: string}>('lan_sync_import', {id, mode, expectedSha256: preview.backupSha256})
}
