# NewKK · Vue Desktop

基于 **Vue 3 + Tauri 2** 的桌面内容聚合客户端。Rust 后端内嵌共享核心（`core/park-*`：QuickJS 插件运行时、站点插件协议、隔离网络、图片管线、SQLite 书库与进度、下载调度、订阅、词包等），前端页面全部使用 Vue 3 重写，采用深色「午夜影院」视觉体系。

> **18+** 仅限成年人在当地法律允许的范围内使用。内容全部来自第三方站点，本应用不托管原站内容。

---

## 功能概览

### 浏览与检索

- **发现页**：精选 Hero 轮播、继续观看、分类筛选、每站点推荐货架（懒加载 + 出错重试）、全部站点快速入口。
- **跨站聚合搜索**：并发搜索多个站点（可自定义站点集合并持久化）、按站点 Tab 切换、单站加载更多、粘贴链接 / 番号直达作品、搜索历史。
- **站点浏览**：站点信息头图、Feed 标签切换、插件动态筛选选项、站内搜索与筛选、分页加载、登录站点账号、错误重试。
- **排行榜**：自动收集各插件声明的榜单（站点榜 / 市场榜），支持静态与动态（`rankingOptions`）筛选、分页、站内搜索与原站链接。

### 作品、阅读与播放

- **作品详情**：模糊封面背景、海报、元数据、分组标签（点击即按标签搜索）、简介、相关推荐 / 系列 / 其他版本、章节目录、续读进度、收藏夹归类、下载、原站页面跳转；图文正文内联渲染。
- **漫画 / 图集阅读器**：条漫滚动、单页、双页、双页（日漫从右到左）四种模式；自动隐藏工具栏；键盘翻页；进度滑块；预加载；裁剪白边；进度保存与恢复；离线优先；章节切换。
- **小说阅读器**：纸张 / 白色 / 护眼绿 / 夜间 / 跟随系统五种主题，字号与行距调节，段落进度保存与恢复，章节切换。
- **视频播放器**：自定义控制条（播放 / 音量 / 进度缓冲 / 倍速 / 线路切换 / 分集抽屉 / 全屏），HLS（hls.js）与直链 MP4，续播提示、记忆倍速、自动下一集、进度保存、离线优先；右上角提供「下载」按钮，可按当前集与当前线路快速入队下载。
- **离线下载**：后台调度线程扫描书库任务并执行下载；下载页展示进度、大小、章节完成数，支持暂停 / 继续 / 删除；完成后优先离线播放 / 阅读，并自动清理已重封装为 MP4 的 TS 分片。

### 书库与个性化

- **收藏**：收藏夹（新建 / 重命名 / 排序 / 删除）、收藏到收藏夹、多收藏夹编辑、网格 / 列表视图、最近阅读排序、进度显示。
- **历史**：按 今天 / 昨天 / 最近 7 天 / 更早 分组，进度与时间显示，单项移除与清空。
- **订阅**：按站点与维度添加订阅，一键检查更新，更新动态时间线（未读标记、全部已读、清空、点击直达作品）。
- **站点管理**：站点搜索与多维筛选、启用 / 停用、上移 / 下移排序、站点账号登录 / 退出、插件选项表单、清除 Cookie。
- **设置**：外观（深 / 浅 / 跟随系统、6 种强调色、语言、列数、封面模糊、侧栏）、阅读与播放默认项、内容屏蔽规则（`namespace:` / `tag:` / `title:` / `regex:`）、下载目录与并发、备用 DNS、已装词包管理、密码加密备份与恢复、存储占用统计与清理、关于页。
- **命令面板**：`Ctrl/⌘ + K` 快速跳转页面、历史搜索、识别链接 / 番号直达作品。

---

## 技术架构

```
NewKK/
├── assets/                      内嵌资源（由 include_dir! 编译进二进制）
│   ├── sources/                 站点插件（102 个官方插件 + index.json）
│   ├── runtime/                 park_runtime.js 与 park_polyfills.js
│   ├── i18n/                    共享八语言界面词条
│   ├── public-contract.json     公共协议清单
│   ├── search/TSCharacters.txt  简繁转换表
│   └── block-vocabulary.json    内容屏蔽预设词库
├── core/                        内嵌 Rust 核心（独立 Cargo workspace）
│   ├── park-domain/             协议、设置校验、屏蔽规则、语言包
│   ├── park-storage/            SQLite 书库 / 进度 / 下载任务 / 备份 / 插件注册
│   ├── park-net/                隔离网络、系统代理、TLS、Cookie 分区
│   ├── park-runtime/            QuickJS 插件引擎与宿主能力
│   ├── park-media/              图片管线、下载器、HLS 解析与重封装
│   └── park-ffi/                面向宿主的统一服务层（SourceService / ProgressStore）
├── src/                         Vue 3 前端（Composition API + <script setup>）
│   ├── api.ts                   Tauri invoke 封装与类型定义
│   ├── store.ts                 Pinia 应用状态（启动、设置、主题、收藏缓存、Toast）
│   ├── i18n.ts                  共享语言包加载
│   ├── style.css                设计系统（主题 / 强调色 / 卡片 / 动效）
│   ├── components/              Sidebar、Topbar、WorkCard、AsyncImage、Modal、命令面板等
│   └── pages/                   发现、搜索、站点、作品、阅读器、播放器、收藏、历史、下载、榜单、订阅、站点管理、设置
└── src-tauri/                   Tauri 2 Rust 后端
    ├── src/lib.rs               应用初始化、状态管理、依赖装配
    ├── src/commands.rs          Tauri 命令（JSON 友好的核心包装）
    ├── src/media.rs             本地回环媒体服务（图片分发 + 视频/HLS 代理与 CORS）
    ├── src/browser.rs           `network.mode: browser` 插件的原生 HTTP 桥接（代理 / Cookie 罐 / 挑战识别）
    ├── src/proxy.rs             系统代理解析（Linux GIO，含绕过规则；环境变量回退）
    ├── src/cleanup.rs           下载完成后的 TS 分片 / 续传日志自动清理
    ├── src/worker.rs            后台下载调度线程
    ├── examples/smoke.rs        无 GUI 后端冒烟测试
    └── capabilities/            Tauri 权限配置
```

### 后端如何复用共享核心

`src-tauri/Cargo.toml` 通过路径依赖引入 `../core/park-ffi`（以及 `park-storage`、`park-domain`）：

1. **初始化**：生成设备密钥 → 安装到隐私模块 → 打开 SQLite 书库（`ProgressStore::open_library`）→ 创建 `SourceService::new_with_browser` → 设置兼容版本 `0.17.6` → 通过 `BundledScripts` 回调从内嵌资源加载站点插件。
2. **插件调用**：`browse` 命令把前端请求映射为 `BrowseMethod`（feed / search / detail / related / ranking / rankingOptions / filterOptions / searchSuggestions / favorites 等），返回插件 JSON，并按内容屏蔽规则过滤列表。
3. **图片管线**：封面与正文图片通过 `SourceImages::load` 下载、解密、解码后落到缓存文件，再注册到本地回环媒体服务，WebView 只访问 `http://127.0.0.1:<port>/<secret>/image/<id>`。
4. **漫画 / 小说**：`open_comic_chapter` 优先读取离线目录，否则调用 `comic_chapter`；`comic_page` 按页解析、预加载并缓存；`novel_chapter` 支持离线 `offline_novel` 回退。
5. **视频**：`video_lines` 获取线路，`play_video` 优先使用已下载的离线会话，否则 `VideoLines::play` 打开本地流式播放会话；`media.rs` 将其代理并补充 CORS / Range 透传，供 `<video>` 与 hls.js 使用。
6. **书库 / 进度**：收藏、收藏夹、历史、阅读进度、视频进度、下载入队、订阅、备份、词包全部直接调用 `ProgressStore` / `SourceService` 方法。
7. **浏览器模式站点**：`browser.rs` 实现了 `SourceBrowser` 回调，为 `network.mode: 'browser'` 的插件提供按站点隔离的 Cookie 罐与 HTTPS 请求（rustls、手动重定向、挑战页识别）。

### 页面状态保持与返回

- 壳层页面（发现、搜索、站点、作品详情、榜单、收藏、历史、下载、订阅、站点管理、设置）通过 `<KeepAlive>` 按视图键缓存：发现页保持货架与筛选，搜索页按关键词缓存结果，站点页按「站点 + keyword/filters/feed」缓存，作品详情按「source + id」缓存。
- 进入作品详情或阅读器时不会卸载列表页；点击返回后列表内容、已加载图片、页签与滚动位置立即恢复，**不重新请求列表**。阅读器 / 播放器以覆盖层渲染，返回后作品详情同样保持原状。
- 滚动位置按路由记录并在 DOM 切换后、浏览器绘制前恢复；仅「继续观看 / 收藏 / 历史 / 下载」在重新激活时做不闪烁的后台静默更新。

### 下载完成后的空间清理

- HLS 视频在把 TS 分片重封装为 MP4 时，分片文件与续传日志会保留在 `<视频名>.part.hls/` 与 `*.part.json` 中用于断点续传；章节完成后这些中间文件已不再需要。
- `src-tauri/src/cleanup.rs` 会在每轮下载任务结束后清理已完成章节的 `*.mp4.part.hls/` 分片目录、`*.part` 临时文件与 `*.part.json` 续传日志，并在应用启动时扫描处理旧版本遗留的已完成视频章节。
- 仍被本地播放清单引用的分片/音轨目录会保留：包括无法重封装而回退为本地 `.m3u8` 的 TS 分片（`*.m3u8.part.hls/`）以及音画分离下载的 `*.m3u8.part.tracks/`。

### 请求与网络逻辑

1. **系统代理（`src/proxy.rs`）**
   - Linux 通过 `gio::ProxyResolver::default().lookup(origin)` 读取桌面代理配置（手动代理、PAC、忽略列表），与 GNOME/WebKitGTK 行为一致；GIO 不可用时回退 `HTTPS_PROXY` / `HTTP_PROXY` / `ALL_PROXY` 与 `NO_PROXY`。
   - 共享核心把域名直接交给 HTTP 代理建立 `CONNECT` 隧道（无需本地 DNS，兼容 TUN Fake-IP），TLS 仍在原域名上校验证书。
   - 浏览器桥接按每次请求 / 每一跳重定向解析代理，并按「来源 + 代理地址」缓存客户端；本地回环媒体服务始终直连。
2. **原生请求（`park-net`）**
   - rustls + 系统信任库，保留完整证书校验；拒绝回环 / 私网 / 保留地址；跨源重定向剥离敏感头；支持 HTTP/2 与 gzip / brotli / deflate 解压。
   - 可选「备用 DNS」：解析失败时通过 HTTPS 查询 Google Public DNS（设置 → 网络）。
3. **浏览器模式桥接（`src/browser.rs`）**
   - 每个插件源独立 Cookie 罐；每次请求从该源原生会话导入 Cookie（保留 `Domain` / `Path` / `Secure` 属性），响应的 `Set-Cookie` 会回传共享核心同步到原生会话。
   - User-Agent 优先级：插件 / 站点自定义请求头中的 `User-Agent` > 会话 / 站点设置的 `userAgent` > 桌面 Chrome UA；`siteRequestHeaders`、`Referer`、`Accept-Language` 等自定义头均会转发。
   - 支持 HTTP/2、自动协商压缩、最多 8 跳 HTTPS 重定向（跨主机剥离 `Authorization`；`redirect: "error"` 时禁止重定向）、单请求超时与响应大小上限。
   - 识别 Cloudflare 验证页（`cf-mitigated: challenge`、`_cf_chl_opt`、Turnstile、`Just a moment` 标题等）与 WAF 拦截页，分别返回 `confirmationRequired` / `firewallBlocked`，插件层得到 `CONFIRM_REQUIRED` 或 `BLOCKED(FIREWALL_BLOCKED)`。
4. **超时与并发**
   - 每次插件调用 45 秒预算；QuickJS 引擎全局最多 6 个租约（4 个常驻热池）。发现页货架并发 4、聚合搜索并发 5，避免等待租约耗尽调用预算。
   - 图片由 `RemoteImages` 统一调度（按主机限流、格式校验、解密、磁盘缓存），浏览器图片自动回退到浏览器桥接。

### 仍然失败的情况及原因

- **需要 JavaScript 人机验证的站点**：`jable`、`supjav`、`missav`、`spankbang` 等声明 `network.mode: "browser"` 的站点在 Cloudflare 质询后会返回验证页。完整桌面客户端会用内嵌 WebView / Chromium 执行质询脚本并自动重放；本项目的桥接是原生 HTTP，不执行 JS，因此会显示「站点要求完成验证后继续」。更换代理节点或网络有时可直接通过。
- **站点侧 TLS / DDoS-Guard**：例如 `rule34video` 对非浏览器客户端返回 `ddos-guard` 自签证书，核心按严格证书校验拒绝（`network` 错误）；这是正确行为，不应关闭校验。
- **代理链路问题**：`xhamster.com` 在部分代理节点上 TLS 握手被对端直接断开（EOF），属于线路 / 节点问题。
- **需要登录**：如 `pica` 返回 `login_required`，在站点管理或站点页登录账号后即可（凭据仅保存在本机）。
- **站点入口差异**：例如 `jm` 的「推荐」接口返回 `sections` 分组而不是 `items`，前端已统一扁平化处理；其 `promote` 接口若返回空则可在站点页切换「最新」入口。

---

## 开发与运行

### 前置条件

- Node.js 20+（推荐 22 LTS）、npm
- Rust stable 与 C 工具链（本机通过 `~/.local/opt/rust-env.sh` 提供）
- Linux 需要 GTK3、WebKit2GTK 4.1、libsoup3 开发库

核心与站点资源已内置在 `core/` 与 `assets/` 中，不需要外部同级目录。

### 启动开发环境

```bash
cd NewKK
npm install
npm run tauri dev
# 或分开运行：
npm run dev              # Vite: http://localhost:1420
npm run tauri dev
```

### 构建发布包

```bash
npm run build                      # 仅构建前端静态资源
npx tauri build --bundles deb      # 构建 release 二进制并打包 .deb
npx tauri build --no-bundle        # 仅生成可执行文件
```

产物位于 `src-tauri/target/release/`（二进制 `newkk` 与 `bundle/deb/NewKK_1.0.0_amd64.deb`）。

### 后端冒烟测试（无 GUI）

```bash
cd src-tauri
source ~/.local/opt/rust-env.sh
cargo run --example smoke -- wnacg nhentai eporner
# 不传站点参数时测试默认站点集合
```

`smoke` 会在 `/tmp/opencode/park-smoke` 初始化独立的临时数据目录，依次验证：插件加载、站点清单、Feed、搜索、封面加载与本地图片服务、详情、漫画章节与第一页、视频线路 / 播放会话 / 代理流、小说正文、书库落盘与备份恢复。可用环境变量 `PARK_SMOKE_DATA` 指定临时目录。

---

## 数据目录

| 平台 | 路径 |
| --- | --- |
| Linux（本机） | 数据 `~/.local/share/com.newkk.app/` · 缓存 `~/.cache/com.newkk.app/` · 配置 `~/.config/com.newkk.app/device.key` |
| Windows | `%APPDATA%\com.newkk.app\` |
| macOS | `~/Library/Application Support/com.newkk.app/` |

- `data/park/park.db`：SQLite 书库（收藏、进度、历史、下载任务、订阅等）
- `data/park/sources.json` 与 `data/park/sources/*.js`：站点插件注册表与脚本副本
- `data/park/settings.json`：界面与行为偏好
- `data/backups/`：默认备份输出目录；`data/downloads/`：默认下载目录
- `config/device.key`：本机 32 字节设备密钥（用于加密站点状态 / Cookie 等私有数据）

---

## 快捷键

| 位置 | 快捷键 | 作用 |
| --- | --- | --- |
| 全局 | `Ctrl/⌘ + K` | 打开 / 关闭命令面板 |
| 漫画阅读器 | `←` / `→` | 上一页 / 下一页（日漫双页方向相反） |
| 漫画阅读器 | `Home` / `End` | 第一页 / 最后一页 |
| 漫画阅读器 | `M` / `C` / `F` | 切换阅读模式 / 裁剪白边 / 全屏 |
| 小说阅读器 | `←` / `→` | 上一章 / 下一章 |
| 小说阅读器 | `Ctrl/⌘ +` / `Ctrl/⌘ -` | 增减字号 |
| 视频播放器 | `空格` / `K` | 播放 / 暂停 |
| 视频播放器 | `←` / `→` | 快退 / 快进 5 秒 |
| 视频播放器 | `↑` / `↓` / `M` | 音量 / 静音 |
| 视频播放器 | `F` | 全屏 |

---

## 功能对应与已知限制

**已实现**：站点插件运行时与全部内置插件、聚合搜索与直达识别、站点 Feed / 搜索 / 筛选 / 详情、排行榜、内容屏蔽过滤、漫画 / 小说 / 视频阅读播放、进度与历史、收藏与收藏夹、下载与后台队列、订阅与更新动态、站点管理（启停、排序、账号、插件选项、清除 Cookie）、已装词包、备份与恢复、存储统计与清理。

**简化或未覆盖**：

- `network.mode: 'browser'` 的站点由原生 HTTP（rustls + 独立 Cookie 罐）近似实现，不具备真实 Chromium JS 渲染能力；强 Cloudflare 挑战站点会提示「需要完成站点验证」。
- 应用锁（PIN）、无痕模式完整行为、酒馆（角色卡对话 / 世界书）、图片反搜、在线游戏 / 游戏资源下载、音声目录树与字幕、评论回复、小说标注与朗读、自动备份等未做完整页面（部分后端能力已预留）。
- HLS 播放依赖 `hls.js`；直链 MP4 与代理 Range 已实测通过，完整 HLS 站点未覆盖。
- 界面文案以简体中文为主，通用词条会随语言包切换。

---

## 许可证

共享核心与站点插件遵循 **AGPL-3.0**；前端界面为本项目新写。使用与分发前请遵守相应许可证与免责声明。
