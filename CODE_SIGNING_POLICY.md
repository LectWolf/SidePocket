# SidePocket Code Signing Policy / 代码签名与隐私政策

## Overview / 概述

Free code signing for **SidePocket** is provided by [SignPath.io](https://signpath.io/), using certificates issued by the [SignPath Foundation](https://signpath.org/).

**SidePocket** 使用由 [SignPath Foundation](https://signpath.org/) 颁发的开源免费代码签名证书，并通过 [SignPath.io](https://signpath.io/) 完成自动化签名分发，以保障 Windows 安装包与可执行程序的完整性及发布者身份可信度。

---

## Scope of Signed Artifacts / 签名范围说明

### Signed Releases / 纳入官方签名的产物
- Official Windows release binaries compiled on **GitHub-hosted runners** (`windows-latest`) from the public repository [`LectWolf/SidePocket`](https://github.com/LectWolf/SidePocket) via [`.github/workflows/release.yml`](.github/workflows/release.yml):
  - Main application binary: `SidePocket.exe` (also packaged inside `SidePocket-*-win-x64-portable.zip`)
  - Custom installer binary: `SidePocket-Setup-*-x64.exe` (embedding the signed `SidePocket.exe` payload)
- 由公共仓库 [`LectWolf/SidePocket`](https://github.com/LectWolf/SidePocket) 通过官方 GitHub-hosted runner（`windows-latest`）自动构建并发布的 Windows 正式产物（主程序 `SidePocket.exe`、绿色便携包内主程序以及独立安装程序 `SidePocket-Setup-*-x64.exe`）。

### Excluded / 不予签名的产物
- Local developer workstation builds
- Unmerged pull request builds or forks
- User-installed third-party extension cards inside local `plugins/` directories
- 开发者本机编译产物、未合入的 PR/Fork 构建以及用户自行导入的第三方卡片插件。

---

## Team Roles & Approval Process / 角色分工与审批机制

In accordance with SignPath Foundation requirements:

- **Authors / Committers（代码作者）**: Repository maintainer (`LectWolf`) and external open-source contributors submitting pull requests on GitHub.
- **Reviewers（代码审阅者）**: `LectWolf`, responsible for reviewing all commits and external pull requests before merging to `main` or creating release tags.
- **Approvers（签名审批人）**: `LectWolf` (protected by Multi-Factor Authentication / MFA). Every production signing request triggered from GitHub Actions requires explicit manual approval in the SignPath dashboard before a certificate signature is applied.

为满足 SignPath Foundation 的供应链安全规范，任何发布签名请求均须在 GitHub Actions 公开构建完成后，由项目维护者（`LectWolf`，启用双因素认证 MFA）在 SignPath 控制台进行人工复核批准，方可执行签名。

---

## Build Integrity & Provenance / 构建溯源与完整性

- All official releases are built cleanly from source in ephemeral GitHub-hosted `windows-latest` runners directly from tagged commits or designated release workflows.
- Unsigned build artifacts are uploaded via `actions/upload-artifact@v4`, submitted to SignPath via `signpath/github-action-submit-signing-request@v3`, and verified with Authenticode + published SHA-256 checksums before attaching to GitHub Releases.

---

## Privacy Policy / 隐私政策

1. **Zero Telemetry / 零遥测收集**：SidePocket 是一款本地优先的桌面收纳工具，不会收集、统计或上传任何用户个人信息、文件目录内容、快捷键按键记录或使用遥测数据。
2. **Network Requests / 网络通信**：程序仅在用户开启更新检查或主动点击“检查更新 / 下载更新”时访问公开的 `update.json` 清单（jsDelivr CDN / GitHub Releases）并下载安装包。
3. **Code Signing Data Handling / 签名过程数据边界**：SignPath 签名流程仅接收 GitHub Actions 公开构建产生的未签名二进制文件本身，绝不接触任何终端用户的设备或个人数据。
