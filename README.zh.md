<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-lockup-horizontal-dark.svg">
    <img src="assets/logo-lockup-horizontal.svg" alt="deps-watch" width="320">
  </picture>
</p>

# deps-watch (Rust)

[![crates.io](https://img.shields.io/crates/v/deps-watch.svg)](https://crates.io/crates/deps-watch)
[![downloads](https://img.shields.io/crates/d/deps-watch.svg)](https://crates.io/crates/deps-watch)
[![license](https://img.shields.io/crates/l/deps-watch.svg)](LICENSE)
![binary size](https://img.shields.io/badge/binary-%3C10%20MB-informational)
![MCP](https://img.shields.io/badge/MCP-server-blueviolet)
![ecosystems](https://img.shields.io/badge/ecosystems-9-brightgreen)
[![npm](https://img.shields.io/npm/v/deps-watch-mcp.svg)](https://www.npmjs.com/package/deps-watch-mcp)

[![Deps Watch MCP server](https://mcprush.com/badge/deps-watch-mcp/card.svg)](https://mcprush.com/to/deps-watch-mcp?ref=badge)

[![deps-watch MCP server](https://glama.ai/mcp/servers/webxed/deps-watch/badges/score.svg)](https://glama.ai/mcp/servers/webxed/deps-watch)

九个生态系统的依赖卫生 — 过时版本、OSV 安全公告、许可证策略和 PR 就绪度检查 — 全部在一个静态二进制里。CLI **和** MCP 服务器，不需要 git。

[English](README.md) · [Русская версия](README.ru.md)

在 crates.io 上发布为 [`deps-watch`](https://crates.io/crates/deps-watch)：`cargo install deps-watch --locked`。

- MCP Registry 名称：`mcp-name: io.github.webxed/deps-watch`
- npm 包：[`deps-watch-mcp`](https://www.npmjs.com/package/deps-watch-mcp) — `npx -y deps-watch-mcp`（Zed 等 MCP Registry 浏览器使用的 npm 分发版本）

### 它发现了什么：在 1015 个公开仓库上的实测

实时看板：**<https://webxed.github.io/deps-watch/>** — 同样的数字，可筛选的表格。

**deps-watch world：** 十颗生态系统行星与看板全部 1015 个项目 — 点击行星冻结轨道，以「质量线」显示其所有项目（绿色 ≥50% 新鲜，琥珀色 25–49%，红色 <25%）。行星大小 = 依赖数量，颜色 = 生态系统；每个点是一个项目（点大小 = 依赖数量）。放大后出现项目标签；点击项目拉近显示其第一层依赖星图（返回上一级）；按住左键拖动可上下左右平移视图；浏览器后退/前进按层级导航。每一层都有档案：行星显示项目、依赖、过期/漏洞数量、stars 与新鲜比例；项目显示依赖、fresh/vulnerable/critical/high、风险值和直接依赖列表。如果可以知道每个包的新鲜度（demo CycloneDX），星图保留各自的绿/黄/红颜色；否则其节点、线、中心圆环和标签沿用项目的新鲜度等级颜色。每颗行星还戴着小小的静态雪帽和一颗金星作为新年装饰；它们不带动画，也不拦截点击。**<https://webxed.github.io/deps-watch/world.html>**

- **手机：** 地图会自适应手机屏幕；可用 `−` / `+` 缩放按钮、触摸平移和俄罗斯方块的触屏方向键，无需鼠标和键盘。
- **俄罗斯方块：** 可从顶部滚动横幅或进入行星/项目后「返回」按钮下方的 **俄罗斯方块** 按钮打开。蓝色方块为新鲜包，红色为过期包；有漏洞（`vulnerable > 0`）的切片会让所有方块变红。每个方块都带有一个来自当前切片的包名（项目中是直接依赖，行星上是生态系统合并）；每消除一行，**构建进度** 条增加 10%，直到 100%。主题跟随所选切片：新鲜/过期占比、有漏洞全红的规则，以及 HUD 上的 critical/high 计数；切换到另一个仓库会开始一局带其调色板和包名的新游戏，而不是继续旧存档。在行星层级，俄罗斯方块会读取最后一份存档；在那里按 RESTART 会用行星主题开始新游戏。达到 100% 时会显示 **PACKAGE BUILT!** 胜利画面并暂停游戏，提供 **CHECK IT !** 按钮打开预填的 TETRIS build result GitHub issue（自行申报，带 scan-request 标签，扫描工作流也会检查该仓库），以及 **CONTINUE**——以 0% 进度开始同一生态系统中下一个包的新构建，并保留总分和 LEVEL（累计消除行数）。在 GAME OVER 时，SCREENSHOT + ISSUE 会把棋盘 PNG 复制到剪贴板并打开预填的失败报告——不会请求依赖扫描。棋盘、当前与下一块、分数、等级和 AUTO 都会自动保存在浏览器中；**自动** 按钮让电脑代玩：选好的方块会逐格可见地下落，同时自动程序把堆叠维持在略高于一半的位置，并在即将溢出时清理顶部几行，所以永不失败。看板和 clean 页面的页眉还有一幅真实游戏画面的小预览，点击直接进入俄罗斯方块——它只是 42 KB 的动画 WebP，所以这些页面不会加载游戏 JS。
- **语言：** 三个页面页眉都有 **EN / RU / 中文** 切换器，选择会被记住。页面还共用多尺寸 `favicon.ico` 和 `favicon.svg`。


<p align="center">
  <a href="https://webxed.github.io/deps-watch/world.html"><img src="assets/world-collage.png" alt="deps-watch world 拼图：十颗生态系统行星的太阳系地图 → 质量线上 342 个项目的 npm 行星 → react/react 第一层依赖星图（348 个直接依赖、78 个 vulnerable、17 个 critical）" width="1200"></a>
</p>

站点交互测试：`node scripts/test-site.mjs`（通过 CDP 驱动 Chrome/Chromium，先运行两个构建脚本）。
**检查你的仓库：** 把公开的 GitHub URL 粘贴到[看板上的表单](https://webxed.github.io/deps-watch/#check) — 这会打开一个 `scan-request` issue，workflow 会在该 issue 里发布 deps-watch 报告。`/scan` 机器人面向仓库的 OWNER、MEMBER 和 COLLABORATOR：在本仓库任意 issue 或 pull request 下评论 `/scan owner/repo`，或者把同一个机器人加到自己的仓库（[`templates/deps-watch-bot.yml`](templates/deps-watch-bot.yml)，见 [CI-RECIPES.md](CI-RECIPES.md#add-the-bot-to-your-repository)）。不会执行仓库里的任何代码；只读取 manifest 和 lockfile。

<p align="center">
  <a href="https://webxed.github.io/deps-watch/"><img src="assets/board-overview.png" alt="deps-watch 看板 — 我们的 PR 已修复 8 个 advisory，952 个仓库参与排名，100 951 个依赖，11 328 个有安全公告的包" width="900"></a>
</p>

<p align="center">
  <a href="https://webxed.github.io/deps-watch/"><img src="assets/board-table.png" alt="deps-watch 看板表格 — 按 critical 和 high 安全公告排名的仓库，含 stars、过时比例、风险与已验证 PR" width="900"></a>
</p>

**看板上 1015 个仓库 · 102 987 个依赖 · 11 778 个有安全公告的包 · 2 007 个 critical、15 053 个 high · 57% 过时。** 快照由已发布的二进制程序在 CI 中刷新，[`portfolio/`](portfolio/README.md) 里的每条记录都带有扫描日期。

还有一个在扫描时没有已知安全公告的仓库目录：[`portfolio/CLEAN.md`](portfolio/CLEAN.md) · [看板上的 clean 页面](https://webxed.github.io/deps-watch/clean.html)。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/rust-logo-dark.svg">
    <img src="assets/rust-logo.svg" alt="Rust" height="26">
  </picture>
  <a href="https://rustacean.net"><img src="assets/ferris-orig.svg" alt="Ferris the crab" height="26"></a>
</p>

## 为什么

Renovate/Dependabot 通过 git（clone、branch、PR）发现并更新依赖，运行在 CI 里。`deps-watch` 恰恰相反：一个小的本地工具，读取项目的 manifest，向公共 registry 查询每个直接依赖的最新版本，然后输出 JSON。把 JSON 交给 agent 做摘要。

**小于 10 MB，不需要 git、守护进程或账号。** 一个二进制程序回答人类或 agent 在动手之前会问的问题：*什么过时了、什么有漏洞、先升级哪个？*

## 演示

![deps-watch MCP 演示：agent 扫描 fastify/fast-json-stringify，建议将 fast-uri 升到 4.2.4、ajv 升到 8.20.0，用户输入 y，重新扫描显示 0 个漏洞](assets/demo-mcp.gif)

基于真实的 `deps-watch mcp` 输出（[fastify/fast-json-stringify](https://github.com/fastify/fast-json-stringify)）制作的脚本化终端演示：agent 调用 MCP 工具 `scan_dependencies`，在 16 个直接依赖里发现 2 个有漏洞，建议 `fast-uri` 4.0.0 → 4.2.4（11 条公告）和 `ajv` 8.12.0 → 8.20.0（1 条），用户输入 `y`，重新扫描显示 `0 vulnerable`。

## 小而快

| 维度 | 事实 |
|---|---|
| 二进制 | 每个目标都小于 10 MB：未压缩约 6–7 MB，最大的是 x86_64 Linux，7.3 MB |
| 运行时 | 无 — 不需要安装 JVM、Node、Python、守护进程或数据库 |
| 并发 | 不用 `tokio`、不用 `reqwest`：自研 HTTP over `rustls`，按主机 keep-alive，single-flight 去重，批量规划 |
| 安全 | `#![forbid(unsafe_code)]` |
| 输入 | 只有 manifest 和 lockfile；从不运行 git |
| 负载 | 一次一个有界的响应体（`DEPS_WATCH_MAX_BODY_BYTES`，1–512 MiB） |

在 `microsoft/PowerToys` 的一次 checkout 上实测（102 个直接依赖，2026-12-11）：

| 运行 | 实际耗时 |
|---|---|
| 仅本地解析（`--offline`，空缓存） | 0.13 s |
| 热 HTTP 缓存 | 0.13 s |
| 冷缓存，受网络限制 | 4.3 s |

在包含 1,639 个依赖的目录树上（该 checkout 还包含 demo clones）：解析 0.9 s，热缓存 2.0 s，冷缓存 87 s。下限是 registry 的延迟，而不是工具本身；`--cache-ttl`、`--state` 和 `--incremental` 能让重复运行避开它。

## 适用位置

| | 需要 git | 生态系统 | 过时 + 漏洞一起查 | 机器可读 | Agent 原生 | 单一二进制 |
|---|---|---|---|---|---|---|
| **deps-watch** | 否 | 9 | 是 | JSON, SARIF, CycloneDX, OpenVEX, JUnit | MCP server + `skill` | **<10 MB** |
| Dependabot | 是（PR） | GitHub 支持的那些 | 只在自己的更新 PR 里 | 通过 GitHub API | 否 | 否 |
| Renovate | 是（PR） | 很多 | 只在自己的更新 PR 里 | 通过自己的配置 | 否 | 否 |
| OSV-Scanner | 可选 | 很多 lockfile | 只有安全公告 | JSON, SARIF | 否 | 是 |
| Trivy | 否 | 容器 + 文件系统 | 只有安全公告 | JSON, SARIF, SBOM | 否 | 是 |
| `cargo audit` / `pip-audit` / `npm audit` | 否 | 各管一个 | 只有安全公告 | 各自为政 | 否 | 各自为政 |

这个定位是刻意为之：不是「又一个更新器」，而是跨生态系统、无需仓库访问、可由 agent 通过 MCP 驱动的快速初查 — 包括语言级迁移：`deps-watch upgrade` 会渲染一份知识包（release notes、破坏性变更、分步计划），而不只是版本列表。

## 安装

```bash
cargo install deps-watch --locked      # crates.io — 需要 Rust 工具链
```

预编译的 Linux、macOS 和 Windows 二进制在[发布页](https://github.com/webxed/deps-watch/releases) — 不需要 Rust 工具链。从源码构建、自检和 pre-commit hook 见：[README/zh/install.md](README/zh/install.md)。

```bash
deps-watch --version           # ●→ deps-watch 1.131.0
deps-watch --help              # 所有 flag、退出码和集成目标
```

接入 agent：`deps-watch mcp-config --target zed`（或 `claude`、`vscode`、`codex`、`opencode`、`dsh`）。

## 快速开始

```bash
deps-watch . --security --transitive               # manifest 及整个 lockfile 图里的安全公告
deps-watch . --audit --transitive                  # 再加上 yanked/deprecated 包和许可证
deps-watch . --security --fail-on-severity high    # 遇到 high/critical 公告退出 4 — CI 用它来卡门
deps-watch . --format sarif > deps-watch.sarif     # 用于 code scanning 的报告；还支持 markdown、junit、github、html
```

- GitHub Actions、GitLab、Jenkins、Bitbucket、CircleCI、Azure 的 CI 配方，以及可以加到任何仓库的 `/scan` 机器人：[CI-RECIPES.md](CI-RECIPES.md)。
- 每种模式的每个 flag：[README/zh/usage.md](README/zh/usage.md) 与 [README/zh/options.md](README/zh/options.md)。
- 给 agent 的 MCP 服务器：[README/zh/mcp.md](README/zh/mcp.md)。

## 文档

这个 README 是落地页：它是什么、为什么不同、以及最初的命令。参考文档在 [`README/`](README/) 目录 — 每篇指南回答一个问题：

| 指南 | 它回答什么 |
|---|---|
| [安装](README/zh/install.md) | crates.io、预编译二进制、源码构建、自检、pre-commit hook |
| [用法](README/zh/usage.md) | 每种模式的可复制粘贴配方 |
| [PR 就绪度](README/zh/usage.md#pr-就绪度) | `pr-check`：这个仓库欢迎 PR 吗 |
| [选项](README/zh/options.md) | 所有 flag，按组归类，并说明它依赖什么 |
| [策略矩阵](README/zh/options.md#策略矩阵) | 规则文件：按严重级别、CVSS、包 glob 设置 info / warn / fail |
| [退出码](README/zh/options.md#退出码) | 0/1/2/3/4 以及 CI 里该在哪一档卡门 |
| [CI 与 pull request](README/zh/ci.md) | baseline、waiver、SARIF、注解；每种 CI 的配方在 [CI-RECIPES.md](CI-RECIPES.md) |
| [MCP](README/zh/mcp.md) | 服务器工具、资源、prompt、客户端配置、agent skill |
| [生态系统](README/zh/scanning.md#生态系统) | 会读取哪些 manifest 和 lockfile |
| [安全](README/zh/scanning.md#安全) | OSV 安全公告、传递依赖图、失败阈值 |
| [使用地图](README/zh/scanning.md#使用地图) | `--usage`：引用、未使用的依赖、影响面 |
| [项目组合](README/zh/scanning.md#项目组合) | 一次运行扫描很多项目 |
| [增量运行](README/zh/operations.md#增量运行) | `--state`、指纹、复用 |
| [代理与 registry 镜像](README/zh/operations.md#代理与-registry-镜像) | 代理、DNS、Nexus、企业 CA |
| [JSON schema 与缓存](README/zh/operations.md#json-schema-与缓存) | 报告 schema 和缓存包 |
| [升级知识](README/zh/upgrade.md) | 给 agent 的 `upgrade` 知识包 |
| [架构](README/zh/architecture.md) | 模块、扫描流水线、网络栈、设计原则 |
| [历史与演示](README/zh/history.md) | 1.x 加了什么、十二个演示仓库、它们的安全公告快照 |
| [致谢与品牌](README/zh/credits.md) | 作者、致谢、品牌 |
| [机器导航](#机器导航) | 本文件与各指南的可解析索引 |

## 机器导航

人类从[文档](#文档)开始读。Agent 可以读下面的约定：面向机器的 YAML 索引以英文为准，见
[README.md · machine navigation](README.md#machine-navigation)。中文页的章节标题已翻译，锚点由中文标题生成 — 上面的文档表用的就是它们。

CLI 提供四个与代码同步的机器接口：
`deps-watch --help`（所有 flag）、`deps-watch schema`（报告的 JSON Schema）、
`deps-watch pr-check --schema`（verdict 的 Schema）和 `deps-watch skill`（agent 指令）。
MCP 客户端可以从 `tools/list`、`resources/list` 和 `prompts/list` 拿到同一份清单。

## 许可证

MIT · © 2026 markovskiy.pavel。
