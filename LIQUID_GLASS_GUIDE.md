# TauriTavern iOS 液态玻璃版 — 小白自编译与 AI 代劳指南

> **非官方修改版说明与开源协议**
> 本仓库基于官方项目 [Darkatse/TauriTavern](https://github.com/Darkatse/TauriTavern)（基准提交 `9e19cdf`）修改，严格遵守原仓库 [LICENSE](LICENSE)（**AGPL-3.0**）。
> - 本仓库**不直接分发打包好的 `.ipa` 安装包**，也不提供签名证书。
> - 任何人都可以把本仓库 Fork（复制）到自己的 GitHub 账号下，免费借用 GitHub 的云端 Mac 自动编译出**完全一致**的未签名 `.ipa` 安装包。
> - 如果你在使用液态玻璃界面时遇到问题，**请不要去打扰原版 TauriTavern 作者**。

---

## 一、装之前必看 3 条硬门槛

1. **系统要求**：原生液态玻璃效果需要 **iOS 26.0 及以上系统**。更老的 iOS 系统装上后只会显示原版界面。
2. **安装方式**：云端编出来的是**未签名 `.ipa`**（就像还没贴封条的安装包），需要你自己用平时的侧载/签名工具安装到 iPhone。
3. **内容边界**：本仓库**不包含**任何第三方插件（如酒馆助手）、预设或角色卡，只包含界面改造和可选的苹果风网页主题文件。

---

## 二、纯手点懒人 4 步（手机浏览器就能完成）

完全不需要 Mac、不需要懂代码、也不用装任何开发环境：

1. **复制到你自己的账号（Fork）**
   - 登录 GitHub，打开 `https://github.com/Sushao20/TauriTavern`。
   - 点右上角的 **Fork** → 直接点绿色按钮 **Create fork**。
2. **启用云端打包功能（Actions）**
   - 跳转到**你自己账号下**的那个仓库（地址栏里应该是 `你的用户名/TauriTavern`）。
   - 点顶部标签栏的 **Actions** → 如果看到绿色大按钮 **I understand my workflows, go ahead and enable them**，点它一下。
3. **点一下开始云端编译**
   - 在左侧列表选中 **Build Unsigned iOS Liquid Glass IPA**。
   - 点右侧 **Run workflow** 下拉按钮 → runner 保持默认的 `macos-15-intel` 不要动 → 再点里面绿色的 **Run workflow**。
4. **等编完下载安装包**
   - 等待大约 **8–12 分钟**，刷新页面看到那一行前面变成**绿色对勾**。
   - 点进这条记录，滑到页面最底部的 **Artifacts** 区域，点击 **`TauriTavern-LiquidGlass-unsigned-ipa`** 下载压缩包。
   - 把下载到的 zip 解压，里面就是 **`TauriTavern-LiquidGlass-unsigned.ipa`**，用你平时的工具签名安装即可。

---

## 三、装好后怎么调成完全一样的效果

### 1. 网页主题（可选，但推荐）
- 仓库里自带内置主题 **`iOS Liquid Glass`**，也单独放了一份可手动导入的苹果音乐风主题文件：[`themes/iOS-LiquidGlass-AppleMusic.json`](themes/iOS-LiquidGlass-AppleMusic.json)。
- 该主题只负责标题与整体氛围，已经避开了 HTML 角色卡美化冲突。

### 2. 「用户设置」里的液态玻璃专属区
打开 App 顶栏的「用户设置」，顶部会有两个新控件：
- **总开关：`启用 iOS 液态玻璃界面（关闭后恢复原版 TauriTavern）`**
  - 不喜欢或想临时对照原版，直接关掉这个开关就会 100% 回到原版 TauriTavern 界面，不用重装。
- **折叠面板：`iOS 液态玻璃样式编辑`**（关闭总开关时会自动隐藏）
  - **顶栏显示模式**：可在「标准模式（精简 + 三点）」「左上角收起模式」「原版全展开模式（隐藏三点）」之间切换。
  - **左右外边距**：`10–28 pt`，默认 **`20 pt`**。
  - **底部静置距底边**：`10–44 pt`，默认 **`28 pt`**（按 iPhone Air / 17 系列约 `62 pt` 屏幕大圆角调校；如果你是 iPhone 14 Pro / 15 / 16 系列约 `55 pt` 圆角，觉得偏高可以往小拉）。
  - **底栏最大圆角**：`16–30 pt`，默认 **`26 pt`**。
  - **快捷按钮**：「恢复原版顶栏顺序」「恢复默认样式」。

### 3. 日常手势与菜单速查
- **顶栏图标**：
  - **短按**：直接打开/关闭对应抽屉，不弹滑块。
  - **长按并拖动**：拉出透明液态玻璃滑块跟手滑动切换（带轻微震动反馈），松手缩回。
  - **按钮数量形状**：显示 `5` 个及以上自动用**正圆形底**，`4` 个及以内用**药丸形底**。
- **右上角三点菜单（`...`）**：
  - 可切换「顶栏模式」、在「自定义顶栏按钮」里勾选常驻项、在「调整顶栏顺序」里左右移动或恢复原版顺序。
- **底栏左侧三横杠菜单（`≡`）**：
  - 原版聊天操作都保留了老的中文名。
  - 最底部的 **「扩展」** 子菜单可以直接点选扩展工具，也可以勾选把魔棒图标独立钉在底栏。

---

<a id="agent-prompt"></a>

## 四、极度懒人专用：复制即用的 AI Agent 提示词

如果你连上面 4 步都懒得点，或者以后想让 AI 帮你微调/同步新版官方 TauriTavern，直接点下面代码块右上角的**复制**，整段粘给你的 AI Agent（支持 Antigravity、Claude Code、Cursor、Codex、Gemini CLI 等）：

````markdown
你现在要帮一位新手用户（默认不懂 Git / Xcode / Rust，可能只有 Windows 或手机）处理 **TauriTavern iOS 液态玻璃版**。请全程使用**大白话**说明进度、结果和下一步，不要堆砌术语。

### 1. 仓库与构建固定信息（不要猜、不要改错）
- 本修改版仓库：`https://github.com/Sushao20/TauriTavern`（分支：`main`）
- 上游原版仓库：`https://github.com/Darkatse/TauriTavern`（本修改版基准提交：`9e19cdf`）
- 开源协议：`AGPL-3.0`（根目录 `LICENSE`）— 严禁替用户分发或推荐来源不明的成品 `.ipa` / 签名证书，必须让用户通过自己的 GitHub Fork 云端自编译未签名 `.ipa`
- GitHub Actions 工作流文件：`.github/workflows/build-unsigned-ios-ipa.yml`
  - 工作流名称：`Build Unsigned iOS Liquid Glass IPA`
  - 手动触发参数：`runner`（默认且推荐保持 `macos-15-intel`）
  - 产物 Artifact 名称：`TauriTavern-LiquidGlass-unsigned-ipa`
  - 解压后文件：`TauriTavern-LiquidGlass-unsigned.ipa`（未签名，需用户自行侧载）
- 可导入的苹果音乐风网页主题：`themes/iOS-LiquidGlass-AppleMusic.json`
- 内置主题：`default/content/themes/iOS Liquid Glass.json`

### 2. 本修改版相对原版（`9e19cdf`）全部 18 个改动/新增文件
- **CI 构建流程**
  - `.github/workflows/build-unsigned-ios-ipa.yml`
- **主题资源**
  - `default/content/themes/iOS Liquid Glass.json`
  - `themes/iOS-LiquidGlass-AppleMusic.json`
- **Rust 依赖与契约**
  - `src-tauri/crates/tauritavern/Cargo.toml`
  - `src-tauri/crates/tt-contracts/src/window_layout.rs`
- **iOS 原生顶栏 / 底栏 / QR 条 / 窗口宿主**
  - `src-tauri/crates/tauritavern/src/infrastructure/ios_webview.rs`
  - `src-tauri/crates/tauritavern/src/platform/ios_drawer_bar.rs`（浮动液态玻璃顶栏、长按滑块、3 种顶栏模式、正圆/药丸底框、三点菜单自定义与调序）
  - `src-tauri/crates/tauritavern/src/platform/ios_input_bar.rs`（底栏液态玻璃输入岛、横向 QR 胶囊条、三横杠/魔棒菜单、外边距/底边距/圆角持久化）
  - `src-tauri/crates/tauritavern/src/platform/ios_window_layout.rs`（WindowHost 宿主、安全区/边缘到边缘适配、样式与顶栏模式调度、防重入 `try_borrow`）
  - `src-tauri/crates/tauritavern/src/platform/mod.rs`
  - `src-tauri/crates/tauritavern/src/platform/window_layout.rs`
- **Tauri 命令与注册**
  - `src-tauri/crates/tauritavern/src/presentation/commands/window_layout_commands.rs`
  - `src-tauri/crates/tauritavern/src/presentation/commands/registry.rs`
- **前端桥接与样式**
  - `src/css/tauritavern-drawer-bar.css`
  - `src/scripts/drawer-bar.js`
  - `src/scripts/native-input-bar.js`（输入/QR/弹窗状态同步、用户设置总开关与「iOS 液态玻璃样式编辑」面板）
  - `src/tauri/main/bootstrap.js`
  - `src/tauri/main/kernel/invokes/tauri-commands.js`

### 3. 三种工作模式（没指定时默认走模式 1）
- **模式 1（默认）：帮我云端自编译拿到未签名 `.ipa`**
  1. 先检查你当前环境里有没有已登录的 `gh` CLI 或浏览器操作工具。
  2. **如果有**：在用户确认前先说明将要做的操作，获得同意后帮用户 Fork `Sushao20/TauriTavern`、启用 Actions、触发 `Build Unsigned iOS Liquid Glass IPA`（runner 选 `macos-15-intel`），然后给出运行链接并指导下载解压 `TauriTavern-LiquidGlass-unsigned.ipa`。
  3. **如果没有（或未登录）**：绝不要让用户在电脑上装 Mac / Xcode / Rust，直接用大白话一步一句带用户点 GitHub 网页：Fork → Actions 启用 → 选 `Build Unsigned iOS Liquid Glass IPA` → Run workflow → 等约 8–12 分钟变绿 → 下载解压 Artifact。
  4. 最后提醒用户：系统需 iOS 26.0+，装好后可去「用户设置」开关液态玻璃、微调边距/圆角，或按需导入 `themes/iOS-LiquidGlass-AppleMusic.json`。
- **模式 2：同步上游新版 TauriTavern 并保留液态玻璃**
  - 把 `upstream`（`Darkatse/TauriTavern`）的新提交合并/变基进来，重点核对上述 18 个文件是否冲突；优先保留上游逻辑修补和液态玻璃原生层；改完跑 `node --check src/scripts/native-input-bar.js` 和 `git diff --check`，经用户同意后再推送触发云端 CI 编译。
- **模式 3：按我的喜好微调默认参数后重编**
  - 先告诉用户大多数外观参数（顶栏模式、左右外边距、底部静置距底边、底栏最大圆角、按钮增减与顺序）**装好后在 App 里就能直接改，不用重编**。
  - 如果用户确实想改代码默认值，只改对应文件（例如 `ios_input_bar.rs` 的 `DEFAULT_SIDE_MARGIN` / `DEFAULT_RESTING_BOTTOM` / `DEFAULT_BOTTOM_RADIUS` 或 `ios_drawer_bar.rs` 的 `DEFAULT_PINNED_IDS`），做最小检查后再经用户同意提交并触发 CI。

### 4. 安全与沟通底线
- **绝不**向用户索要 GitHub 明文密码、私人访问令牌（Token）或 Apple ID 密码。
- **绝不**尝试绕过登录、两步验证（2FA）或任何验证码；遇到需要登录或验证的步骤时停下来让用户自己完成。
- **绝不**提供或代发已签名的 `.ipa` 包或共享证书。
- 如果用户环境没有 `rustc` / `cargo` / Xcode，明确说“本地不能直接编译 iOS”，不要假装编译成功，必须以 GitHub Actions 真实构建结果为准。
- 如果 CI 遇到临时网络/DNS 错误，提示直接点 `Re-run all jobs` 重跑一次。

现在先用一两句大白话告诉我你准备怎么帮我（默认按模式 1 开始），如果我要换模式 2 或模式 3 我会告诉你。
````

---

## 五、常见问题（FAQ）

1. **云端打包报错了怎么办？**
   - 先点进红色叉号看一眼报错原因：如果是类似 `dns error`、`failed to lookup address` 或拉取依赖超时，多半是 GitHub 免费机器临时抽风，直接点右上角 **`Re-run all jobs`** 重跑一次就行。
2. **切到「原版全展开模式」后，右上角三点按钮没了，怎么改回去？**
   - 打开顶栏里的 **「用户设置」** → 展开 **`iOS 液态玻璃样式编辑`** → 把「顶栏显示模式」改回「标准模式」或「左上角收起模式」即可。
3. **装好了，但界面还是原版，没有液态玻璃？**
   - 依次检查两件事：① 手机系统是不是 **iOS 26.0 或更高版本**；② 「用户设置」最上面的 **`启用 iOS 液态玻璃界面`** 开关有没有勾上。
4. **新版 `.ipa` 覆盖安装失败怎么办？**
   - 先在旧版里备份好聊天记录/角色卡/预设等数据，再卸掉旧版重新安装新版（未签名侧载有时会因为签名变化或包体更新限制导致无法直接覆盖）。
