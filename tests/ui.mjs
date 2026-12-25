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
      const saved = new Set(authed === 'both' ? ['dnspod', 'aliyun'] : authed ? ['dnspod'] : [])
      if (authed === 'both') localStorage.setItem('last-provider', 'dnspod')
      window.vaultLast = authed === 'both' ? 'aliyun' : authed ? 'dnspod' : null
      const ali = [{ id: 'sample.example', name: 'sample.example' }]
      const pork = [
        { id: 'example.com', name: 'example.com' },
        { id: 'locked.example', name: 'locked.example', blocked: true },
        { id: 'external.example', name: 'external.example', external: true },
      ]
      const porkRows = [
        { ...data[0], kind: 'MX', value: 'mail.example.com', mx: 0, remark: '邮件服务' },
        { ...data[1], kind: 'ALIAS', name: 'www', value: 'edge.example.net' },
        { ...data[2], kind: 'SRV', name: '_sip._tcp', value: '5 5060 sip.example.com', mx: 25 },
        { ...data[3], kind: 'OPENPGPKEY', name: 'long-host-for-testing', value: 'example', remark: '' },
      ]
      let active
      const grouped = ['grouped', 'offline', 'manual'].includes(authed)
      if (grouped) {
        saved.add('aliyun')
        saved.add('porkbun')
        if (authed === 'manual') window.vaultLast = null
        ali.splice(
          0,
          ali.length,
          ...['yunfan.cn', 'qinghe.cn', 'lanbox.cn'].map((name) => ({ name, id: name })),
        )
        pork.splice(
          0,
          pork.length,
          ...['orbitlab.dev', 'pixelnote.io'].map((name) => ({ name, id: name })),
        )
      }
      window.catalog = { dnspod: domains, aliyun: ali, porkbun: pork }
      const zones = (p = active) => structuredClone(window.catalog[p])
      const fixtures = (p, domain) => {
        if (p === 'porkbun') {
          if (domain === 'locked.example') throw '请开启 API Access'
          return structuredClone(porkRows)
        }
        if (p === 'aliyun') {
          if (grouped)
            return data.map((r, i) => ({
              ...r,
              value: [
                '203.0.113.18',
                domain,
                '203.0.113.32',
                'edge.' + domain,
                r.value,
                r.value,
                'dns17.hichina.com',
                'dns18.hichina.com',
              ][i],
            }))
          if (domain !== ali[0].id) throw 'wrong zone'
          return [
            { ...data[0], kind: 'MX', value: 'mail.sample.example', mx: 50, protected: false },
            { ...data[1], protected: true },
          ]
        }
        return domain === '1' ? structuredClone(data) : []
      }
      window.listCalls = []
      window.calls = []
      window.__TAURI_INTERNALS__ = {
        invoke: async (cmd, arg) => {
          if (cmd === 'saved_providers') {
            window.legacyLast = arg.legacyLast
            return { providers: [...saved], lastProvider: window.vaultLast, warning: null }
          }
          if (cmd === 'cached_domains') return grouped ? structuredClone(window.catalog) : {}
          if (cmd === 'open_domain') {
            const { provider, domain, name } = arg
            if (!saved.has(provider)) return null
            if (window.broken === provider) throw '记录读取失败'
            if (!zones(provider).some((z) => z.name === name && z.id === domain)) throw '无此域名'
            const records = fixtures(provider, domain)
            active = window.vaultLast = provider
            return { account: { provider, domains: zones(), saved: true }, records }
          }
          if (cmd === 'inspect_domains' || cmd === 'domains') {
            window.listCalls.push(arg.provider)
            if (window.broken === arg.provider) throw '刷新失败'
            if (cmd === 'inspect_domains' && !saved.has(arg.provider)) return null
            if (cmd === 'domains' && active !== arg.provider) throw 'wrong active provider'
            return { domains: zones(arg.provider) }
          }
          if (cmd === 'forget') {
            window.calls.push([cmd, arg.provider])
            saved.delete(arg.provider)
            if (window.vaultLast === arg.provider) window.vaultLast = null
            if (active === arg.provider) active = null
            return
          }
          if (cmd === 'restore' || cmd === 'connect') {
            const { provider } = arg
            window.calls.push([cmd, provider])
            if (cmd === 'restore' && !saved.has(provider)) return null
            if (cmd === 'restore' && authed === 'offline') throw '连接失败'
            if (cmd === 'connect') {
              if (arg.token === 'bad') throw '阿里云 DNS · 签名校验失败'
              if (arg.remember) saved.add(provider)
              else saved.delete(provider)
            }
            window.vaultLast = saved.has(provider) ? provider : null
            active = provider
            return { domains: zones(), saved: saved.has(provider), provider }
          }
          if (cmd === 'records') {
            if (active !== arg.provider) throw 'wrong records provider'
            return fixtures(active, arg.domain)
          }
          if (cmd === 'change') {
            if (arg.provider !== active) throw 'wrong provider for change'
            const c = arg.change
            window.changes.push(c.action)
            if (active === 'porkbun') {
              if (c.action === 'status') throw 'Porkbun status mutation'
              if (arg.domain !== 'example.com') throw 'wrong Porkbun domain'
              window.porkChange = c
              return null
            }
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
  await p.waitForSelector(
    authed === 'offline' ? '.toast.warning' : authed && authed !== 'manual' ? '.item' : '.auth',
  )
  assert.equal(await p.title(), 'DNSHub')
  const brand = authed && authed !== 'manual' ? '.brand' : '.login-brand'
  assert.equal(await p.locator(brand + (brand === '.brand' ? ' strong' : ' h1')).textContent(), 'DNSHub')
  await p.locator(brand + ' img.mark').evaluate((img) => img.decode())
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
  const cards = mobile.p.locator('.table')
  const add = mobile.p.locator('.heading .add')
  const start = await add.boundingBox()
  await cards.evaluate((list) => {
    list.scrollTop = list.scrollHeight - list.clientHeight - 130
  })
  assert.ok(await cards.evaluate((list) => list.scrollTop > 0))
  assert.deepEqual(await add.boundingBox(), start)
  assert.ok(
    await cards.evaluate((list) => {
      const rect = list.getBoundingClientRect()
      const x = 45
      const y = window.innerHeight - 36
      return rect.bottom === window.innerHeight && !!document.elementFromPoint(x, y)?.closest('.item')
    }),
  )
  await mobile.shot('android-floating')
  await add.click()
  await mobile.p.locator('.editor').waitFor()
  assert.equal(await mobile.p.locator('.editor h2').textContent(), '添加记录')
  await mobile.p.locator('.editor [aria-label="关闭"]').click()
  await cards.evaluate((list) => (list.scrollTop = list.scrollHeight))
  const lastCard = await cards.locator('.item').last().boundingBox()
  assert.ok(lastCard.y + lastCard.height <= start.y - 8)
  assert.deepEqual(await add.boundingBox(), start)
  await mobile.shot('android-last')
  await cards.evaluate((list) => (list.scrollTop = 0))
  await mobile.p.locator('.item').nth(1).click()
  await mobile.shot('edit')
  await mobile.p.evaluate(() => window.dispatchEvent(new Event('android-back', { cancelable: true })))
  await mobile.p.locator('.mobile-head button').first().click()
  await mobile.p.locator('nav button').nth(1).click()
  await mobile.p.waitForSelector('.empty')
  const dual = await open('', 390, 780, 'Android', false, false)
  const d = dual.p
  const tab = (key) => d.locator('.provider-tabs button').nth(key)
  const settings = () => d.locator('.mobile-head [aria-label="连接设置"]').click()
  await d.getByPlaceholder('请输入 DNSPod Token').fill('dummy')
  await tab(1).click()
  const secret = d.getByPlaceholder('请输入 AccessKey Secret')
  assert.equal(await secret.inputValue(), '')
  assert.equal(await secret.getAttribute('type'), 'password')
  await dual.shot('ali')
  await d.getByPlaceholder('请输入 AccessKey ID').fill('ExampleId')
  await secret.fill('bad')
  await d.locator('.connect').click()
  await d.waitForSelector('.auth .error')
  await tab(0).click()
  assert.equal(await d.locator('.auth .error').count(), 0)
  await d.getByPlaceholder('请输入 API ID').fill('123')
  await d.getByPlaceholder('请输入 DNSPod Token').fill('dummy')
  await d.locator('.connect').click()
  await settings()
  await tab(1).click()
  await d.getByPlaceholder('请输入 AccessKey ID').fill('ExampleId')
  await secret.fill('dummy')
  await d.locator('.connect').click()
  await d.getByText('sample.example', { exact: true }).first().waitFor({ state: 'attached' })
  await dual.shot('ali-list')
  assert.equal(await d.locator('.item').count(), 2)
  assert.equal(await d.locator('.mobile-provider').textContent(), '阿里云')
  assert.equal(await d.evaluate(() => window.vaultLast), 'aliyun')
  assert.equal(await d.evaluate(() => localStorage.getItem('last-provider')), null)
  assert.ok(!(await d.evaluate(() => JSON.stringify(localStorage).includes('dummy'))))
  await d.locator('.add').click()
  assert.equal(
    await d.locator('.editor select').first().locator('option').filter({ hasText: 'NS' }).count(),
    1,
  )
  await d.keyboard.press('Escape')
  await d.locator('.item').last().click()
  assert.equal(await d.locator('.editor .primary').count(), 0)
  await d.keyboard.press('Escape')
  await d.locator('.item').first().click()
  assert.equal(await d.locator('.editor [max="50"]').inputValue(), '50')
  await d.keyboard.press('Escape')
  await settings()
  await tab(0).click()
  await dual.shot('ali-switch')
  await d.locator('.saved-key').waitFor()
  await d.locator('.connect').click()
  assert.equal(await d.locator('.item').count(), 8)
  await settings()
  await tab(1).click()
  await d.locator('.settings footer .danger').click()
  await d.locator('.question .red').click()
  await secret.waitFor()
  await d.keyboard.press('Escape')
  assert.equal(await d.locator('.item').count(), 8)
  assert.equal(await d.evaluate(() => window.vaultLast), 'dnspod')
  assert.deepEqual(await d.evaluate(() => window.calls), [
    ['connect', 'aliyun'],
    ['connect', 'dnspod'],
    ['connect', 'aliyun'],
    ['restore', 'dnspod'],
    ['forget', 'aliyun'],
  ])
  const restarted = await open('', 1152, 720, 'Windows', true, 'both')
  assert.deepEqual(await restarted.p.evaluate(() => window.calls), [['restore', 'aliyun']])
  assert.equal(await restarted.p.evaluate(() => window.legacyLast), 'dnspod')
  assert.equal(await restarted.p.evaluate(() => localStorage.getItem('last-provider')), null)
  assert.equal(await restarted.p.locator('.item').count(), 2)
  await restarted.p.locator('.account button').click()
  await restarted.p.locator('.provider-tabs button').first().click()
  await restarted.p.locator('.manual-key').click()
  await restarted.p.getByPlaceholder('请输入 API ID').fill('123')
  await restarted.p.getByPlaceholder('请输入 DNSPod Token').fill('dummy')
  await restarted.p.locator('input[type=checkbox]').uncheck()
  await restarted.p.locator('.connect').click()
  assert.equal(await restarted.p.evaluate(() => window.vaultLast), null)
  await restarted.p.locator('.account button').click()
  await restarted.p.locator('.provider-tabs button').nth(1).click()
  await restarted.p.locator('.saved-key').waitFor()
  await restarted.ctx.close()
  const pb = await open('', 1280, 800, 'Windows')
  const b = pb.p
  await b.locator('.account button').click()
  await b.locator('.provider-tabs button').nth(2).click()
  await b.getByPlaceholder('请输入 API Key', { exact: true }).fill('pk1_sb_fixture')
  const sk = b.getByPlaceholder('请输入 Secret API Key')
  assert.equal(await sk.getAttribute('type'), 'password')
  await sk.fill('sk1_sb_dummy')
  await b.locator('.connect').click()
  await b.locator('.pork .item').first().waitFor()
  assert.equal(await b.locator('.toggle,[aria-label="状态筛选"]').count(), 0)
  assert.equal(await b.locator('.item').count(), 4)
  assert.equal(await b.evaluate(() => window.vaultLast), 'porkbun')
  assert.ok(!(await b.evaluate(() => JSON.stringify(localStorage).includes('sk1_'))))
  await pb.shot('pork-win')
  await b.locator('.item').first().click()
  assert.equal(await b.locator('.editor [max="65535"]').inputValue(), '0')
  assert.equal(await b.locator('.editor select').count(), 1)
  await b.locator('.editor [max="65535"]').fill('12')
  await b.locator('.editor .primary').click()
  assert.equal(await b.evaluate(() => window.porkChange.form.mx), 12)
  await b.locator('.add').click()
  await b.locator('.editor select').selectOption('SRV')
  await b.locator('.editor [max="65535"]').fill('0')
  await b.getByPlaceholder('权重 端口 目标主机').fill('1 443 api.example.com')
  await b.locator('.editor .primary').click()
  assert.deepEqual(await b.evaluate(() => [window.porkChange.action, window.porkChange.form.mx]), [
    'create',
    0,
  ])
  await b.locator('nav button[data-provider="porkbun"]').nth(1).click()
  await b
    .locator('.empty')
    .getByText(/API Access/)
    .waitFor()
  assert(await b.locator('.add').isDisabled())
  await b.locator('nav button[data-provider="porkbun"]').nth(2).click()
  await b.locator('.domain-warning').waitFor()
  await b.locator('.account button').click()
  await b.locator('.provider-tabs button').first().click()
  await b.locator('.connect').click()
  await b.locator('.toggle').first().waitFor()
  await b.locator('.account button').click()
  await b.locator('.provider-tabs button').last().click()
  await b.locator('.saved-key').waitFor()
  await b.locator('.connect').click()
  await b.locator('.pork .item').first().waitFor()
  assert.deepEqual((await b.evaluate(() => window.calls)).slice(-2), [
    ['restore', 'dnspod'],
    ['restore', 'porkbun'],
  ])
  for (const w of [820, 960, 1131, 1536]) {
    await b.setViewportSize({ width: w, height: 740 })
    const overflow = await b.evaluate(() =>
      [...document.querySelectorAll('.grid,.titles,.toolbar,.provider-tabs')]
        .filter((x) => x.clientWidth && x.scrollWidth > x.clientWidth + 2)
        .map((x) => x.className),
    )
    assert.deepEqual(overflow, [])
  }
  await pb.ctx.close()
  for (const w of [320, 390]) {
    const phone = await open('', w, w === 320 ? 650 : 820, 'Android', false, false)
    const t = phone.p
    await t.locator('.provider-tabs button').last().click()
    assert.deepEqual(
      await t.evaluate(() =>
        [...document.querySelectorAll('.auth,.provider-tabs,.provider-tabs button')]
          .filter((x) => x.scrollWidth > x.clientWidth + 2)
          .map((x) => x.className),
      ),
      [],
    )
    await phone.shot('pork-login' + w)
    await t.getByPlaceholder('请输入 API Key', { exact: true }).fill('pk1_sb_fixture')
    await t.getByPlaceholder('请输入 Secret API Key').fill('sk1_sb_dummy')
    await t.locator('.connect').click()
    await t.waitForSelector('.pork')
    await phone.shot('pork-list' + w)
    assert.equal(await t.locator('.mobile-provider').innerText(), 'Porkbun')
    assert.equal(await t.locator('.toggle').count(), 0)
    await t.locator('.item .tools').first().click()
    await t.locator('.popover button').nth(1).click()
    await t.locator('.editor textarea').fill('pork note')
    await t.locator('.editor .primary').click()
    await t.locator('.question .primary').click()
    assert.equal(await t.evaluate(() => window.porkChange.remark), 'pork note')
    await t.locator('.item').nth(2).click()
    assert.equal(await t.locator('.editor [max="65535"]').inputValue(), '25')
    await phone.shot('pork-editor' + w)
    await phone.ctx.close()
  }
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
    assert.deepEqual(overflow, [])
    if (overflow.length || w === 1131 || w === 320) await shot('size' + w)
    await p.locator('.item').nth(2).click()
    if (w === 1131 || w === 320) await shot('edit' + w)
    await ctx.close()
  }
  const grouped = await open('', 1320, 832, 'Windows', false, 'grouped')
  const g = grouped.p
  const zone = (provider, name) =>
    g.locator('nav button[data-provider="' + provider + '"]').filter({ hasText: name })
  assert.deepEqual(await g.locator('.provider-separator').allTextContents(), [
    'DNSPod',
    '阿里云 DNS',
    'Porkbun',
  ])
  assert.equal(await g.locator('.domain-heading span').innerText(), '8')
  assert.deepEqual(await g.evaluate(() => window.listCalls), [])
  const search = g.getByPlaceholder('搜索域名')
  await search.fill('QING')
  assert.equal(await g.locator('nav button').count(), 1)
  assert.equal(await g.locator('.provider-separator').innerText(), '阿里云 DNS')
  await zone('aliyun', 'qinghe.cn').click()
  await g.getByRole('heading', { name: 'qinghe.cn' }).waitFor()
  assert.equal(await g.locator('.provider-badge').innerText(), '阿里云 DNS')
  assert.equal(await g.locator('nav button.active').innerText(), 'qinghe.cn')
  assert.equal(await g.locator('.item code').first().innerText(), '203.0.113.18')
  assert.equal(await g.locator('nav button').count(), 8)
  assert.equal(await g.evaluate(() => window.vaultLast), 'aliyun')
  await g.mouse.move(1200, 730)
  await grouped.shot('directory-windows')
  await g.evaluate(() => {
    window.broken = 'porkbun'
  })
  await zone('porkbun', 'orbitlab.dev').click()
  await g.locator('.toast.warning').waitFor()
  assert.equal(await g.locator('.titles h1').innerText(), 'qinghe.cn')
  assert.equal(await g.evaluate(() => window.vaultLast), 'aliyun')
  assert.equal(await g.locator('.item code').first().innerText(), '203.0.113.18')
  await g.evaluate(() => {
    window.catalog.dnspod.push({ id: '4', name: 'new.example' })
  })
  await g.getByLabel('刷新域名', { exact: true }).click()
  await zone('dnspod', 'new.example').waitFor()
  await g.locator('.toast.warning').waitFor()
  assert.deepEqual(await g.evaluate(() => window.listCalls.sort()), ['aliyun', 'dnspod', 'porkbun'])
  assert.match(await g.locator('.toast').innerText(), /Porkbun/)
  assert.equal(await zone('porkbun', 'orbitlab.dev').count(), 1)
  assert.equal(await g.locator('.titles h1').innerText(), 'qinghe.cn')
  await g.evaluate(() => {
    window.broken = null
    window.catalog.porkbun.push({ id: 'qinghe.cn', name: 'qinghe.cn' })
  })
  await g.getByLabel('刷新域名', { exact: true }).click()
  await zone('porkbun', 'qinghe.cn').waitFor()
  await search.fill('qinghe.cn')
  assert.equal(await g.locator('nav button').count(), 2)
  await zone('porkbun', 'qinghe.cn').click()
  await g.locator('.pork .item').first().waitFor()
  assert.equal(await g.locator('nav button.active').count(), 1)
  assert.equal(await g.locator('nav button.active').getAttribute('data-provider'), 'porkbun')
  assert.equal(await g.locator('.provider-badge').innerText(), 'Porkbun')
  assert.equal(await g.locator('.toggle').count(), 0)
  await zone('dnspod', 'example.net').click()
  await g.locator('.empty').waitFor()
  assert.equal(await g.locator('.titles h1').innerText(), 'example.net')
  await zone('dnspod', 'example.com').click()
  await g.locator('.toggle').first().waitFor()
  await g.locator('.account button').click()
  await g.locator('.provider-tabs button').nth(1).click()
  await g.locator('.settings footer .danger').click()
  await g.locator('.question .red').click()
  await g.getByPlaceholder('请输入 AccessKey ID').waitFor()
  await g.keyboard.press('Escape')
  assert.equal(await g.locator('nav button[data-provider="aliyun"]').count(), 0)
  assert.equal(await g.locator('.titles h1').innerText(), 'example.com')
  await grouped.ctx.close()
  for (const mode of ['offline', 'manual']) {
    const guest = await open('', 1200, 800, 'Windows', false, mode)
    const q = guest.p
    if (mode === 'manual') {
      assert.deepEqual(await q.evaluate(() => window.calls), [])
      await q.getByText('查看已缓存的域名').click()
    }
    assert.equal(await q.locator('nav button').count(), 8)
    assert.ok(await q.locator('.add').isDisabled())
    await q.locator('nav button[data-provider="aliyun"]').nth(1).click()
    await q.locator('.item').first().waitFor()
    assert.equal(await q.locator('.titles h1').innerText(), 'qinghe.cn')
    await guest.ctx.close()
  }
  const apple = await open('', 1320, 832, 'Macintosh', true, 'grouped')
  await apple.shot('directory-macos')
  await apple.p.locator('nav button[data-provider="porkbun"]').last().click()
  await apple.p.locator('.pork .item').first().waitFor()
  assert.equal(await apple.p.locator('.titles h1').innerText(), 'pixelnote.io')
  await apple.ctx.close()
  for (const width of [320, 393]) {
    const phone = await open('', width, width === 393 ? 852 : 650, 'Android', false, 'grouped')
    const q = phone.p
    await q.getByLabel('域名列表').click()
    await q.locator('nav button[data-provider="aliyun"]').nth(1).click()
    await q.locator('.mobile-provider').filter({ hasText: '阿里云' }).waitFor()
    assert.equal(await q.locator('.mobile-head button span').innerText(), 'qinghe.cn')
    await q.mouse.move(width - 1, 1)
    await phone.shot('directory-list-' + width)
    await q.getByLabel('域名列表').click()
    await q.mouse.move(width - 1, 1)
    await phone.shot('directory-menu-' + width)
    const dims = await q.locator('nav').evaluate((el) => [el.clientWidth, el.scrollWidth])
    assert.equal(dims[0], dims[1])
    await q.locator('nav button[data-provider="porkbun"]').last().click()
    await q.locator('.pork .item').first().waitFor()
    assert.equal(await q.locator('.mobile-provider').innerText(), 'Porkbun')
    await phone.ctx.close()
  }
  assert.deepEqual(errors, [])
  console.log('UI smoke tests passed')
} finally {
  await browser.close()
  server.httpServer.close()
}
