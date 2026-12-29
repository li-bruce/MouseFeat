# MouseFeat · 桌宠工坊

[下载 Windows x64 便携包](https://github.com/li-bruce/MouseFeat/releases/latest/download/MouseFeat-Windows-x64.zip) · [更新记录](https://github.com/li-bruce/MouseFeat/releases) · [制作自己的动画](docs/ANIMATION.md)

Windows x64 鼠标桌宠。默认的黑猫“墨团”会在光标旁迈步、伸爪、翻滚和蜷睡。程序保留系统指针，跟随窗口不接收点击、不抢焦点。支持独立的逐帧动画包，角色的体态、动作和节奏可以完全不同。

**v0.2.0** 将桌面常驻部分移到 Rust 和 Win32。直接运行 `MouseFeat.exe --tray` 只加载当前角色。工坊独立运行，关闭窗口会释放编辑器、预览与整个宠物库。启用「熟睡后暂停绘制」时，入睡过渡完成后保留最后一帧，鼠标活动会唤醒桌宠。详见[实测内存、帧耗时与测试方法](docs/VERIFICATION.md)。

![枫糖遇到鼠标反向穿越时的侧跳慢放](docs/pass.gif)

鼠标迎面划过时，枫糖会收爪、侧跳、回弹，透明度随动作渐变。实际动作约 225 毫秒。按住拖选时，桌宠会变淡，让出鼠标落点。动图由实际动画引擎离线回放。

## 运行

- 从发布包完整解压，双击 `MouseFeat.exe`。请保留同目录的 `MouseFeat.Studio.exe`。面向 Windows 10/11 x64，工坊需要 .NET Framework 4.8。未做代码签名。升级时先从托盘退出旧版，再解压新版，原有本地设置和宠物可继续使用。
- 在「我的桌宠」选择角色。点击画面下方的动作试播，在预览区移动、点击或滚动鼠标也能试用。鼠标移入工坊时会隐藏实际叠加层，移出后恢复。
- 点击「应用到桌面」。关闭工坊窗口后保留桌宠。双击托盘猫头重新打开工坊，右键可暂停、恢复或退出。再次启动也能找回窗口。直接进入托盘可使用 `MouseFeat.exe --tray`。
- 内置墨团、枫糖、雪绒和蓝羽。前三只共用一套四足动画。蓝羽有独立的 8 组动作、70 帧画稿。
- 本地离线使用，设置和导入的宠物保存在 `%LocalAppData%\MouseFeat`。不需要管理员权限，不修改系统鼠标方案，不保存鼠标轨迹。

## 自己制作

![同一条模拟轨迹下的黑猫和蓝鸟](docs/preview.gif)

| 你想做什么 | 从哪里开始 |
|---|---|
| 快速改变四足动物的造型 | 「造型编辑」可改耳朵、尾巴、花纹、颜色和比例。修改后另存为新宠物 |
| 让一张画跟着鼠标走 | 拖入透明 PNG。整张图片会弹动、旋转，单张图没有独立的四肢动作 |
| 自制整套动作 | 打开「动画制作指南」，选运动方式和动作，导出制作模板。画好后把含 PNG 序列或横条与 `pet.json` 的目录拖入工坊。按动作试播、暂停、逐帧检查后保存 |
| 交给 AI 或动画师绘制 | 解压后双击 [templates/creator.html](templates/creator.html)，可复制角色定稿、当前帧或整组动作的提示词。另有[帧规格和关键帧安排](docs/ANIMATION.md)与[空白画布](templates/README.md) |
| 直接改一个完整示例 | [蓝羽源帧条](examples/蓝羽/) · [可导入的 ZIP](examples/蓝羽.zip) · [造型包说明](docs/PACKS.md) |

**快速试做**　复制 [pet.json](templates/128px/pet.json) 到新目录，在其中创建 `idle` 子目录并放入两张 128 × 128 透明图，命名为 `0001.png`、`0002.png`。把新目录拖进窗口即可。只导入已画好的动作，空白模板需要先绘制。移动、点击、拖动的图可以随后补充。分享时点击「导出宠物包」。

![桌宠工坊](docs/studio.png)

## 源码构建

安装稳定版 Rust Windows x64 工具链，并确保 `cargo` 在 PATH 内。工坊使用系统的 Framework64 编译器和 WPF。首次构建由 Cargo 按 `native/Cargo.lock` 获取依赖。本次发布使用 Windows GNU 工具链。以下命令在源码根目录运行。

```powershell
.\build.ps1 -Test -Package                   # 双进程程序、Rust 与工坊测试、发布 ZIP
.\tools\TestNative.ps1 -Pet Both -Editor -MeasureCpu  # 原生轨迹、睡眠、唤醒、工坊关闭和重开
.\tools\MeasureResident.ps1 -Pet Both       # 真实托盘进程，采样时保持键鼠静止
.\build.ps1 -ChecksOnly -Desktop -Soak -Demo # 旧版 C# 对照测试、压力测试与预览截图
```

实机测试需要已登录的交互式 Windows 桌面和可写的临时目录。运行两项原生测试前请退出已有的 MouseFeat。测试不向其他程序模拟键鼠操作。`-Demo` 会重绘图标并在 `build` 输出工坊截图。详见[同类调研、工程结构和性能边界](docs/ARCHITECTURE.md)。

## 许可

本仓库的原创代码、宠物画稿、示例和模板采用 [MIT 许可](LICENSE)。依赖项见[第三方许可](THIRD_PARTY_NOTICES.txt)。外部参考项目和用户自行导入的素材保留各自的许可。
