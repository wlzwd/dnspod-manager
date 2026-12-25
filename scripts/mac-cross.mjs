// Optional cross-build. On macOS, use npm run mac with the native Tauri bundler.
import { execFileSync } from 'node:child_process'
import { readFileSync, writeFileSync, mkdirSync, copyFileSync, readdirSync, chmodSync } from 'node:fs'
import { join } from 'node:path'
import { zipSync } from 'fflate'
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'

const run = (cmd, args) => execFileSync(cmd, args, { stdio: 'inherit' })
const config = JSON.parse(readFileSync('src-tauri/tauri.conf.json', 'utf8'))
const target = 'aarch64-apple-darwin'
const exe = 'dnshub'
const name = config.productName + '.app'
const dest = join('src-tauri', 'target', target, 'release')
const app = join(dest, 'bundle', 'macos', name)
const contents = join(app, 'Contents')
const binary = join(contents, 'MacOS', config.productName)
const version = config.version
const id = config.identifier
const signer = process.env.RCODESIGN || 'rcodesign'

run(process.execPath, ['node_modules/vue-tsc/bin/vue-tsc.js', '--noEmit'])
run(process.execPath, ['node_modules/vite/bin/vite.js', 'build'])
process.env.MACOSX_DEPLOYMENT_TARGET = config.bundle.macOS.minimumSystemVersion
run('cargo', [
  'portable',
  'build',
  '--release',
  '--locked',
  '--target',
  target,
  '--manifest-path',
  'src-tauri/Cargo.toml',
  '--features',
  'custom-protocol',
  '--bin',
  exe,
])
for (const folder of ['Resources', 'MacOS']) mkdirSync(join(contents, folder), { recursive: true })
copyFileSync(join(dest, exe), binary)
chmodSync(binary, 0o755)
copyFileSync('src-tauri/icons/icon.icns', join(contents, 'Resources', 'icon.icns'))
writeFileSync(
  join(contents, 'Info.plist'),
  `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleDevelopmentRegion</key><string>zh_CN</string>
<key>CFBundleDisplayName</key><string>${config.productName}</string>
<key>CFBundleExecutable</key><string>${config.productName}</string>
<key>CFBundleIconFile</key><string>icon.icns</string>
<key>CFBundleIdentifier</key><string>${id}</string>
<key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
<key>CFBundleName</key><string>${config.productName}</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>${version}</string>
<key>CFBundleVersion</key><string>${version}</string>
<key>LSMinimumSystemVersion</key><string>${config.bundle.macOS.minimumSystemVersion}</string>
<key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSPrincipalClass</key><string>NSApplication</string>
</dict></plist>`,
)
run(signer, ['sign', '--timestamp-url', 'none', app])
// rcodesign verify expects a CMS certificate, absent with ad-hoc signing.
// Verify the ARM64 header and every sealed page, special slot, and resource.
function checkApp() {
  const bytes = readFileSync(binary)
  assert.equal(bytes.readUInt32LE(0), 0xfeedfacf)
  assert.equal(bytes.readUInt32LE(4), 0x0100000c)
  assert.equal(bytes.readUInt32LE(12), 2)
  const sha256 = (x) => createHash('sha256').update(x).digest()
  let sig = 0
  for (let p = 32, i = 0; i < bytes.readUInt32LE(16); i++) {
    if (bytes.readUInt32LE(p) === 0x1d) sig = bytes.readUInt32LE(p + 8)
    p += bytes.readUInt32LE(p + 4)
  }
  assert.ok(sig > 0)
  const superBlob = bytes.subarray(sig)
  assert.equal(superBlob.readUInt32BE(0), 0xfade0cc0)
  const slots = new Map()
  for (let i = 0; i < superBlob.readUInt32BE(8); i++) {
    const p = superBlob.readUInt32BE(16 + i * 8)
    slots.set(
      superBlob.readUInt32BE(12 + i * 8),
      superBlob.subarray(p, p + superBlob.readUInt32BE(p + 4)),
    )
  }
  const cd = slots.get(0)
  assert.equal(cd.readUInt32BE(0), 0xfade0c02)
  assert.ok(cd.readUInt32BE(12) & 2)
  const hashes = cd.readUInt32BE(16)
  const ident = cd.readUInt32BE(20)
  assert.equal(cd.toString('utf8', ident, cd.indexOf(0, ident)), id)
  const pages = cd.readUInt32BE(28)
  assert.equal(cd.readUInt32BE(32), sig)
  assert.equal(cd[36], 32)
  assert.equal(cd[37], 2)
  const block = 2 ** cd[39]
  assert.equal(pages, Math.ceil(sig / block))
  function verifySlot(n, data) {
    const start = hashes + n * 32
    assert.ok(
      sha256(data).equals(cd.subarray(start, start + 32)),
      'Mismatched code signature hash for slot ' + n,
    )
  }
  for (let i = 0; i < pages; i++)
    verifySlot(i, bytes.subarray(i * block, Math.min(sig, (i + 1) * block)))
  const resources = readFileSync(join(contents, '_CodeSignature', 'CodeResources'))
  verifySlot(-1, readFileSync(join(contents, 'Info.plist')))
  verifySlot(-2, slots.get(2))
  verifySlot(-3, resources)
  assert.ok(
    resources
      .toString()
      .replace(/\s/g, '')
      .includes(sha256(readFileSync(join(contents, 'Resources', 'icon.icns'))).toString('base64')),
  )
  console.log('Verified ad-hoc signature hashes for', pages, 'pages and all bundle resources')
}
checkApp()
const files = {}
function add(dir, prefix) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name)
    const key = prefix + '/' + entry.name
    if (entry.isDirectory()) add(path, key)
    else if (entry.isFile())
      files[key] = [
        readFileSync(path),
        { os: 3, attrs: ((path === binary ? 0o100755 : 0o100644) << 16) >>> 0 },
      ]
  }
}
add(app, name)
mkdirSync('release', { recursive: true })
const archive = 'release/DNSHub-' + version + '-macOS-arm64.zip'
writeFileSync(archive, zipSync(files, { level: 8 }))
console.log(archive)
