# 墨团的 3D 网页试玩

[线上试玩](https://liblog.vip/MouseFeat/)使用项目内置的 3D 猫、关节和动作。静态站点在 `docs/`，这里是单独编译的 Rust 入口和回归测试。更新网站不需要发布 Windows 版本。

## 试玩

- 移动鼠标或拖动玩具。选激光笔时单击探爪，双击扑玩。可以切换毛线球、逗猫棒，或把毛色换成蜜橘和奶白。
- 点全屏按钮可逐个试播动作，滚轮控制左右追尾。打开「环视 360°」后左右拖动，从不同方向观察姿势。再按一次恢复追逐。点「蜷睡」后可点「唤醒」。
- 聚焦活动区后用方向键移动玩具或旋转视角，空格探爪，回车扑玩，Esc 返回。偏好减少动态效果时默认暂停。
- 浏览器只处理活动区内的输入。跨应用跟随、阅读避让、导入 GLB 和个人库由 Windows 版提供。

## 运行和构建

仓库已包含 `docs/site/ink.wasm` 和由同一模型渲染的 `ink.png`。在仓库根目录运行以下命令，打开 [本地预览](http://127.0.0.1:8080/)。浏览器读取模块需要 HTTP 服务。

```sh
python -m http.server 8080 --bind 127.0.0.1 --directory docs
```

改动渲染逻辑时，在根目录用 Rust、rustup 和 Node.js 22 或更新版本重新构建。以下为 PowerShell 示例，使用独立目标目录，发布前检查二进制内没有本机路径。

```powershell
rustup target add wasm32-unknown-unknown
$cache = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
$env:CARGO_ENCODED_RUSTFLAGS = @("--remap-path-prefix=$cache=/cargo", "--remap-path-prefix=$PWD=.", "--remap-path-prefix=$HOME=/builder") -join [char]31
cargo build --manifest-path web/Cargo.toml --locked --release --target wasm32-unknown-unknown --target-dir web/target
if ($LASTEXITCODE) { throw "WebAssembly build failed" }
Copy-Item web/target/wasm32-unknown-unknown/release/ink.wasm docs/site/ink.wasm
node web/check-ink.mjs
node web/poster.mjs
```

用同一提交的 Rust 源码、锁文件和生成的模块一起发布。若修改前后接口不兼容，同步更新页面、Worker 和渲染模块引用中的缓存版本。第三方许可见[项目声明](../THIRD_PARTY_NOTICES.txt)。

## 各层职责

| 路径 | 职责 |
| --- | --- |
| [src/lib.rs](src/lib.rs) | 复用桌面版的 `Volume`、`Motion`、关节采样、猫咪动作和手势过渡。为网页设置待扑姿势、配色和观察角度，每个实例持有一只猫 |
| [play.js](../docs/site/play.js) | 处理键鼠与触控、玩具物理、全屏与旋转。页面隐藏、离开可视区或熟睡时暂停绘制 |
| [renderer.js](../docs/site/renderer.js) 与 [worker.js](../docs/site/worker.js) | WebAssembly 在 CPU 计算 3D 深度和光照，Canvas 提交局部 RGBA。支持时把绘图移到 Worker，保持最多一帧在途。缺少可转移画布时改在主线程绘制 |
| [poster.mjs](poster.mjs) | 从实际模块的初始姿势生成透明 PNG，供加载中和加载失败时显示 |

`draw` 的时间单位为秒，鼠标与返回的头部锚点用逻辑坐标。光栅倍率单独传入，变更分辨率不改变步幅。输出像素地址在下一帧前有效。切换动作仅发一次命令，持续播放传入 0。环视使用姿态副本，追逐轨迹和时钟保持独立。

## 验证

```sh
cargo test --manifest-path web/Cargo.toml --locked --lib
node web/check-ink.mjs
python web/check-page.py
python web/check-page.py --live
```

页面测试需要 Python Playwright 与 Chromium。默认只在本机临时端口提供静态文件，并覆盖 Worker 不可用、加载失败重试和减少动态效果模式。`--live` 检查已发布页面。`--shots build/web-shots` 可保存桌面和移动端截图。
