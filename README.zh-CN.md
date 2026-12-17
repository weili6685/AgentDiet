<p align="center">
  <img src="apps/AgentDietMenuBar/Assets/AppIcon-1024.png" width="120" height="120" alt="AgentDiet App Icon" />
</p>

<h1 align="center">AgentDiet</h1>

<p align="center">
  <strong>给你的 AI 编程助手无损减重 — 不删一句话、不动你亲手贴的一张原图。</strong><br/>
  支持 <strong>Codex · Claude Code · Antigravity · Cursor · WorkBuddy · OpenClaw · Windsurf · Trae · Kiro 等 12+ AI 助手</strong> + 自定义 JSON 扩展。
</p>

<p align="center">
  <a href="README.md">English</a> · <strong>简体中文</strong>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/平台-macOS%2014%2B%20%7C%20Linux%20CLI-007AFF?style=flat-square" alt="Platform" />
  <img src="https://img.shields.io/badge/联网权限-0%20请求%20(100%25%20离线)-10B981?style=flat-square" alt="Offline" />
  <img src="https://img.shields.io/badge/开源协议-MIT-6366F1?style=flat-square" alt="License" />
</p>

<p align="center">
  <img src="docs/assets/share-card.png" width="760" alt="AgentDiet 无损减重战报" />
</p>

<p align="center">
  <img src="docs/assets/overview.png" width="365" alt="AgentDiet 菜单栏体检总览" />
  &nbsp;&nbsp;
  <img src="docs/assets/diet.png" width="365" alt="AgentDiet 无损瘦身页" />
</p>

---

## 为什么 AI 编程助手会吃掉几十 GB 硬盘？

对真实 37.5 GB `~/.codex` 会话记录做底层拆解后发现：

| 内嵌图片分类 | 占比 | 真相是什么 |
|---|---:|---|
| **Agent 工具自动截图** (`tool_output`) | **43.8%** | iOS 模拟器 / Playwright / 浏览器自动化循环截的高清大图 |
| **上下文压缩重复副本** (`compacted` / `progress`) | **32.5%** | 历史截图在上下文压缩节点里被反复复制 5–10 遍 |
| **UI 事件镜像与生成图** (`item_completed` / `imageGeneration`) | **22.7%** | 未压缩原图同时冗余存进 UI 镜像与 `thread_history_1.sqlite` |
| **你自己亲手贴的截图** (`user input_image`) | **1.1%** | 真正由你主动上传的图片 |

**98.9% 的膨胀都是机器自己截的废图和重复副本。**  
在 5.93 GB 的真实 `thread_history_1.sqlite` 里，全部 **35.6 万条真实对话文本、推理和代码 Diff 加起来只占 153.8 MB（2.6%）**。

传统清理软件要么不敢动 AI 目录，要么一键把你的聊天记录全删光。**AgentDiet** 在保持所有历史对话 100% 可打开、可回溯的前提下，直接无损释放 **74%–94%** 的硬盘空间。

---

## 实机测试效果

| 目标与模式 | 瘦身前 | 瘦身后 | 释放空间 | 安全性校验 |
|---|---:|---:|---:|---|
| **Codex 全量 (`strip-agent`)** | `31.59 GB` | **`4.31 GB`** | **27.27 GB (-86.3%)** | **2,287 张用户原图 1 像素不动** · 对话文本逐行 SHA-256 校验通过 |
| **Codex (`--older-than-days 14`)** | `12.17 GB` | **`1.00 GB`** | **11.17 GB (-91.8%)** | 自动跳过近 14 天活跃会话及其整条分页链 |
| **Claude Code（含 Playwright 截图）** | `91.39 MB` | **`5.46 MB`** | **-94.0%** | 自动同步 Anthropic `media_type` · 支持 100% 像素冷归档还原 |
| **Antigravity Brain (`smart`, `>1天`)** | `591.1 MB` | **`152.5 MB`** | **-74.2%** | 量化 1,524 张自动截图 · 98 张用户生成产物与全部对话 0 改动 |
| **Cursor (`state.vscdb` VACUUM)** | `649.3 MB` | **`421.8 MB`** | **-35.0%** | Composer / Agent 聊天全保留 · 清理旧版 `.backup` |

---

## 覆盖 12+ 主流 AI 助手 + 自定义配置

- **深度无损压缩**：Codex、Claude Code、Antigravity（Brain 截图 + `state.vscdb`）、Cursor / Windsurf / Trae / Kiro（`state.vscdb` VACUUM）
- **只读体检 + `Session-Sacred` 硬防删锁**：WorkBuddy / CodeBuddy、OpenClaw、Qoder、Cline、Roo Code、OpenCode、Cherry Studio，以及 Git Worktree 脏分支保护
- **无限扩展**：在菜单栏点右下角 **⚙️ → 编辑自定义 AI 助手**（或终端跑 `agentdiet init-config`），往 `~/.config/agentdiet/providers.json` 里加任意新助手路径即可自动受保护和体检。

---

## 重要说明：为什么瘦身完要进「时光机」删备份？

为了做到 100% 安心防翻车：
1. 在 `Smart` / `Strip Agent` 模式下，AgentDiet 写入前会先检查磁盘剩余空间，把原文件完整备份到 `.agentdiet-backups/`，并且每处理完文件实时刷新 `restore_manifest.json`（中途强退也不丢还原点）。
2. **彻底腾出硬盘空间的正确姿势**：瘦身完先打开你的 Codex / Claude / Antigravity / Cursor，确认聊天记录完全正常 → 切到 **「时光机」** Tab 点对应记录右侧的 **🗑️ 删除备份**（或跑 `agentdiet purge-backup <manifest> --apply`），把安全备份移入废纸篓即可真正释放空间！
3. 如果你现在电脑硬盘已经几乎满盘，建议直接用 **`Archive` 模式**并把归档目录指到外置移动硬盘，或勾选「跳过近 14 天活跃会话」分批处理。

---

## 快速安装

### macOS 原生菜单栏 App（Apple Silicon M 系列，macOS 14+）

1. 去 [Releases](https://github.com/weili6685/AgentDiet/releases) 下载 `AgentDiet-macOS-arm64.dmg`（附带 CI 自动生成的 `SHA256SUMS.txt`）。
2. 把 `AgentDiet.app` 拖进「应用程序」。
3. 开源项目未购买苹果 99 美元开发者公证签名，首次打开若弹窗提示「已损坏 / 无法验证开发者」，在终端执行一行即可放行：

```bash
xattr -cr /Applications/AgentDiet.app
open /Applications/AgentDiet.app
```

> **Intel Mac / Linux 用户**：Releases 中提供 `agentdiet-macos-x86_64.tar.gz` 与 `agentdiet-linux-x86_64.tar.gz` CLI 包；Intel Mac 也可以拉源码执行 `./scripts/build-app.sh --dmg` 本地一键打 App 包。

### 隐私与安全声明（100% 离线）

全仓库**零网络请求依赖**（无任何 HTTP 客户端/埋点 SDK，欢迎审计 `Cargo.toml`），`agentdiet mcp` 机械锁死只读/Dry-Run。详情见 [SECURITY.md](SECURITY.md)。

## 开源协议

MIT — 见 [LICENSE](LICENSE)。
