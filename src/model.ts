export const providerNames = { dnspod: 'DNSPod', aliyun: '阿里云 DNS', porkbun: 'Porkbun' } as const
export type Provider = keyof typeof providerNames
export interface Domain {
  id: string
  name: string
  blocked?: boolean
  external?: boolean
}
export interface Draft {
  name: string
  kind: string
  line: string
  value: string
  ttl: number
  mx: number
  remark: string
}
export interface Row extends Draft {
  id: string
  enabled: boolean
  protected: boolean
}
export interface Account {
  provider: Provider
  domains: Domain[]
  saved: boolean
  warning: string | null
}
export type Change =
  | { action: 'create'; form: Draft }
  | { action: 'edit'; id: string; form: Draft }
  | { action: 'remark'; id: string; remark: string }
  | { action: 'status'; id: string; enabled: boolean }
  | { action: 'remove'; id: string }
const types = ['A', 'AAAA', 'CNAME', 'MX', 'TXT', 'SRV', 'CAA']
const porkTypes = [
  ...types,
  'ALIAS',
  'NS',
  'TLSA',
  'SSHFP',
  'HTTPS',
  'SVCB',
  'DS',
  'SMIMEA',
  'OPENPGPKEY',
]
export function recordTypes(provider?: Provider) {
  return provider === 'porkbun' ? porkTypes : provider === 'aliyun' ? [...types, 'NS'] : types
}
export function hasPriority(provider: Provider, kind: string) {
  return kind === 'MX' || (provider === 'porkbun' && kind === 'SRV')
}
export const appOS = /Android/i.test(navigator.userAgent)
  ? 'android'
  : /Macintosh/.test(navigator.userAgent)
    ? 'mac'
    : 'win'
export function initial(r: Row | undefined, provider: Provider): Draft {
  return {
    name: r?.name ?? '@',
    kind: r?.kind ?? 'A',
    line: r?.line ?? '默认',
    value: r?.value ?? '',
    ttl: r?.ttl ?? 600,
    mx: provider === 'porkbun' ? (r?.mx ?? 0) : r?.mx || 10,
    remark: r?.remark ?? '',
  }
}
