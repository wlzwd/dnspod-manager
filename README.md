# DNSPod 管理器 2.0.0

Rust + Tauri 2 客户端，界面使用 Vue 3、TypeScript 和 Vite。Windows、macOS 与 Android 共用 Rust 业务逻辑。Android 另有一个 Kotlin 插件负责 Android Keystore 和原生窗口适配。

## 下载与启动

| 平台 | 下载 | 使用方法 |
| --- | --- | --- |
| Windows x64 | [绿色版 EXE](https://github.com/wlzwd/dnspod-manager/releases/download/v2.0.0/DNSPod-Manager-2.0.0-windows-x64.exe) | 直接运行，依赖系统 WebView2，无需 Python 或 Node。 |
| macOS ARM64 | [应用 ZIP](https://github.com/wlzwd/dnspod-manager/releases/download/v2.0.0/DNSPod-Manager-2.0.0-macOS-arm64.zip) | 在 Mac 上解压，打开 `DNSPod Manager.app`。仅有本地签名，未经 Apple 公证。 |
| Android arm64-v8a | [签名 APK](https://github.com/wlzwd/dnspod-manager/releases/download/v2.0.0/DNSPod-Manager-2.0.0-android-arm64-v8a.apk) | 最低 Android 7.0（API 24），建议更新 Android System WebView。 |

[发布说明](https://github.com/wlzwd/dnspod-manager/releases/tag/v2.0.0) · [SHA-256 校验文件](https://github.com/wlzwd/dnspod-manager/releases/download/v2.0.0/SHA256SUMS.txt) · [旧版 Python 源码](https://github.com/wlzwd/dnspod-manager/tree/4312ea4266121d84d116e3e2776bba23e3701ab9)

## 如何使用

首次连接使用 DNSPod 传统 API 的 **数字 ID 和 Token**。只在本机客户端输入，勾选“记住凭据并自动连接”后，成功登录才会保存。请使用传统 API 支持的主账号，详见 [DNSPod 记录列表接口](https://docs.dnspod.cn/api/record-list/)。

- 可在侧栏搜索或刷新域名。手机点域名或菜单切换。
- 记录列表支持按主机、记录值、备注、记录 ID 或线路检索，也能按类型和启用状态筛选。列表会自动请求后续分页。
- 点击行或卡片打开详情，可复制记录 ID。支持 A、AAAA、CNAME、MX、TXT、SRV、CAA。默认 TTL 为 600 秒，线路下拉框提供默认线路和当前域名已用线路。MX 优先级为 1–20。
- 修改记录会保留原有的启用状态。切换启停、删除、修改已有备注均需确认。清空备注后保存即可删除备注。
- DNSPod 的记录和备注分两次提交。如提示备注失败，先核对已保存的记录，再单独补备注。若写入时网络超时，请刷新并核对结果，避免重复创建。
- 核心 NS 记录显示锁标记，Rust 端也会拒绝其编辑、删除、启停和备注修改。
- 连接设置内可切换深色、浅色和跟随系统，更换账号、清除凭据或打开原作者的 GitHub 页面。

## 凭据位置

文件名为 `dnspod.credentials`。Windows 优先写在 EXE 同目录，macOS 优先写在 .app 旁边，目录不可写时尝试当前用户的应用数据目录并提示。Android 使用应用私有目录。Windows 使用当前用户的 DPAPI，macOS 使用钥匙串保存 AES-GCM 密钥，Android 使用 Keystore。

凭据绑定系统用户或设备，移动到另一台设备通常需要重新连接。在 OneDrive 中运行会使加密文件可能被同步。请勿将凭据文件或 Android 签名材料放进源码仓库、分享包或日志。要清除凭据，在连接设置中点“断开并清除凭据”。自动连接失败时也可以在登录页清除。

## 构建

安装 Node.js、Rust stable 及 [Tauri 2 平台依赖](https://v2.tauri.app/start/prerequisites/)。保留 package-lock.json 和 src-tauri/Cargo.lock。在根目录运行 `npm ci`，开发使用 `npm run tauri -- dev`。直接用普通浏览器打开 Vite 页面不具备 Tauri 后端。

正式维护和分发前，请按照 [DNSPod API 开发规范](https://docs.dnspod.cn/api/api-development-specification/) 将构建环境变量 `DNSPOD_CONTACT` 设为维护者联系邮箱。未设置时沿用旧工程的占位邮箱。此变量只用于 HTTP User-Agent，不放入 Token。

| 命令 | 结果 |
| --- | --- |
| `npm run build` | 类型检查及前端构建 |
| `npm run windows` | Windows MSVC x64 绿色版，位于 src-tauri/target/x86_64-pc-windows-msvc/release/dnspod-manager.exe |
| `npm run mac` | 在 Mac 上使用 Apple 工具链生成 src-tauri/target/aarch64-apple-darwin/release/bundle/macos/ 下的 .app |
| `npm run mac:cross` | 使用 cargo-portable 和 rcodesign 交叉编译 Apple Silicon 应用，校验并生成保留执行权限的 ZIP |
| `npm run android` | 生成仅包含 ARM64 的未签名发布 APK |
| `npm run test:rust` | Rust 单元测试 |
| `npm run test:ui` | 在已构建的 dist 上使用本机 Edge 无头测试。可用 TEST_BROWSER 指定已安装的 Chrome 通道 |

### macOS

安装 `aarch64-apple-darwin` Rust 目标。交叉构建使用 [cargo-portable](https://github.com/messense/cargo-portable) 0.11.1 和 [rcodesign](https://github.com/indygreg/apple-platform-rs) 0.29.0。两个可执行文件需在 PATH 中，或用 RCODESIGN 指定签名工具。此版本使用本地 ad-hoc 签名，未经 Apple Developer ID 签名和公证，macOS 可能提示无法验证开发者。正式对外分发时需另行配置开发者签名和公证。可在 Mac 上运行 `codesign --verify --strict --verbose=2 "DNSPod Manager.app"` 复核。

### Android

本次使用 JDK 21、Android SDK 36、Build Tools 36.0.0、NDK 28.2.13676358 和 `aarch64-linux-android` Rust 目标。设置 JAVA_HOME、ANDROID_HOME、NDK_HOME。项目已包含 Android 工程和自定义插件，无须重新初始化。

在 Windows PowerShell 7 中先运行 `npm run android`，再运行 `./scripts/sign-android.ps1`。脚本第一次运行会生成专用签名密钥，后续会复用密钥，并通过 apksigner 和 zipalign 校验。原始 APK 在 `src-tauri/gen/android/app/build/outputs/apk/universal/release/`，签名版在 `release/`。虽然 Gradle 变体名称是 universal，本次只构建了 arm64-v8a。

签名文件在 `%LOCALAPPDATA%\DNSPodManager\Signing`。请在本机同一 Windows 账户下妥善保留 .p12 和 password.dpapi，后者由当前 Windows 用户保护。迁移签名环境前需由该用户安全导出密钥及其口令。丢失原签名将影响覆盖安装升级。

## 验证范围

本次在 Windows 上实际启动 EXE，验证了首次登录页、窗口控制、Rust 命令通道和未连接保护。Rust 测试覆盖凭据往返与篡改、分页、表单、线路、禁用状态和 NS 保护。前端测试使用模拟数据，覆盖增删改、备注、筛选、启停、清除凭据、域名切换和不同窗口尺寸。

Android arm64-v8a 安装包已通过实机验证，同时通过了包名、ABI、对齐和 v2/v3 签名检查。

macOS ARM64 已完成交叉编译，检查了 Mach-O 架构、代码页、资源哈希和归档权限，尚未在 Mac 上实机验证。
