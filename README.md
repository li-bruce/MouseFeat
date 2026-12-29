# MouseFeat · 桌宠工坊

[下载 Windows x64 便携包](https://github.com/li-bruce/MouseFeat/releases/latest/download/MouseFeat-Windows-x64.zip) · [更新记录](https://github.com/li-bruce/MouseFeat/releases) · [制作自己的动画](docs/ANIMATION.md)

Windows x64 鼠标桌宠。默认的黑猫“墨团”会在光标旁迈步、伸爪、翻滚和蜷睡。程序保留系统指针，跟随窗口不接收点击、不抢焦点。支持独立的逐帧动画包，角色的体态、动作和节奏可以完全不同。

![枫糖遇到鼠标反向穿越时的侧跳慢放](docs/pass.gif)

鼠标迎面划过时，枫糖会收爪、侧跳、回弹，透明度随动作渐变。实际动作约 225 毫秒。按住拖选时，桌宠会变淡，让出鼠标落点。动图由实际动画引擎离线回放。

## 运行

- 从发布包解压，双击 `MouseFeat.exe`。源码目录中对应 `dist\MouseFeat.exe`。面向 Windows 10/11 x64，使用 .NET Framework 4.8。未做代码签名。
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
| 自制整套动作 | 从「制作指南」导出模板，把画好的 PNG 序列或横条与 `pet.json` 一起拖入。按动作试播、暂停、逐帧检查后保存 |
| 交给 AI 或动画师绘制 | [帧规格、关键帧安排和 AI 提示词](docs/ANIMATION.md) · [空白画布与参考线](templates/README.md) |
| 直接改一个完整示例 | [蓝羽源帧条](examples/蓝羽/) · [可导入的 ZIP](examples/蓝羽.zip) · [造型包说明](docs/PACKS.md) |

**快速试做**　复制 [pet.json](templates/128px/pet.json) 到新目录，在其中创建 `idle` 子目录并放入两张 128 × 128 透明图，命名为 `0001.png`、`0002.png`。把新目录拖进窗口即可。只导入已画好的动作，空白模板需要先绘制。移动、点击、拖动的图可以随后补充。分享时点击「导出宠物包」。

![桌宠工坊](docs/studio.png)

## 源码构建

源码项目自带 PowerShell 脚本，调用 Windows 的 Framework64 编译器，不需要下载第三方依赖。以下命令在源码根目录运行。

```powershell
.\build.ps1                         # 生成 dist\MouseFeat.exe
.\build.ps1 -Test                   # 动画、保护区、导入和工坊检查
.\build.ps1 -Soak -Desktop          # 入睡和唤醒压力测试，含真实窗口计时
.\build.ps1 -Desktop -Demo -Package # 实机窗口和性能测试、预览截图、发布 ZIP
```

实机测试需要已登录的交互式 Windows 桌面和可写的临时目录。测试不模拟鼠标操作。脚本会报告帧间隔和绘制耗时，`-Demo` 还会重新绘制图标和输出工坊截图至 `build`。详见[同类调研、工程结构和性能边界](docs/ARCHITECTURE.md)。

## 许可

本仓库的代码、原创宠物画稿、示例和模板采用 [MIT 许可](LICENSE)。外部参考项目和用户自行导入的素材保留各自的许可。
