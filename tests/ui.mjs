import { chromium } from 'playwright-core'
import { preview } from 'vite'
import assert from 'node:assert/strict'
import { mkdirSync } from 'node:fs'
const output = process.env.TEST_OUT || 'test-output'
mkdirSync(output, { recursive: true })
const server = await preview({ preview: { host: '127.0.0.1', port: 4197, strictPort: true } })
const browser = await chromium.launch({ channel: process.env.TEST_BROWSER || 'msedge', headless: true })
const data = [
  ['@', 'A', '192.0.2.10', 600, '主站'],
  ['www', 'CNAME', 'example.com', 600, '官网'],
  ['api', 'A', '192.0.2.21', 300, '接口服务'],
  ['cdn', 'CNAME', 'edge.example.net', 600, '静态资源'],
  ['dev', 'AAAA', '2001:db8::12', 600, '测试环境'],
  ['@', 'TXT', 'v=spf1 -all', 600, '邮件验证'],
  ['@', 'NS', 'f1g1ns1.dnspod.net', 600, ''],
  ['@', 'NS', 'f1g1ns2.dnspod.net', 600, ''],
].map(([name, kind, value, ttl, remark], i) => ({
  name,
  kind,
  value,
  ttl,
  remark,
  id: String(12345676 + i),
  mx: 0,
  line: '默认',
  enabled: i !== 4,
  protected: kind === 'NS',
}))
const errors = []
async function open(name, w, h, os, dark = false, authed = true) {
  const ctx = await browser.newContext({
    viewport: { width: w, height: h },
    colorScheme: dark ? 'dark' : 'light',
    userAgent: os,
  })
  const p = await ctx.newPage()
  p.setDefaultTimeout(4000)
  p.on('pageerror', (e) => errors.push(String(e)))
  await p.addInitScript(
    ({ data, authed }) => {
      const domains = [
        { id: '1', name: 'example.com' },
        { id: '2', name: 'example.net' },
        { id: '3', name: 'example.org' },
      ]
      window.changes = []
      window.__TAURI_INTERNALS__ = {
        invoke: async (cmd, arg) => {
          if (cmd === 'restore' && !authed) return null
          if (cmd === 'restore' || cmd === 'connect') return { domains, saved: true }
          if (cmd === 'domains') return domains
          if (cmd === 'records') return arg.domain === '1' ? structuredClone(data) : []
          if (cmd === 'change') {
            const c = arg.change
            window.changes.push(c.action)
            const row = data.find((r) => r.id === c.id)
            if (row?.protected) throw 'NS mutation'
            if (c.action === 'edit') Object.assign(row, c.form)
            if (c.action === 'status') row.enabled = c.enabled
            if (c.action === 'remove') data.splice(data.indexOf(row), 1)
            if (c.action === 'remark') row.remark = c.remark
            if (c.action === 'create')
              data.push({ ...c.form, id: '90', enabled: true, protected: false })
            return null
          }
        },
      }
    },
    { data, authed },
  )
  await p.goto('http://127.0.0.1:4197')
  await p.waitForSelector(authed ? '.item' : '.auth')
  const shot = async (label) => {
    await p.waitForTimeout(260)
    await p.screenshot({ path: output + '/' + label + '.png' })
  }
  if (name) await shot(name)
  return { p, shot, ctx }
}
try {
  const { p, shot } = await open('win', 1280, 800, 'Windows')
  assert.equal(await p.locator('.item').count(), 8)
  await p.getByPlaceholder('搜索主机记录或记录值').fill('接口')
  assert.equal(await p.locator('.item').count(), 1)
  await p.getByPlaceholder('搜索主机记录或记录值').clear()
  await p.getByLabel('状态筛选').selectOption('off')
  assert.equal(await p.locator('.item').count(), 1)
  await p.getByLabel('状态筛选').selectOption('')
  await p.locator('.item').last().click()
  assert.equal(await p.locator('.editor .primary').count(), 0)
  await p.keyboard.press('Escape')
  await p.locator('.item .toggle').nth(0).click()
  await p.locator('.question .outline').click()
  await p.locator('.item .toggle').nth(0).click()
  await p.locator('.question .red').click()
  await p.waitForSelector('.item .toggle[aria-checked=false]')
  await p.locator('.item .tools').first().click()
  await p.locator('.popover button').nth(1).click()
  await p.locator('.editor textarea').fill('测试备注')
  await p.locator('.editor .primary').click()
  await p.locator('.question .primary').click()
  await p.locator('.item').nth(2).click()
  await p.locator('.editor input[placeholder="请输入记录值"]').fill('192.0.2.111')
  await p.locator('.editor .primary').click()
  await p.locator('.add').click()
  await p.locator('.editor input[placeholder="请输入记录值"]').fill('192.0.2.112')
  await p.locator('.editor .primary').click()
  await p.locator('.item').nth(8).click()
  await p.locator('.editor .danger').click()
  await p.locator('.question .red').click()
  await p.waitForTimeout(80)
  assert.deepEqual(await p.evaluate(() => window.changes), [
    'status',
    'remark',
    'edit',
    'create',
    'remove',
  ])
  await p.locator('.account button').click()
  await p.getByText('深色', { exact: true }).click()
  await shot('settings')
  await p.locator('.settings footer .danger').click()
  await p.locator('.question .red').click()
  await p.waitForSelector('.login')
  const mac = await open('', 1280, 800, 'Macintosh', true)
  await mac.p.locator('.item').nth(2).click()
  await mac.p.getByPlaceholder('请输入记录值').focus()
  await mac.shot('mac')
  const mobile = await open('', 402, 850, 'Android', false, false)
  await mobile.p.getByPlaceholder('请输入 API ID').fill('123456')
  await mobile.p.getByPlaceholder('请输入 DNSPod Token').fill('test-test-token')
  await mobile.shot('auth')
  await mobile.p.locator('.connect').click()
  await mobile.p.waitForSelector('.item')
  await mobile.shot('android')
  await mobile.p.locator('.item').nth(1).click()
  await mobile.shot('edit')
  await mobile.p.evaluate(() => window.dispatchEvent(new Event('android-back', { cancelable: true })))
  await mobile.p.locator('.mobile-head button').first().click()
  await mobile.p.locator('nav button').nth(1).click()
  await mobile.p.waitForSelector('.empty')
  for (const [w, h] of [
    [820, 590],
    [970, 620],
    [1131, 650],
    [320, 630],
    [390, 730],
    [1536, 960],
  ]) {
    const { p, ctx, shot } = await open('', w, h, w < 700 ? 'Android' : 'Windows')
    const overflow = await p.evaluate(() =>
      [
        ...document.querySelectorAll(
          'main,aside,.table,.grid,.heading,.toolbar,.filters,.brand,.titles,.grid>.kind,.grid>.readonly,.item>code',
        ),
      ]
        .filter((e) => e.clientWidth && e.scrollWidth > e.clientWidth + 2)
        .map((e) => e.className + ':' + e.scrollWidth + '/' + e.clientWidth),
    )
    console.log(w, overflow)
    if (overflow.length || w === 1131 || w === 320) await shot('size' + w)
    await p.locator('.item').nth(2).click()
    if (w === 1131 || w === 320) await shot('edit' + w)
    await ctx.close()
  }
  assert.deepEqual(errors, [])
  console.log('UI smoke tests passed')
} finally {
  await browser.close()
  server.httpServer.close()
}
