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
import { appOS, types, type Account, type Domain, type Row, type Change } from './model'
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
const savedError = ref(false),
  search = ref(''),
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
const domainOptions = computed(
  () =>
    account.value?.domains.filter((d) =>
      d.name.toLowerCase().includes(domainSearch.value.trim().toLowerCase()),
    ) ?? [],
)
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
const kinds = computed(() => Array.from(new Set([...rows.value.map((r) => r.kind), ...types])))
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
function showSettings() {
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
    rows.value = await invoke<Row[]>('records', { domain: d.id })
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
async function reloadDomains() {
  if (busy.value || !account.value) return
  busy.value = true
  try {
    const data = await invoke<Domain[]>('domains')
    account.value.domains = data
    domainSearch.value = ''
    closeEditor()
    const next = data.find((d) => d.id === domain.value?.id) ?? data[0]
    if (domain.value?.id !== next?.id) resetFilters()
    domain.value = next
    rows.value = []
    loadError.value = ''
    if (next) await fetchRows(next)
  } catch (e) {
    notify(String(e), true)
  } finally {
    busy.value = false
  }
}
async function login(id?: string, token?: string, remember = true) {
  if (busy.value) return
  authError.value = ''
  busy.value = true
  try {
    const res = await (id === undefined
      ? invoke<Account | null>('restore')
      : invoke<Account>('connect', { id, token, remember }))
    if (!res) return
    savedError.value = false
    account.value = res
    domain.value = res.domains[0]
    rows.value = []
    time.value = ''
    resetFilters()
    closeSettings()
    closeEditor()
    nav.value = false
    domainSearch.value = ''
    message.value = ''
    loadError.value = ''
    if (res.warning) notify(res.warning, true)
    if (domain.value) await fetchRows(domain.value)
  } catch (e) {
    authError.value = String(e)
    if (id === undefined) savedError.value = true
  } finally {
    boot.value = false
    busy.value = false
  }
}
function disconnect() {
  ask(
    '断开并清除凭据',
    '将从本机移除已保存的 API ID 和 Token，不会删除任何 DNS 记录。',
    async () => {
      busy.value = true
      try {
        await invoke('forget')
        account.value = undefined
        domain.value = undefined
        rows.value = []
        savedError.value = false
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
  if (r.protected || busy.value) return
  const label = r.enabled ? '停用' : '启用'
  ask(
    '确认' + label + '记录',
    domain.value?.name + '  /  ' + r.name + ' · ' + r.kind + ' → ' + r.value,
    () => execute({ action: 'status', id: r.id, enabled: !r.enabled }),
    r.enabled,
  )
}
function remove(r: Row) {
  menu.value = undefined
  if (r.protected || busy.value) return
  ask(
    '删除解析记录？',
    domain.value?.name + '  /  ' + r.name + ' · ' + r.kind + ' → ' + r.value + '。删除后无法撤销。',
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
  if (busy.value || !domain.value) return
  busy.value = true
  error.value = ''
  message.value = ''
  try {
    const warn = await invoke<string | null>('change', { domain: domain.value.id, change })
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
onMounted(() => {
  window.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') back(e)
  })
  window.addEventListener('android-back', back)
  window.addEventListener('resize', () => (menu.value = undefined))
  login()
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
      <Logo /><span><LoaderCircle class="spin" />正在连接 DNSPod…</span>
    </div>
    <section v-else-if="!account" class="login">
      <div class="login-card">
        <Auth :busy="busy" :error="authError" @login="login" />
        <div class="retry" v-if="savedError">
          <button @click="login()" :disabled="busy">重试连接</button
          ><button class="danger" @click="disconnect" :disabled="busy">清除已存凭据</button>
        </div>
      </div>
    </section>
    <template v-else>
      <div v-if="nav" class="shade nav-shade" @click="nav = false"></div>
      <aside :class="{ open: nav }">
        <div class="brand" data-tauri-drag-region>
          <Logo /><strong>DNSPod 管理器</strong
          ><button class="icon phone" aria-label="关闭侧栏" @click="nav = false"><X /></button>
        </div>
        <div class="box">
          <Search /><input v-model="domainSearch" type="search" placeholder="搜索域名" />
        </div>
        <div class="domain-heading">
          我的域名<span>{{ account.domains.length }}</span
          ><button
            class="icon"
            title="刷新域名"
            aria-label="刷新域名"
            :disabled="busy"
            @click="reloadDomains"
          >
            <RefreshCw />
          </button>
        </div>
        <nav>
          <button
            v-for="d in domainOptions"
            :key="d.id"
            :class="{ active: domain?.id === d.id }"
            :title="d.name"
            :disabled="busy"
            @click="switchTo(d)"
          >
            <Globe /><span>{{ d.name }}</span>
          </button>
          <p v-if="!domainOptions.length" class="muted">
            {{ domainSearch ? '没有匹配的域名' : '暂无域名' }}
          </p>
        </nav>
        <div class="account">
          <div><i class="dot"></i>已连接</div>
          <button @click="showSettings" :disabled="busy"><Settings />连接设置</button>
        </div>
      </aside>
      <main>
        <div class="mobile-head phone">
          <button aria-label="域名列表" class="icon" @click="nav = true"><Menu /></button>
          <button @click="nav = true">
            <span>{{ domain?.name || '选择域名' }}</span
            ><ChevronDown />
          </button>
          <button aria-label="连接设置" class="icon" @click="showSettings" :disabled="busy">
            <Settings />
          </button>
        </div>
        <div class="heading">
          <div class="titles">
            <h1 :title="domain?.name">{{ domain?.name || '我的域名' }}</h1>
            <div class="count">
              解析记录 <b>{{ visible.length }}</b>
            </div>
          </div>
          <button
            class="outline refresh"
            title="刷新记录"
            aria-label="刷新记录"
            :disabled="busy"
            @click="domain ? switchTo(domain) : reloadDomains()"
          >
            <RefreshCw :class="{ spin: busy }" />
          </button>
          <button class="primary add" :disabled="busy || !domain || !!loadError" @click="edit()">
            <Plus />添加记录
          </button>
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
            <span class="box"
              ><select v-model="status" aria-label="状态筛选">
                <option value="">全部状态</option>
                <option value="on">已启用</option>
                <option value="off">已禁用</option></select
              ><ChevronDown
            /></span>
          </div>
        </div>
        <div v-if="!visible.length" class="empty">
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
            @click="domain ? switchTo(domain) : reloadDomains()"
          >
            重新加载
          </button>
          <button v-else-if="rows.length && !busy" class="outline" @click="resetFilters">
            清除筛选
          </button>
        </div>
        <div class="table" v-else ref="list" @scroll="menu = undefined">
          <div class="grid titles-row">
            <span>主机记录</span><span>类型</span><span>记录值</span><span class="extra">线路</span
            ><span class="extra">TTL</span><span class="extra">备注</span><span>状态</span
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
            <span class="extra" :title="r.line">{{ r.line }}</span><span class="extra">{{ r.ttl }}</span>
            <span class="extra" :title="r.remark">{{ r.protected ? '系统保护' : r.remark || '—' }}</span>
            <span class="meta"
              >{{ r.line }}　·　TTL {{ r.ttl
              }}{{ r.protected ? '　·　系统保护' : r.remark ? '　·　' + r.remark : '' }}</span
            >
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
            <span class="tools locked" v-if="r.protected" title="受保护的核心 NS 记录"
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
          <div class="sub">
            <i class="dot"></i>已连接 · {{ account.saved ? '凭据已保存' : '仅本次连接' }}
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
          <Auth :busy="busy" :error="authError" settings @login="login" />
          <footer>
            <button @click="author">GitHub · wlzwd <ExternalLink /></button
            ><button class="danger" :disabled="busy" @click="disconnect">断开并清除凭据</button>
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
