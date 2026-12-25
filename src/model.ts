export interface Domain {
  id: string
  name: string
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
export const types = ['A', 'AAAA', 'CNAME', 'MX', 'TXT', 'SRV', 'CAA']
export const appOS = /Android/i.test(navigator.userAgent)
  ? 'android'
  : /Macintosh/.test(navigator.userAgent)
    ? 'mac'
    : 'win'
export function initial(r?: Row): Draft {
  return {
    name: r?.name ?? '@',
    kind: r?.kind ?? 'A',
    line: r?.line ?? '默认',
    value: r?.value ?? '',
    ttl: r?.ttl ?? 600,
    mx: r?.mx || 10,
    remark: r?.remark ?? '',
  }
}
