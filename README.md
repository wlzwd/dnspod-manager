# DNSHub

DNSHub 可在 **Windows、macOS 和 Android** 上管理 DNS 解析记录，支持 **DNSPod、阿里云 DNS 和 Porkbun**。在“我的域名”里搜索并点击域名，就能用已保存的凭据连接对应服务商，查看和修改最新解析记录。

## 下载 2.2.5

| 平台 | 下载 | 安装与运行 |
| --- | --- | --- |
| Windows x64 | [绿色版 EXE](https://github.com/wlzwd/DNSHub/releases/download/v2.2.5/DNSHub-2.2.5-windows-x64.exe) | 直接运行，需要 WebView2。已通过实机验证。 |
| Android arm64-v8a | [签名 APK](https://github.com/wlzwd/DNSHub/releases/download/v2.2.5/DNSHub-2.2.5-android-arm64-v8a.apk) | Android 7.0 及以上。可覆盖安装 DNSHub 2.2.0，已通过实机验证。 |
| macOS Apple Silicon | [应用 ZIP](https://github.com/wlzwd/DNSHub/releases/download/v2.2.5/DNSHub-2.2.5-macOS-arm64.zip) | 在 Mac 上解压后打开 `DNSHub.app`。使用本地签名，未经 Apple 公证，尚未实机验证。 |

[发布说明](https://github.com/wlzwd/DNSHub/releases/tag/v2.2.5) · [SHA-256 校验文件](https://github.com/wlzwd/DNSHub/releases/download/v2.2.5/SHA256SUMS.txt) · [历史版本](https://github.com/wlzwd/DNSHub/releases) · [从旧版升级](#从旧版升级)

## 界面预览

以下截图使用 2.2.5 的示例数据，展示同一个域名在电脑和手机上的管理界面。

### Windows

![Windows 主界面，左侧按服务商分组列出域名，右侧显示选中域名的解析记录](docs/screenshots/windows.png)

### Android

| 我的域名 | 解析记录 |
| :---: | :---: |
| <img src="docs/screenshots/android-domains.png" alt="Android 侧栏按 DNSPod、阿里云 DNS 和 Porkbun 分组显示域名" width="320"> | <img src="docs/screenshots/android-records.png" alt="Android 解析记录卡片及右下角的悬浮添加记录按钮" width="320"> |

## 更新记录

### 2.2.5

- **“我的域名”支持跨服务商搜索**，侧栏用灰色分隔线和服务商名称区分各组。同名域名按服务商分别显示，主列表标题旁标明当前服务商。
- **点击其他服务商的域名**，DNSHub 会使用对应凭据登录，确认域名仍可访问并读取记录后才切换。若登录或读取失败，原连接和记录列表仍可使用。
- 启动时优先显示**本地加密缓存**的域名。在侧栏可以一键刷新所有已保存账号的域名。某家刷新失败时，保留该组缓存，其他服务商继续更新。解析记录按需从服务商获取。
- **Android 的“添加记录”按钮**悬浮在右下角，滚动时卡片从按钮后方经过。滚到底时，最后一条记录能完整显示在按钮上方。

### 2.2.0

- 新增 Porkbun，支持域名列表、解析记录增删改查和备注管理。未启用 API Access 的域名显示锁标记。
- 应用从 DNSPod 管理器更名为 DNSHub，更新图标与三端应用标识。桌面端自动迁移旧凭据，Android 更名前后的应用可并存。

### 2.1.0

- 新增阿里云云解析 DNS，支持在连接设置中切换服务商。
- 多家服务商的凭据分别加密后保存在同一个 `dns.credentials` 文件中。桌面端改用系统应用数据目录，兼容程序旁的旧凭据文件。

### 2.0.0

- 从 Python 迁移至 Rust 和 Tauri 2，推出 Windows 绿色版、macOS Apple Silicon 应用和 Android 安装包，支持 DNSPod 传统 API。

## 使用指南

DNSHub 管理接入上述服务商的公网权威 DNS 记录。域名注册、过户、续费和内网解析不在管理范围内。

### 跨服务商管理域名

1. 首次连接时选择服务商并勾选“记住凭据并自动连接”。电脑点击左下角的“连接设置”，手机点击右上角齿轮，可以继续添加其他服务商。
2. “我的域名”按 DNSPod、阿里云 DNS、Porkbun 分组。搜索框同时匹配三组域名。手机点击左上角菜单或域名打开侧栏。同名域名会分别列在所属服务商下。
3. 点击其他服务商下的域名，DNSHub 会用本机保存的凭据连接，核对最新域名列表，再获取解析记录。成功后切换主列表及自动连接偏好。目标账号登录失败、域名已失效或无法读取记录时，保留原连接。修改前可核对域名旁的服务商标签。
4. 侧栏“我的域名”旁的刷新按钮更新所有已保存账号和当前临时连接的域名列表。个别服务商失败时会保留该组缓存并提示。主列表的刷新按钮用于更新当前域名的解析记录。
5. 启动时优先显示本机域名目录，有自动登录偏好时连接上次使用的服务商。首次升级会在成功连接后补齐其他已保存账号的域名。若自动连接失败，仍可从缓存列表选择其他服务商。手动登录模式可以点击“查看已缓存的域名”。

### 账号设置

- **DNSPod** 使用传统 API 的数字 ID 和 Token。桌面端可迁移旧版保存的凭据。账号要求见 [DNSPod 记录列表接口](https://docs.dnspod.cn/api/record-list/)。
- **阿里云 DNS** 使用阿里云 RAM 用户的 AccessKey ID 和 AccessKey Secret。建议使用专用 RAM 用户，只授予所需的解析权限。请勿在聊天或工单中粘贴密钥。应用直接向 `alidns.aliyuncs.com` 发起 HTTPS 请求，使用 [ACS3 请求签名](https://help.aliyun.com/zh/sdk/product-overview/v3-request-structure-and-signature)。如果签名失败，请核对凭据和设备时间。
- **Porkbun** 使用 API Key 和 Secret API Key。请先在域名管理页面给目标域名开启 API Access。
- 勾选“记住凭据并自动连接”，连接成功后才保存。每家服务商各保留一组凭据。下次启动自动连接上一次选用的已保存账号。在其他服务商的选项卡中点击“使用已保存的凭据连接”即可切换。更换连接失败时，原会话仍可使用。
- 不勾选记住凭据并成功连接后，本机该服务商原有的凭据会被清除，下次启动不自动连接。断开、清除或更换其中一家的凭据不会删除其他服务商的密钥，也不会更改解析记录。

### Porkbun 接入方法

1. 在 [Porkbun API 页面](https://porkbun.com/account/api)创建密钥。只查看记录时授予读取权限，增删改记录还需 DNS 管理权限。可以限定可操作的域名和来源 IP。详见 [Porkbun 官方入门指南](https://kb.porkbun.com/article/307-getting-started-porkbun-api)。
2. 打开 Domain Management，进入目标域名的 Details，开启 API Access。客户端会在未授权的域名前显示锁图标。开启权限后刷新域名列表。受限密钥可能只返回授权范围内的域名。
3. 在客户端选择 Porkbun，填入同一组 API Key（`pk1_` 开头）和 Secret API Key（`sk1_` 开头）。只在客户端输入真实密钥。请求由 Rust 直接通过 HTTPS 发送到 `api.porkbun.com`。
4. 主机记录填 `@` 表示根域名，填 `www` 表示子域名，填 `*` 表示通配符。可添加、查询、修改、删除解析记录或单独编辑备注。更改按记录 ID 提交，同名同类型的其他记录不会被批量替换。

Porkbun 支持 A、AAAA、CNAME、MX、TXT、SRV、CAA、ALIAS、NS、TLSA、SSHFP、HTTPS、SVCB、DS、SMIMEA 和 OPENPGPKEY。MX 和 SRV 的优先级单独填写，允许为 0。SRV 记录值按“权重 端口 目标主机”填写。默认 TTL 为 600 秒，最低值以账号设置为准。

[Porkbun v3 API](https://porkbun.com/api/json/v3/documentation/interactive) 没有单条记录启停和解析线路选项，因此界面隐藏相关控件。若域名由其他 DNS 服务商托管，修改 Porkbun 记录可能不会影响公网解析，请确认权威 DNS。

### 阿里云 RAM 权限

参照[阿里云身份管理建议](https://help.aliyun.com/zh/dns/identity-management-dns)按需授权。只读账号只需要前两项操作。各操作可授权的资源范围以对应接口的“授权信息”为准，域名列表查询需要全部资源范围。授权前请核对目标域名。

| 用途 | RAM 操作 |
| --- | --- |
| 查看域名 | [`alidns:DescribeDomains`](https://help.aliyun.com/zh/dns/api-alidns-2015-01-09-describedomains) |
| 查看解析 | [`alidns:DescribeDomainRecords`](https://help.aliyun.com/zh/dns/api-alidns-2015-01-09-describedomainrecords) |
| 添加记录 | [`alidns:AddDomainRecord`](https://help.aliyun.com/zh/dns/api-alidns-2015-01-09-adddomainrecord) |
| 修改记录 | [`alidns:UpdateDomainRecord`](https://help.aliyun.com/zh/dns/api-alidns-2015-01-09-updatedomainrecord) |
| 启用或停用 | [`alidns:SetDomainRecordStatus`](https://help.aliyun.com/zh/dns/api-alidns-2015-01-09-setdomainrecordstatus) |
| 修改或清除备注 | [`alidns:UpdateDomainRecordRemark`](https://help.aliyun.com/zh/dns/api-alidns-2015-01-09-updatedomainrecordremark) |
| 删除记录 | [`alidns:DeleteDomainRecord`](https://help.aliyun.com/zh/dns/api-alidns-2015-01-09-deletedomainrecord) |

## 解析管理

- 可在侧栏搜索或刷新域名。手机点域名或菜单切换。
- 记录列表支持按主机、记录值、备注、记录 ID 或线路检索，也能按类型筛选。DNSPod 和阿里云还可按启用状态筛选。列表会自动请求后续分页。
- 点击行或卡片打开详情，可复制记录 ID。支持 A、AAAA、CNAME、MX、TXT、SRV、CAA。默认 TTL 为 600 秒。DNSPod 和阿里云的线路下拉框提供默认线路和当前域名已用线路。DNSPod 的 MX 优先级为 1–20，阿里云为 1–50。阿里云还可添加用于子域委派的 NS 记录。
- 修改记录会保留原有的启用状态。切换启停、删除、修改已有备注均需确认。清空备注后保存即可删除备注。
- Porkbun 可以在一次请求中保存记录和备注。DNSPod 和阿里云的记录和备注分两次提交。如提示备注失败，先核对已保存的记录，再单独补备注。若写入时网络超时，请刷新并核对结果，避免重复创建。
- 核心 NS 记录和阿里云返回的锁定记录显示锁标记，Rust 端也会拒绝其编辑、删除、启停和备注修改。
- 连接设置内可切换深色、浅色和跟随系统，更换账号、清除凭据或打开 DNSHub 的 GitHub 仓库。

## 凭据位置

DNSPod、阿里云和 Porkbun 共用一个 `dns.credentials` 文件。每个账号的 ID 与密钥作为一组独立加密。文件中可见格式版本、服务商名称和上次自动连接的选择。Windows 使用当前用户的 DPAPI，macOS 使用钥匙串保存 AES-GCM 密钥，Android 使用 Keystore。更换或清除其中一家的凭据会保留其他服务商的密文。正常情况下清除最后一个账号后会移除空文件。

凭据统一保存在当前系统用户的应用数据目录。在同一台电脑上使用原系统账户时，移动 EXE 或 .app 后仍可使用已保存的凭据。应用数据目录不可写时会提示保存失败，程序不会在 EXE 或 .app 旁新建凭据文件。

| 平台 | 存储位置 |
| --- | --- |
| Windows | `%LOCALAPPDATA%\com.wlzwd.dnshub\dns.credentials` |
| macOS | `~/Library/Application Support/com.wlzwd.dnshub/dns.credentials` |
| Android | 应用私有数据目录中的 `dns.credentials` |

同一目录中的 `dns.domains` 是独立加密的域名缓存。它保存域名、编号、权限标记及用于匹配本机凭据密文的摘要，不保存解析记录和 API 密钥。更换凭据时原缓存失效，清除账号时同步移除该组域名。临时连接的域名只在当前会话显示。缓存损坏或丢失时可通过刷新重建。

### 从旧版升级

DNSHub 的应用标识为 `com.wlzwd.dnshub`。从 DNSHub 2.2.0 升级时，桌面端可直接替换程序，Android 可使用相同发布证书签名的 APK 覆盖安装。更名前的 Android 应用使用不同包名，Android 版 DNSHub 无法读取其私有数据。请先在 DNSHub 中连接并确认账号可用，再自行决定是否卸载旧应用。

桌面端迁移步骤如下。

1. 退出旧程序。DNSHub 会自动检查旧标识 `com.wlzwd.dnspodmanager` 对应的应用数据目录。若凭据仍存在旧 EXE 或 .app 旁，请将新程序放到 `dns.credentials` 或更早的 `dnspod.credentials`、`alidns.credentials` 旁启动一次。macOS 可能提示授权读取旧钥匙串。
2. 启动时程序检查旧文件，验证各条密文，沿用自动连接偏好。若系统目录已有单文件，优先保留其中的账号和偏好，只补充缺少的服务商。
3. 新文件写入系统目录后，程序会回读校验，并确认旧文件未被改动。只有旧文件中的所有账号均已验证并保存，才会清理该文件。迁移成功后可以移动桌面程序。

如果旧文件无法解密、与已存账号冲突、目录不可写或旧文件无法清理，程序会保留相关旧文件并提示。请保留这些文件，检查权限并确认所需账号可用。清除账号时，如果仍有冲突或只读旧文件，程序会保留该服务商的忽略标记，避免下次启动再次导入。标记不包含密钥。若系统目录中的文件损坏或版本不兼容，程序会停止迁移，请先备份再处理。

删除桌面程序不会一并删除应用数据。要清除凭据，请在连接设置中点“断开并清除凭据”。自动连接失败时也可以在登录页清除。凭据绑定系统用户或设备，换设备后通常需要重新连接。请勿将凭据文件或 Android 签名材料放进源码仓库、分享包或日志。

## 构建

项目使用 Rust、Tauri 2、Vue 3、TypeScript 和 Vite。三个平台共用 Rust 业务逻辑，Android 的 Kotlin 插件负责 Keystore 和原生窗口适配。

安装 Node.js、Rust stable 及 [Tauri 2 平台依赖](https://v2.tauri.app/start/prerequisites/)。保留 package-lock.json 和 src-tauri/Cargo.lock。在根目录运行 `npm ci`，开发使用 `npm run tauri -- dev`。直接用普通浏览器打开 Vite 页面不具备 Tauri 后端。

正式维护和分发前，请按照 [DNSPod API 开发规范](https://docs.dnspod.cn/api/api-development-specification/) 将构建环境变量 `DNSHUB_CONTACT` 设为维护者联系邮箱。未设置时沿用旧工程的占位邮箱。此变量只用于 HTTP User-Agent，不放入 Token。

| 命令 | 结果 |
| --- | --- |
| `npm run build` | 类型检查及前端构建 |
| `npm run icons` | 从 src/mark.svg 和 src/android-foreground.svg 更新应用图标 |
| `npm run windows` | Windows MSVC x64 绿色版，位于 src-tauri/target/x86_64-pc-windows-msvc/release/DNSHub.exe |
| `npm run mac` | 在 Mac 上使用 Apple 工具链生成 src-tauri/target/aarch64-apple-darwin/release/bundle/macos/ 下的 .app |
| `npm run mac:cross` | 使用 cargo-portable 和 rcodesign 交叉编译 Apple Silicon 应用，校验并生成保留执行权限的 ZIP |
| `npm run android` | 生成仅包含 ARM64 的未签名发布 APK |
| `npm run test:rust` | Rust 单元测试 |
| `npm run test:ui` | 在已构建的 dist 上使用本机 Edge 无头测试。可用 TEST_BROWSER 指定已安装的 Chrome 通道 |

### macOS 构建

安装 `aarch64-apple-darwin` Rust 目标。交叉构建使用 [cargo-portable](https://github.com/messense/cargo-portable) 0.11.1 和 [rcodesign](https://github.com/indygreg/apple-platform-rs) 0.29.0。两个可执行文件需在 PATH 中，或用 RCODESIGN 指定签名工具。此版本使用本地 ad-hoc 签名，未经 Apple Developer ID 签名和公证，macOS 可能提示无法验证开发者。正式对外分发时需另行配置开发者签名和公证。可在 Mac 上运行 `codesign --verify --strict --verbose=2 "DNSHub.app"` 复核。

### Android 构建与签名

本次使用 JDK 21、Android SDK 36、Build Tools 36.0.0、NDK 28.2.13676358 和 `aarch64-linux-android` Rust 目标。设置 JAVA_HOME、ANDROID_HOME、NDK_HOME。项目已包含 Android 工程和自定义插件，无须重新初始化。

在 Windows PowerShell 7 中先运行 `npm run android`，再运行 `./scripts/sign-android.ps1`。脚本第一次运行会生成专用签名密钥，后续会复用密钥，并通过 apksigner 和 zipalign 校验。原始 APK 在 `src-tauri/gen/android/app/build/outputs/apk/universal/release/`，签名版在 `release/`。虽然 Gradle 变体名称是 universal，本次只构建了 arm64-v8a。

签名文件在 `%LOCALAPPDATA%\DNSHub\Signing`。请在本机同一 Windows 账户下妥善保留 .p12 和 password.dpapi，后者由当前 Windows 用户保护。迁移签名环境前需由该用户安全导出密钥及其口令。丢失原签名将影响覆盖安装升级。

## 验证范围

- **Windows x64** 和 **Android arm64-v8a** 已通过 2.2.5 实机验证。Android 安装包还校验了包名、架构、对齐及 v2/v3 签名，签名证书与 DNSHub 2.2.0 一致。
- **macOS ARM64** 已交叉编译并检查 Mach-O 架构、本地签名、资源哈希和 ZIP 内的执行权限，尚未在 Mac 上实机验证。
- **45 项 Rust 测试**全部通过，覆盖凭据迁移、缓存隔离、服务商响应、权限与记录保护等。界面测试使用模拟数据，覆盖跨服务商搜索、同名域名、切换失败、部分刷新失败、解析记录操作、深色模式、横屏和小屏手势。Windows 还使用独立测试目录验证了加密域名缓存恢复和清除。
