# 黑炭的 3D 网页试玩

[线上试玩](https://liblog.vip/MouseFeat/)使用项目内置的 3D 猫、关节和动作。静态站点在 `docs/`，这里是单独编译的 Rust 入口和回归测试。更新网站不需要发布 Windows 版本。

## 整页试玩

在「桌宠互动」里调整停稳半径，勾选「显示范围」看实线内圈和虚线外圈。实线内的小幅移动不会打断动作。在两圈之间连续停留约 150 毫秒才恢复跟随，直接越过外圈会立即响应。网页版的跟随间距为 22 个场景单位，半径可选 4–11，按视口缩放。调整仅在本页生效，不会写入 Windows 的个人库。

页首的大猫循环演示动作。移动鼠标或轻点网页，会出现独立跟随的黑炭。一直滚到页尾都能玩。右下角的「桌宠互动」可换玩具、换毛色、固定位置、切换阅读避让或直接试播注视指针等动作。旁边的暂停键可隐藏或恢复桌宠，页首演示有独立的暂停键。系统偏好减少动态效果时默认暂停。

| 在本页操作 | 黑炭的反应 |
| --- | --- |
| 在空白处单击 | 激光笔探爪，毛线球拍球，逗猫棒扑玩 |
| 双击 | 附近扑玩，拉开距离再双击会提速追赶 |
| 快速连击四次 | 钻进传送门，从指针旁出来 |
| 在空白处长按半秒，或按住拖动 | 长按蜷睡，拖动时起身追赶，停稳再伸爪。松开后快速来回晃动指针会让它头晕 |
| 停稳后上下滚动 | 左右追尾，网页照常滚动。奔跑中忽略追尾 |
| 三连击或双击中键 | 原地固定，再用相同手势解除。固定时忽略其他鼠标指令，继续随机休息 |
| 拉开距离，等它追到指针附近 | 站稳后随机扑击、快速转圈或探爪，每次追赶只触发一次 |
| 在落点附近轻微移动 | 眼睛先看过来，头跟着转，尾尖轻摆。正在做的动作照常完成。缓慢移出这小片区域也能重新引导它 |
| 指针在文字上停留 | 尝试靠近段落上角。移向另一侧、路径和上方空间合适时腾空跨越 |
| 停稳约五秒 | 随机注视指针、张望、伸懒腰、舔毛等。固定或停在文字旁时跳过注视。在段落旁有空位时也能休息，阅读同一段不会反复打断它 |

`Ctrl + Alt + K` 或 `F` 固定和召回，`Ctrl + Alt + R` 切换阅读避让，`Ctrl + Alt + P` 暂停隐藏，`Ctrl + Alt + T` 切换玩具。浏览器或系统可能保留部分组合键和中键。右下角面板可直接操作。

点击面板的全屏按钮，可进入单独的放大视图。点「环视 360°」再左右拖动，从不同方向观察姿势。聚焦画面后可用方向键移动玩具或旋转视角，空格探爪，回车扑玩，Esc 返回。手机上普通页面保留纵向滚动，自由拖动可用全屏模式。

试玩只响应这个网页。链接、控件和正文保留原来的点击、滚动和选字行为。查看大图时暂停试玩。跨应用跟随、导入 GLB 和个人库由 Windows 版提供。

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
| [src/lib.rs](src/lib.rs) | 复用桌面版的 `Volume`、`Motion`、`Arrival`、关节采样、猫咪动作和手势过渡。为网页设置待扑姿势、配色和观察角度，每个实例持有一只猫 |
| [play.js](../docs/site/play.js) | 整页桌宠、控制面板、玩具物理、全屏与旋转。用视口坐标定位，页面隐藏、隐藏桌宠、查看大图或熟睡后停绘 |
| [gestures.js](../docs/site/gestures.js) | 在页面捕获阶段被动观察指针和滚轮。分辨点击、拖动、长按与固定手势 |
| [reading.js](../docs/site/reading.js) | 停留后测量指针下一个文本块的 DOM 范围，选角落或淡出。根据当前追逐进度计算腾空高度，不读取屏幕像素 |
| [showcase.js](../docs/site/showcase.js) | 独立的页首动作演示。只为玩具设定路径，由追逐逻辑驱动角色。离开视口时停绘 |
| [channel.js](../docs/site/channel.js) | 为两个实例分别创建绘图通道并处理 Worker 降级 |
| [renderer.js](../docs/site/renderer.js) 与 [worker.js](../docs/site/worker.js) | WebAssembly 在 CPU 计算 3D 深度和光照，Canvas 提交局部 RGBA。支持时把绘图移到 Worker，保持最多一帧在途。缺少可转移画布时改在主线程绘制 |
| [poster.mjs](poster.mjs) | 从实际模块的初始姿势生成透明 PNG，供加载中和加载失败时显示 |

`draw` 的时间单位为秒，鼠标与返回的头部锚点用逻辑坐标。光栅倍率单独传入，变更分辨率不改变步幅。输出像素地址在下一帧前有效。切换动作仅发一次命令，持续播放传入 0。环视使用姿态副本，追逐轨迹和时钟保持独立。

整页试玩在创建实例后调用一次 `reactions(seed)` 开启到达动作。页首展示沿用固定时间线。`quiet_x`、`quiet_y` 与 `quiet_radius` 返回当前停稳区的圆心和半径，半径为零表示未锁定。网页与桌面共用这套判定。网页跟随间距较小，半径上限为 11 个逻辑单位。静止计时和跟随使用同一个圆心，指针逐步移出也能正常追赶。

## 重新生成捉迷藏演示

在仓库根目录用本机 Rust 和带 libx264、libwebp 的 FFmpeg 运行以下命令。网页播放一条 10 秒的静音循环，滚出画面会暂停。开启减少动态效果或视频加载失败时使用同一首帧。

```sh
cargo run --release --manifest-path web/Cargo.toml --locked --example peek
ffmpeg -y -i docs/site/folder.mp4 -vf scale=1404:846:in_color_matrix=bt709 -frames:v 1 -c:v libwebp -quality 95 -compression_level 5 docs/site/folder.webp
```

渲染器使用黑炭的 3D 骨架和步态，以三倍尺寸绘制，再缩小至 1404 × 846、每秒 60 帧。文件夹的透明轮廓直接决定遮挡。前后换层时会检查相邻帧，身体与道具重叠则停止导出。修改道具轮廓请编辑 `examples/peek/folder.rs`。在生成命令后加 `-- 114 320 535` 可只输出指定动作帧的 PNG，帧号为原时间轴的 0 至 599，播放从第 114 帧开始。

## 验证

```sh
cargo test --manifest-path web/Cargo.toml --locked --lib
node web/check-ink.mjs
python web/check-page.py
python web/check-page.py --live
```

页面测试需要 Python Playwright 与 Chromium。默认只在本机临时端口提供静态文件，并覆盖 Worker 不可用、加载失败重试和减少动态效果模式。`--live` 检查已发布页面。`--shots build/web-shots` 可保存桌面和移动端截图。
