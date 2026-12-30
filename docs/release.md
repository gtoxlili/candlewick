# 发布

版本号、tag 和安装包都不用手工处理。main 上每次推送只要改动了应用本身，`.github/workflows/build.yml` 就会算出新版本，构建 macOS 和 Windows 的安装包，发一个 GitHub Release。

## 什么算应用本身

`src`、`Cargo.toml`、`Cargo.lock`、`build.rs`、`Info.plist`、`icons`、`locales` 和 `assets`。只改 `docs/`、`showcase/`、`site/` 或 README 不触发构建。单改工作流、`tests/` 或 `rustfmt.toml` 可以触发 Windows 检查和构建。是否进入发布分支取决于当前版本的标签及其后累计的应用改动。

## 版本号

日常发布只递增修订号 `z`，次版本号 `y` 留给明确的阶段性发布：

- 自动发布：main 上有应用改动时，`feat:`、`fix:` 和其他提交都升 `z`，例如 `0.8.0 → 0.8.1`。一次发布只加一，不按提交数量累加。`!` 和 `BREAKING CHANGE` 也不再自动决定版本跨度。
- 阶段性发布：在 GitHub 的 **Actions → Build Candlewick → Run workflow** 中选择 `main`，将 `bump` 设为 `minor`，例如 `0.8.7 → 0.9.0`。允许在没有新应用提交时主动发布这个里程碑版本。
- 手动运行的默认选项为 `patch`。PR 和其他分支不会发布。

提交信息仍使用 Conventional Commits，方便阅读发布说明，但提交类型不再触发次版本号或主版本号递增。

机器人把新版本写进 `Cargo.toml` 和 `Cargo.lock`，提交 `chore: release vX.Y.Z` 并推到 main，安装包从这个提交构建。若工作流复用未打标签的版本，则从本次触发的提交构建。下次提交前先同步远端 main。

要跳到指定版本（比如 1.0.0），手动把这两个文件改成那个版本再推送。文件里的版本还没有对应的 tag，工作流就原样发布它，不再加一。

发布失败后同样复用文件中的版本号，即使重试时选择了 `minor`，也会先完成尚未打 tag 的版本。完成后再次手动选择 `minor`，才会升到下一个次版本。

## 产物

| 平台 | 安装包 | 签名 |
|---|---|---|
| macOS，Apple 芯片 | `Candlewick_<版本>_aarch64.dmg` | Developer ID 签名，应用和 DMG 都经过公证并装订票据 |
| Windows x64 | `Candlewick_<版本>_x64-setup.exe` | 暂未签名 |
| 自动更新 | `latest.json`、`Candlewick_<版本>_aarch64.app.tar.gz` | 更新包和 Windows 安装包都用更新密钥签名 |

两个平台都在 GitHub 托管的机器上构建。构建前对整个工作区运行 `cargo clippy --locked --workspace --all-targets -- -D warnings` 与 `cargo test --locked --workspace`，包含独立的绘制 crate。macOS 还检查 `cargo fmt --all --check`、离屏视图和 AppKit 状态项。

本地体验使用 `cargo run --release --locked --features preview`，详见 [使用指南](guide.zh-CN.md#从源码运行)。该构建使用单独的身份和配置，不参与自动更新、登录启动、账户与本机助手接入。发布包使用默认特性，不带 `preview` 或 `test-support`。

全部成功后才创建 Release 和 tag。Release 说明里依次是这次的提交、安装方法和两个安装包的 SHA-256。中途失败不会打 tag，下一次推送会原样重发这个版本，版本号不会跳。

## 自动更新

已安装的应用从 `https://github.com/gtoxlili/candlewick/releases/latest/download/latest.json` 读取最新版本。这个文件是每个 Release 的附件，按平台（`macos-aarch64`、`windows-x86_64`）列出更新包的地址、签名和格式（`app` 或 `nsis`）。macOS 的更新包是 `.app.tar.gz`，CI 确认应用已经装订了公证票据之后才打包，并解开检查一遍；Windows 直接用安装包。

`src/update/mod.rs` 只接受更高版本、当前系统与处理器架构对应的包，文件格式也要和该平台一致。清单和安装包都通过 HTTPS 获取。更新客户端用 [Reqwest 的 no_decompression](https://github.com/seanmonstar/reqwest/releases/tag/v0.13.6) 关闭自动解压，并请求原始内容。按发送的包字节验签，通过最终校验后才交给安装器。

验签公钥是 `src/update/mod.rs` 里的 `PUBLIC_KEY`，私钥和它的密码是 `release` 环境里的 `CARGO_PACKAGER_SIGN_PRIVATE_KEY` 与 `CARGO_PACKAGER_SIGN_PRIVATE_KEY_PASSWORD`，打包工具按这两个名字读取。换掉这对密钥，已经安装的版本就再也收不到更新，所以私钥和密码要另外妥善备份。

应用这边的逻辑在 `src/update/`：启动一分半后检查一次，之后每六小时一次；新版本下载并验证后，等到锁屏或显示器关闭、并且没有打开的窗口时才重新启动。macOS 上先解包到应用旁边的暂存目录，核对应用标识和版本，再换掉旧的 `.app`；换失败会还原旧应用。不想等的话，下拉菜单和设置页里都能立即重启。设置里关掉「自动更新」后，只在手动点「检查更新」时才会检查。

## 官网与下载

[candlewick.gtio.work](https://candlewick.gtio.work/) 与应用分开发版。Cloudflare 提供页面和图片。[Worker](../site/edge/downloads.mjs) 将 `/download/macos` 和 `/download/windows` 重定向到 GitHub 最新正式版的对应安装包。查询超时或标签不符合约定时，访客会进入 Releases 下载页。日常发布应用无需重新部署官网。若改动标签或安装包命名，请同步修改下载路由及测试。

用 Node.js 22.19 或更新版本从仓库根目录生成 `site/dist/`。这里包含可独立预览的完整站点。[打包脚本](../site/edge/build.mjs) 将页面、图片、响应头、影片索引和路由模块输出到 `site/edge/.cloudflare/output/v1/`。

```sh
node site/build.mjs
cd site/edge
node --test downloads.test.mjs
node build.mjs
npx --yes cf@1.4.0 deploy --prebuilt --dry-run
```

两部 MP4 存在私有 R2 桶 `candlewick-site-films`。Worker 根据索引把固定网址映射到影片的 SHA-256 文件名，跳章时只[读取所需的字节范围](https://developers.cloudflare.com/r2/api/workers/workers-api-reference/#ranged-reads)。只有首次部署或更换影片时才需要从 `site/edge/` 上传影片。保留旧版本引用的对象，方便回滚。上传和部署都使用已授权的 Cloudflare CLI 会话，或在运行时注入账户 ID 与具有相应权限的 API 令牌。

```sh
for film in ../../showcase/*.mp4; do
  digest=$(shasum -a 256 "$film" | cut -d ' ' -f 1)
  npx --yes cf@1.4.0 r2 objects put "$digest.mp4" --bucket-name candlewick-site-films \
    --file "$film" --content-type video/mp4
done
```

确认影片就绪后，在 `site/edge/` 运行 `npx --yes cf@1.4.0 deploy --prebuilt` 发布。上线后检查两个下载入口的跳转，核对目标文件与本次 Release。影片应返回 `video/mp4`，字节范围请求应得到 `206`。

## Pull request

PR 只构建和测试 Windows 安装包，不签名，也不发布；macOS 版需要签名，只在发布时构建。安装包在运行页面的 Artifacts 里保留 7 天，可以下载到 Windows 上试装。

## 签名凭据

macOS 安装包的签名和公证凭据，以及更新密钥，都放在 GitHub 的 `release` 环境里。这个环境只允许 main 使用，其他分支和 PR 都读不到。

打包工具从环境变量读证书和公证凭据（`APPLE_CERTIFICATE`、`APPLE_CERTIFICATE_PASSWORD`、`APPLE_ID`、`APPLE_PASSWORD`、`APPLE_TEAM_ID`），签名身份只读配置，所以工作流先把 `APPLE_SIGNING_IDENTITY` 写进 `Cargo.toml` 的 macOS 打包配置再打包。

签名还需要 Apple 的 Developer ID G2 中间证书。它是公开证书，构建时从 apple.com 下载，确认能链到系统信任的 Apple 根证书后再装进钥匙串。

## Windows 代码签名

还没有接入。未签名的安装包第一次运行时，SmartScreen 会提示「Windows 已保护你的电脑」，点「更多信息 → 仍要运行」即可，之后的更新不受影响。要接入的话，在 `Cargo.toml` 的 `[package.metadata.packager.windows]` 里用 `sign-command` 配置签名命令（命令里的 `%1` 代表要签名的文件，比如 Azure Artifact Signing），打包时程序和安装包会一起签名。
