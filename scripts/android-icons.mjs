// Tauri writes to the Gradle project when it exists. Mirror those assets in icons/.
import { cpSync, readdirSync, writeFileSync } from 'node:fs'
const icons = 'src-tauri/icons/android'
const res = 'src-tauri/gen/android/app/src/main/res'
writeFileSync(
  res + '/values/ic_launcher_background.xml',
  '<?xml version="1.0" encoding="utf-8"?>\n<resources>\n  <color name="ic_launcher_background">#305FFF</color>\n</resources>\n',
)
for (const name of readdirSync(res).filter((n) => n.startsWith('mipmap-'))) {
  cpSync(res + '/' + name, icons + '/' + name, { recursive: true })
}
cpSync(res + '/values/ic_launcher_background.xml', icons + '/values/ic_launcher_background.xml')
