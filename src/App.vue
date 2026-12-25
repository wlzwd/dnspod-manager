<script setup lang="ts">
import { ref, computed, onMounted, nextTick, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { getCurrentWindow } from '@tauri-apps/api/window'
import {
  Clock3,
  Globe,
  Settings,
  RefreshCw,
  Plus,
  Ellipsis,
  Search,
  ChevronDown,
  Filter,
  LockKeyhole,
  Menu,
  X,
  Minus,
  Square,
  Monitor,
  Sun,
  Moon,
  CheckCircle2,
  AlertCircle,
  LoaderCircle,
  Pencil,
  Trash2,
  NotebookPen,
  ExternalLink,
  ArrowLeft,
} from 'lucide-vue-next'
import {
  appOS,
  recordTypes,
  hasPriority,
  providerNames,
  type Provider,
  type Account,
  type Domain,
  type Row,
  type Change,
} from './model'
import Logo from './Logo.vue'
import Auth from './Auth.vue'
import Editor from './Editor.vue'

const account = ref<Account>(),
  domain = ref<Domain>(),
  rows = ref<Row[]>([])
const boot = ref(true),
  busy = ref(false),
  error = ref(''),
  loadError = ref(''),
  authError = ref('')
const last = localStorage.getItem('last-provider')
const chosen = ref<Provider>(last === 'aliyun' ? 'aliyun' : 'dnspod')
const saved = ref<Provider[]>([])
const search = ref(''),
  domainSearch = ref(''),
  type = ref(''),
  status = ref(''),
  time = ref('')
const nav = ref(false),
  settings = ref(false),
  editor = ref(false),
  note = ref(false),
  filters = ref(false)
const selected = ref<Row>(),
  menu = ref<Row>(),
  menuX = ref(0),
  menuY = ref(0),
  version = ref(0)
const message = ref(''),
  warning = ref(false)
const confirm = ref<{ title: string; body: string; danger: boolean; accept: () => void }>()
const theme = ref(localStorage.getItem('appearance') || 'system')
const schemes = [
  { key: 'system', text: '跟随系统', icon: Monitor },
  { key: 'light', text: '浅色', icon: Sun },
  { key: 'dark', text: '深色', icon: Moon },
]
watch(
  theme,
  (v) => {
    document.documentElement.dataset.theme = v
    localStorage.setItem('appearance', v)
  },
  { immediate: true },
)
const providers = Object.keys(providerNames) as Provider[]
type Directory = Partial<Record<Provider, Domain[]>>
type Listing = { domains: Domain[]; warning?: string }
const cached = ref<Directory>({})
const offline = ref(false)
const inspecting = ref<Partial<Record<Provider, boolean>>>({})
const refreshIds = new Map<Provider, number>()
function invalidate(provider: Provider) {
  const id = (refreshIds.get(provider) ?? 0) + 1
  refreshIds.set(provider, id)
  inspecting.value[provider] = false
  return id
}
function forgetGroup(provider: Provider) {
  invalidate(provider)
  delete cached.value[provider]
  saved.value = saved.value.filter((p) => p !== provider)
}
const allGroups = computed(() =>
  providers
    .filter((p) => (!offline.value && p === account.value?.provider) || saved.value.includes(p))
    .map((provider) => ({
      provider,
      domains:
        provider === account.value?.provider && !offline.value
          ? account.value.domains
          : (cached.value[provider] ?? []),
    })),
)
const totalDomains = computed(() => allGroups.value.reduce((n, g) => n + g.domains.length, 0))
const domainGroups = computed(() => {
  const q = domainSearch.value.trim().toLowerCase()
  return q
    ? allGroups.value
        .map((g) => ({ ...g, domains: g.domains.filter((d) => d.name.toLowerCase().includes(q)) }))
        .filter((g) => g.domains.length)
    : allGroups.value
})
const canBrowse = computed(() => saved.value.some((p) => cached.value[p]?.length))
function browseCache(provider: Provider) {
  account.value = { provider, domains: [], saved: true, warning: null }
  offline.value = true
  boot.value = false
  domain.value = undefined
  rows.value = []
  time.value = ''
  loadError.value = ''
  domainSearch.value = ''
  authError.value = ''
  message.value = ''
  resetFilters()
}
async function inspect(provider: Provider) {
  const id = invalidate(provider)
  inspecting.value[provider] = true
  try {
    const result = await invoke<Listing | null>('inspect_domains', { provider })
    if (refreshIds.get(provider) !== id) return
    if (!result) {
      forgetGroup(provider)
      return '未找到保存的凭据'
    }
    cached.value[provider] = result.domains
    return result.warning
  } catch (e) {
    if (refreshIds.get(provider) === id) return String(e)
  } finally {
    if (refreshIds.get(provider) === id) inspecting.value[provider] = false
  }
}
function warmDirectory() {
  // Upgrade from a build with no directory. Never replace an existing cached group on startup.
  for (const p of saved.value) {
    if (p !== account.value?.provider && !cached.value[p] && !inspecting.value[p]) void inspect(p)
  }
}
const visible = computed(() => {
  const q = search.value.trim().toLowerCase()
  return rows.value.filter(
    (r) =>
      (!type.value || type.value === r.kind) &&
      (!status.value || r.enabled === (status.value === 'on')) &&
      (!q ||
        [
          r.name,
          r.value,
          r.remark,
          r.id,
          r.line,
          r.name === '@' ? domain.value?.name : r.name + '.' + domain.value?.name,
        ].some((v) => v?.toLowerCase().includes(q))),
  )
})
const pork = computed(() => account.value?.provider === 'porkbun')
const kinds = computed(() =>
  Array.from(new Set([...rows.value.map((r) => r.kind), ...recordTypes(account.value?.provider)])),
)
const lines = computed(() => Array.from(new Set(rows.value.map((r) => r.line))))
const list = ref<HTMLElement>()
let timer: number
function notify(text: string, warn = false) {
  window.clearTimeout(timer)
  message.value = text
  warning.value = warn
  if (!warn) timer = window.setTimeout(() => (message.value = ''), 3300)
}
function resetFilters() {
  search.value = ''
  type.value = ''
  status.value = ''
  filters.value = false
}
function closeEditor() {
  editor.value = false
  selected.value = undefined
  error.value = ''
  note.value = false
}
function closeSettings() {
  settings.value = false
  authError.value = ''
}
function choose(provider: Provider) {
  if (busy.value) return
  chosen.value = provider
  authError.value = ''
}
function showSettings() {
  if (account.value) choose(account.value.provider)
  nav.value = false
  menu.value = undefined
  settings.value = true
}
function back(e: Event) {
  if (confirm.value) confirm.value = undefined
  else if (menu.value) menu.value = undefined
  else if (settings.value) {
    if (!busy.value) closeSettings()
  } else if (nav.value) nav.value = false
  else if (editor.value) {
    if (!busy.value) closeEditor()
  } else if (filters.value) filters.value = false
  else return
  e.preventDefault()
}
function windowAction(a: 'close' | 'minimize' | 'toggleMaximize') {
  getCurrentWindow()[a]()
}
function ask(title: string, body: string, accept: () => void, danger = false) {
  confirm.value = { title, body, accept, danger }
  nextTick(() => document.querySelector<HTMLButtonElement>('.question .outline')?.focus())
}
function submitConfirm() {
  const ok = confirm.value?.accept
  confirm.value = undefined
  ok?.()
}
function modalFocus(e: KeyboardEvent) {
  const buttons = (e.currentTarget as HTMLElement).querySelectorAll('button')
  buttons[e.target === buttons[0] ? 1 : 0].focus()
}
async function fetchRows(d: Domain) {
  loadError.value = ''
  try {
    rows.value = await invoke<Row[]>('records', { provider: account.value!.provider, domain: d.id })
    time.value = new Date().toLocaleTimeString('zh-CN', { hour12: false })
  } catch (e) {
    rows.value = []
    loadError.value = String(e)
    time.value = ''
  }
}
async function switchTo(d: Domain) {
  if (busy.value) return
  nav.value = false
  domainSearch.value = ''
  closeEditor()
  menu.value = undefined
  if (domain.value?.id !== d.id) {
    resetFilters()
    rows.value = []
    time.value = ''
    if (list.value) list.value.scrollTop = 0
  }
  domain.value = d
  busy.value = true
  try {
    await fetchRows(d)
  } finally {
    busy.value = false
  }
}
function connected(res: Account, next?: Domain) {
  forgetGroup(res.provider)
  if (res.saved) {
    saved.value.push(res.provider)
    cached.value[res.provider] = res.domains
  }
  offline.value = false
  account.value = res
  domain.value = next
  chosen.value = res.provider
  rows.value = []
  time.value = ''
  if (list.value) list.value.scrollTop = 0
  resetFilters()
  closeSettings()
  closeEditor()
  nav.value = false
  menu.value = undefined
  domainSearch.value = ''
  message.value = ''
  loadError.value = ''
  if (res.warning) notify(res.warning, true)
}

async function chooseDomain(provider: Provider, d: Domain) {
  if (busy.value || confirm.value) return
  if (!offline.value && provider === account.value?.provider) return switchTo(d)
  busy.value = true
  message.value = ''
  menu.value = undefined
  nav.value = false
  invalidate(provider)
  try {
    const result = await invoke<{ account: Account; records: Row[] } | null>('open_domain', {
      provider,
      domain: d.id,
      name: d.name,
    })
    if (!result) {
      forgetGroup(provider)
      if (!saved.value.length && offline.value) {
        account.value = undefined
        offline.value = false
      }
      throw new Error('未找到已保存的凭据，请在连接设置中重新连接')
    }
    const next = result.account.domains.find((zone) => zone.id === d.id)
    connected(result.account, next)
    rows.value = result.records
    time.value = new Date().toLocaleTimeString('zh-CN', { hour12: false })
    warmDirectory()
  } catch (e) {
    notify(
      providerNames[provider] + ' · ' + d.name + '：' + (e instanceof Error ? e.message : String(e)),
      true,
    )
  } finally {
    busy.value = false
  }
}
async function refreshCurrent(provider: Provider) {
  const result = await invoke<Listing>('domains', { provider })
  const current = account.value!
  current.domains = result.domains
  if (current.saved) cached.value[provider] = result.domains
  const next =
    result.domains.find((d) => d.id === domain.value?.id && d.name === domain.value?.name) ??
    result.domains[0]
  if (domain.value?.id !== next?.id) resetFilters()
  domain.value = next
  time.value = ''
  rows.value = []
  loadError.value = ''
  if (next) await fetchRows(next)
  return result.warning || loadError.value
}
async function reloadDomains() {
  if (busy.value || !account.value || confirm.value) return
  busy.value = true
  domainSearch.value = ''
  message.value = ''
  menu.value = undefined
  closeEditor()
  try {
    const active = offline.value ? undefined : account.value.provider
    const targets = providers.filter((p) => p === active || saved.value.includes(p))
    const results = await Promise.all(
      targets.map(async (p) => {
        try {
          const warning = await (p === active ? refreshCurrent(p) : inspect(p))
          if (warning) return providerNames[p] + ' · ' + warning
        } catch (e) {
          return providerNames[p] + ' · ' + String(e)
        }
      }),
    )
    const errors = results.filter(Boolean)
    if (errors.length) notify(errors.join('；'), true)
    else notify('已刷新 ' + totalDomains.value + ' 个域名')
    if (offline.value && !saved.value.length) {
      account.value = undefined
      offline.value = false
    }
  } finally {
    busy.value = false
  }
}
async function login(id?: string, token?: string, remember = true) {
  if (busy.value) return
  authError.value = ''
  busy.value = true
  const provider = chosen.value
  invalidate(provider)
  try {
    const res = await (id === undefined
      ? invoke<Account | null>('restore', { provider })
      : invoke<Account>('connect', { provider, id, token, remember }))
    if (!res) {
      forgetGroup(provider)
      throw new Error('未找到已保存的凭据，请重新输入')
    }
    connected(res, res.domains.find((d) => !d.blocked) ?? res.domains[0])
    boot.value = false
    warmDirectory()
    if (domain.value) await fetchRows(domain.value)
  } catch (e) {
    authError.value = e instanceof Error ? e.message : String(e)
    if (offline.value && !settings.value) {
      if (!saved.value.length) {
        account.value = undefined
        offline.value = false
      } else notify(providerNames[provider] + ' · ' + authError.value, true)
    }
  } finally {
    boot.value = false
    busy.value = false
  }
}
function disconnect() {
  const provider = chosen.value
  const isCurrent = account.value?.provider === provider
  ask(
    isCurrent && !offline.value
      ? '断开 ' + providerNames[provider]
      : '清除 ' + providerNames[provider] + ' 凭据',
    '仅清除本机保存的 ' +
      providerNames[provider] +
      ' 凭据和域名缓存，其他服务商的凭据和所有 DNS 记录都会保留。',
    async () => {
      busy.value = true
      try {
        await invoke('forget', { provider })
        forgetGroup(provider)
        authError.value = ''
        if (!isCurrent && account.value) return
        offline.value = false
        account.value = undefined
        domain.value = undefined
        rows.value = []
        closeEditor()
        closeSettings()
        nav.value = false
        message.value = ''
      } catch (e) {
        authError.value = String(e)
      } finally {
        busy.value = false
      }
    },
    true,
  )
}
function edit(r?: Row, remark = false) {
  if (busy.value || !domain.value || loadError.value) return
  menu.value = undefined
  selected.value = r
  note.value = remark
  editor.value = true
  error.value = ''
  version.value++
}
function pop(e: MouseEvent, r: Row) {
  if (busy.value || offline.value) return
  if (menu.value?.id === r.id) {
    menu.value = undefined
    return
  }
  const box = (e.currentTarget as HTMLElement).getBoundingClientRect()
  menuX.value = Math.max(8, box.right - 148)
  menuY.value = box.bottom + 150 > window.innerHeight ? box.top - 142 : box.bottom + 2
  menu.value = r
}
function toggle(r: Row) {
  if (pork.value || r.protected || busy.value) return
  const label = r.enabled ? '停用' : '启用'
  ask(
    '确认' + label + '记录',
    providerNames[account.value!.provider] +
      ' · ' +
      domain.value?.name +
      '  /  ' +
      r.name +
      ' · ' +
      r.kind +
      ' → ' +
      r.value,
    () => execute({ action: 'status', id: r.id, enabled: !r.enabled }),
    r.enabled,
  )
}
function remove(r: Row) {
  menu.value = undefined
  if (r.protected || busy.value) return
  ask(
    '删除解析记录？',
    providerNames[account.value!.provider] +
      ' · ' +
      domain.value?.name +
      '  /  ' +
      r.name +
      ' · ' +
      r.kind +
      ' → ' +
      r.value +
      '。删除后无法撤销。',
    () => execute({ action: 'remove', id: r.id }),
    true,
  )
}
function save(c: Change) {
  if (c.action === 'remark' || (c.action === 'edit' && selected.value?.remark !== c.form.remark)) {
    const text = c.action === 'remark' ? c.remark : c.form.remark
    ask('确认更新备注', text ? '新的备注为「' + text + '」' : '本次将清空这条记录的备注。', () =>
      execute(c),
    )
  } else execute(c)
}
async function execute(change: Change) {
  if (busy.value || offline.value || !domain.value || !account.value) return
  busy.value = true
  error.value = ''
  message.value = ''
  try {
    const warn = await invoke<string | null>('change', {
      provider: account.value.provider,
      domain: domain.value.id,
      change,
    })
    closeEditor()
    if (change.action === 'create') resetFilters()
    const done = {
      create: '记录已添加',
      edit: '记录已保存',
      status: '记录状态已更新',
      remove: '记录已删除',
      remark: '备注已更新',
    }
    notify(warn || done[change.action], !!warn)
    await fetchRows(domain.value)
  } catch (e) {
    if (editor.value) error.value = String(e)
    else notify(String(e), true)
  } finally {
    busy.value = false
  }
}
function author() {
  invoke('author').catch((e) => notify(String(e), true))
}
onMounted(async () => {
  window.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') back(e)
  })
  window.addEventListener('android-back', back)
  window.addEventListener('resize', () => (menu.value = undefined))
  try {
    const info = await invoke<{
      providers: Provider[]
      lastProvider: Provider | null
      warning: string | null
    }>('saved_providers', { legacyLast: last })
    saved.value = info.providers
    if (!info.warning && last !== null) localStorage.removeItem('last-provider')
    chosen.value = info.lastProvider ?? saved.value[0] ?? chosen.value
    if (saved.value.length) {
      cached.value = await invoke<Directory>('cached_domains').catch(() => ({}))
    }
    if (info.lastProvider && saved.value.includes(info.lastProvider)) {
      if (canBrowse.value) browseCache(info.lastProvider)
      await login()
    }
    if (info.warning) notify([message.value, info.warning].filter(Boolean).join('。'), true)
  } catch (e) {
    authError.value = String(e)
  } finally {
    boot.value = false
  }
})
</script>

<template>
  <div class="shell" :class="[appOS, { editing: editor, connected: account }]" @click="menu = undefined">
    <div class="drag" data-tauri-drag-region></div>
    <div v-if="appOS === 'win'" class="winbar">
      <button aria-label="最小化" @click="windowAction('minimize')"><Minus /></button>
      <button aria-label="最大化或还原" @click="windowAction('toggleMaximize')"><Square /></button>
      <button aria-label="关闭程序" @click="windowAction('close')"><X /></button>
    </div>
    <div v-if="boot" class="boot">
      <Logo /><span><LoaderCircle class="spin" />正在连接 {{ providerNames[chosen] }}…</span>
    </div>
    <section v-else-if="!account" class="login">
      <div class="login-card">
        <Auth
          :key="chosen"
          :provider="chosen"
          :saved="saved.includes(chosen)"
          :busy="busy"
          :error="authError"
          @choose="choose"
          @restore="login()"
          @login="login"
        />
        <div v-if="canBrowse" class="retry">
          <button
            type="button"
            class="cached-link"
            :disabled="busy"
            @click="browseCache(saved.includes(chosen) ? chosen : saved[0])"
          >
            查看已缓存的域名
          </button>
        </div>
        <div class="retry" v-if="saved.includes(chosen)">
          <button class="danger" @click="disconnect" :disabled="busy">清除已存凭据</button>
        </div>
      </div>
    </section>
    <template v-else>
      <div v-if="nav" class="shade nav-shade" @click="nav = false"></div>
      <aside :class="{ open: nav }">
        <div class="brand" data-tauri-drag-region>
          <Logo /><strong>DNSHub</strong
          ><button class="icon phone" aria-label="关闭侧栏" @click="nav = false"><X /></button>
        </div>
        <div class="box">
          <Search /><input v-model="domainSearch" type="search" placeholder="搜索域名" />
        </div>
        <div class="domain-heading">
          我的域名<span>{{ totalDomains }}</span
          ><button
            class="icon"
            title="刷新所有服务商的域名"
            aria-label="刷新域名"
            :disabled="busy"
            @click="reloadDomains"
          >
            <RefreshCw :class="{ spin: busy || Object.values(inspecting).some(Boolean) }" />
          </button>
        </div>
        <nav aria-label="我的域名">
          <template v-for="group in domainGroups" :key="group.provider">
            <div class="provider-separator">{{ providerNames[group.provider] }}</div>
            <button
              v-for="d in group.domains"
              :key="group.provider + ':' + d.id"
              :data-provider="group.provider"
              :class="{ active: !offline && account.provider === group.provider && domain?.id === d.id }"
              :aria-current="
                !offline && account.provider === group.provider && domain?.id === d.id
                  ? 'page'
                  : undefined
              "
              :title="d.blocked ? d.name + ' · 未开启 API Access' : d.name"
              :disabled="busy"
              @click="chooseDomain(group.provider, d)"
            >
              <LockKeyhole v-if="d.blocked" aria-label="未开启 API Access" /><Globe v-else /><span>{{
                d.name
              }}</span>
            </button>
            <p v-if="!group.domains.length" class="muted group-empty">
              {{
                inspecting[group.provider]
                  ? '正在获取域名…'
                  : cached[group.provider] || (!offline && group.provider === account.provider)
                    ? '暂无域名'
                    : '尚未缓存，请刷新域名'
              }}
            </p>
          </template>
          <p v-if="!domainGroups.length" class="muted">没有匹配的域名</p>
        </nav>
        <div class="account">
          <div v-if="offline">
            <i class="dot off"></i>{{ busy ? '正在连接…' : '未连接 · 选择域名以连接' }}
          </div>
          <div v-else><i class="dot"></i>{{ providerNames[account.provider] }} · 已连接</div>
          <button @click="showSettings" :disabled="busy"><Settings />连接设置</button>
        </div>
      </aside>
      <main>
        <div class="mobile-head phone">
          <button aria-label="域名列表" class="icon" @click="nav = true"><Menu /></button>
          <button @click="nav = true">
            <span>{{ domain?.name || '选择域名' }}</span><ChevronDown />
          </button>
          <span v-if="!offline" class="mobile-provider">{{
            account.provider === 'aliyun' ? '阿里云' : providerNames[account.provider]
          }}</span>
          <button aria-label="连接设置" class="icon" @click="showSettings" :disabled="busy">
            <Settings />
          </button>
        </div>
        <div class="heading">
          <div class="titles">
            <div class="domain-name">
              <h1 :title="domain?.name">{{ domain?.name || '我的域名' }}</h1>
              <span v-if="!offline" class="provider-badge">{{ providerNames[account.provider] }}</span>
            </div>
            <div class="count">
              解析记录 <b>{{ visible.length }}</b>
            </div>
          </div>
          <button
            class="outline refresh"
            title="刷新记录"
            aria-label="刷新记录"
            :disabled="busy"
            @click="domain && !domain.blocked && !offline ? switchTo(domain) : reloadDomains()"
          >
            <RefreshCw :class="{ spin: busy }" />
          </button>
          <button class="primary add" :disabled="busy || !domain || !!loadError" @click="edit()">
            <Plus />添加记录
          </button>
        </div>
        <div class="domain-warning" v-if="pork && domain?.external && !domain.blocked" role="note">
          <AlertCircle />此域名由外部 DNS 托管，修改 Porkbun 记录可能不会影响实际解析。
        </div>
        <div class="toolbar">
          <span class="box"
            ><Search /><input type="search" placeholder="搜索主机记录或记录值" v-model="search"
          /></span>
          <button
            class="outline filter-btn"
            aria-label="筛选"
            :class="{ accent: filters || type || status }"
            @click="filters = !filters"
          >
            <Filter />
          </button>
          <div class="filters" :class="{ expanded: filters }">
            <span class="box"
              ><select v-model="type" aria-label="类型筛选">
                <option value="">全部类型</option>
                <option v-for="k in kinds" :key="k">{{ k }}</option></select
              ><ChevronDown
            /></span>
            <span v-if="!pork" class="box"
              ><select v-model="status" aria-label="状态筛选">
                <option value="">全部状态</option>
                <option value="on">已启用</option>
                <option value="off">已禁用</option></select
              ><ChevronDown
            /></span>
          </div>
        </div>
        <div v-if="offline" class="empty">
          <LoaderCircle v-if="busy" class="spin" /><Globe v-else />
          <strong>{{ busy ? '正在连接…' : '选择域名以连接并查看记录' }}</strong>
          <button class="outline phone" v-if="!busy" @click="nav = true">选择域名</button>
        </div>
        <div v-else-if="!visible.length" class="empty">
          <LoaderCircle class="spin" v-if="busy" /><AlertCircle v-else-if="loadError" /><Globe v-else />
          <strong>{{
            busy
              ? '正在加载…'
              : loadError ||
                (!domain ? '该账号下还没有域名' : rows.length ? '没有匹配的解析记录' : '还没有解析记录')
          }}</strong>
          <button
            v-if="!busy && (loadError || !domain)"
            class="outline"
            @click="domain && !domain.blocked ? switchTo(domain) : reloadDomains()"
          >
            重新加载
          </button>
          <button v-else-if="rows.length && !busy" class="outline" @click="resetFilters">
            清除筛选
          </button>
        </div>
        <div class="table" :class="{ pork }" v-else ref="list" @scroll="menu = undefined">
          <div class="grid titles-row">
            <span>主机记录</span><span>类型</span><span>记录值</span
            ><span class="extra">{{ pork ? '优先级' : '线路' }}</span
            ><span class="extra">TTL</span><span class="extra">备注</span><span v-if="!pork">状态</span
            ><span class="tools"></span>
          </div>
          <div
            class="grid item"
            v-for="r in visible"
            :key="r.id"
            :class="{ selected: selected?.id === r.id }"
            tabindex="0"
            :aria-label="r.name + ' ' + r.kind + ' ' + r.value"
            @keydown.enter.self="edit(r)"
            @click="edit(r)"
            @contextmenu.prevent="!r.protected && pop($event, r)"
          >
            <strong :title="r.name">{{ r.name }}</strong><span class="kind" :data-kind="r.kind">{{
              r.kind
            }}</span
            ><code :title="r.value">{{ r.value }}</code>
            <span class="extra" :title="pork ? undefined : r.line">{{
              pork ? (hasPriority(account.provider, r.kind) ? r.mx : '—') : r.line
            }}</span><span class="extra">{{ r.ttl }}</span>
            <span class="extra" :title="r.remark">{{ r.protected ? '系统保护' : r.remark || '—' }}</span>
            <span class="meta"
              >{{
                pork
                  ? hasPriority(account.provider, r.kind)
                    ? '优先级 ' + r.mx + '　·　'
                    : ''
                  : r.line + '　·　'
              }}TTL {{ r.ttl
              }}{{ r.protected ? '　·　系统保护' : r.remark ? '　·　' + r.remark : '' }}</span
            >
            <template v-if="!pork">
              <span v-if="r.protected" class="readonly"
                ><i class="dot" :class="{ off: !r.enabled }"></i>{{ r.enabled ? '启用' : '停用' }}</span
              >
              <button
                v-else
                class="toggle"
                :class="{ on: r.enabled }"
                role="switch"
                :aria-checked="r.enabled"
                :aria-label="(r.enabled ? '停用' : '启用') + r.name"
                :disabled="busy"
                @click.stop="toggle(r)"
              >
                <i></i>
              </button>
            </template>
            <span class="tools locked" v-if="r.protected" title="此记录已锁定或受系统保护"
              ><LockKeyhole
            /></span>
            <button
              v-else
              class="tools icon"
              aria-label="更多操作"
              @click.stop="pop($event, r)"
              :disabled="busy"
            >
              <Ellipsis />
            </button>
          </div>
        </div>
        <div class="updated" v-if="time"><Clock3 />上次刷新 {{ time }}</div>
      </main>
      <div class="popover" v-if="menu" :style="{ left: menuX + 'px', top: menuY + 'px' }">
        <button @click="edit(menu)"><Pencil />编辑记录</button>
        <button @click="edit(menu, true)"><NotebookPen />编辑备注</button>
        <button class="danger" @click="remove(menu)"><Trash2 />删除记录</button>
      </div>
      <div class="shade editor-shade" v-if="editor" @click="!busy && closeEditor()"></div>
      <Editor
        v-if="editor && domain"
        :key="version"
        :row="selected"
        :domain="domain.name"
        :provider="account.provider"
        :lines="lines"
        :busy="busy"
        :error="error"
        :note="note"
        @close="closeEditor"
        @save="save"
        @remove="remove"
      />
      <div class="shade settings-shade" v-if="settings" @click.self="!busy && closeSettings()">
        <section class="settings" role="dialog" aria-label="连接设置" aria-modal="true">
          <header>
            <button class="icon phone" aria-label="返回" @click="closeSettings" :disabled="busy">
              <ArrowLeft />
            </button>
            <h2>连接设置</h2>
            <button class="icon desktop" aria-label="关闭" @click="closeSettings" :disabled="busy">
              <X />
            </button>
          </header>
          <div v-if="offline" class="sub"><i class="dot off"></i>尚未连接</div>
          <div v-else class="sub">
            <i class="dot"></i>{{ providerNames[account.provider] }} 已连接 ·
            {{ account.saved ? '凭据已保存' : '仅本次连接' }}
          </div>
          <div class="schemes">
            <button
              v-for="s in schemes"
              :key="s.key"
              @click="theme = s.key"
              :class="{ chosen: theme === s.key }"
            >
              <component :is="s.icon" />{{ s.text }}
            </button>
          </div>
          <Auth
            :key="chosen"
            :provider="chosen"
            :saved="saved.includes(chosen) && (offline || account.provider !== chosen)"
            settings
            :busy="busy"
            :error="authError"
            @choose="choose"
            @restore="login()"
            @login="login"
          />
          <footer>
            <button @click="author">GitHub · DNSHub <ExternalLink /></button
            ><button
              v-if="chosen === account.provider || saved.includes(chosen)"
              class="danger"
              :disabled="busy"
              @click="disconnect"
            >
              {{
                !offline && chosen === account.provider
                  ? account.saved
                    ? '断开并清除凭据'
                    : '断开连接'
                  : '清除已存凭据'
              }}
            </button>
          </footer>
        </section>
      </div>
    </template>
    <div v-if="message" role="status" class="toast" :class="{ warning }" @click="message = ''">
      <AlertCircle v-if="warning" /><CheckCircle2 v-else />{{ message }}<X v-if="warning" />
    </div>
    <div v-if="confirm" class="shade modal" @click.self="confirm = undefined">
      <section class="question" role="alertdialog" aria-modal="true" @keydown.tab.prevent="modalFocus">
        <h2>{{ confirm.title }}</h2>
        <p>{{ confirm.body }}</p>
        <footer>
          <button class="outline" @click="confirm = undefined">取消</button
          ><button :class="confirm.danger ? 'red' : 'primary'" @click="submitConfirm">确认</button>
        </footer>
      </section>
    </div>
  </div>
</template>
