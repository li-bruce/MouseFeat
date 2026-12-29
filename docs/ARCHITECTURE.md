# MouseFeat 的实现选择与验证边界

## 先确定用户和宠物各自控制什么

用户控制真实光标、点击和拖选。桌宠在同一屏幕的透明小窗里运动。鼠标状态决定触发哪种动作，宠物包决定该动作长什么样。未来换成鱼、水母或机械装置，只需要制作相应帧条。程序没有绑定任何 AI 服务，素材可以来自不同绘制工具。

[Cat cursor 官网](https://www.catcursor.space/)和[交互演示](https://play.catcursor.space/)展示了移动、点击、滚轮、拖动、摇晃和静止反馈。官网也说明了画稿、代码与动画的权属。[另一款客户端的第三方声明](https://github.com/0xlau/CatCursor/blob/main/THIRD_PARTY_NOTICES.md)明确区分客户端许可和作者动画的授权。MouseFeat 独立绘制黑猫和蓝鸟，未引入参考站或仓库里的角色、动画模块与程序代码。

## 开源项目调研

以下为公开文档和仓库内容对比，未安装、运行或测量这些项目。表中最后一列是针对本项目的设计判断。

| 项目 | 可核实的路线 | 对当前项目的启发 |
|---|---|---|
| [Nemo-TuTu/CatCursor-Native](https://github.com/Nemo-TuTu/CatCursor-Native) | 原生 C++、透明窗口、可调跟随、动画姿态、高刷与空闲策略 | 让头、躯干和尾部按不同速度转向。屏幕更新与角色姿势分开 |
| [libook/CatCursor-Windows](https://github.com/libook/CatCursor-Windows#工作方式与隐私) | Win32 分层窗口、WIC 解码、构建时烘焙帧图 | 小窗口和解码缓存值得借鉴。面向普通创作者要保留运行时导入能力 |
| [ZJ010700/CatCursor-Lite](https://github.com/ZJ010700/CatCursor-Lite) | Windows C++、DirectComposition、WebView2 | 适合已有网页引擎的项目。本机已有 .NET Framework，采用原生窗口与独立绘制线程，减少运行依赖 |
| [adryd325/oneko.js](https://github.com/adryd325/oneko.js) | 浏览器里的轻量跟随猫、精灵动作 | 保留简单的换图方式。把角色帧率和鼠标位置更新率独立设置 |
| [iiviie/cursor-pets](https://github.com/iiviie/cursor-pets) | Rust 与 Tauri、桌面穿透、可添加精灵图 | 把宠物选择、预览和参数调节放入同一窗口，逐帧检查素材后再启用 |

## 工程结构

```text
src/
  Program.cs          单实例、托盘、窗口和应用生命周期
  Desktop/
    NativeOverlay.cs  鼠标采样、显示器信息、穿透窗口
    NativeFrameTimer.cs  高精度定时、消息唤醒
    Overlay.cs        独立 STA 线程、调度与隐藏
    NativeSurface.cs  可复用 PArgb DIB、分层窗口提交
    Companion.cs      线程间配置快照和每帧编排
    CursorGuard.cs    落点和前方路径的透明处理
  Animation/
    Motion.cs         轨迹、速度、步态、动作事件、Pose
    Artwork.cs        原创矢量骨架、单图贴纸、逐帧绘制入口
    Clips.cs          ZIP 校验、动作选择、帧序与镜像
  Packs/              造型、偏好、PNG 校验、序列拼合与导出
  Studio/             WPF 工坊、预览画布、造型编辑和逐帧检查
pets/                 三个参数化原型
examples/             蓝羽的八张帧条和 ZIP
templates/            空白帧条、锚点与分格参考线
tests/                C# 自动检查与性能采样
tools/                蓝羽、模板与 GIF 的可复现生成程序
```

## 从输入到画面

1. 独立线程读取物理坐标和鼠标状态。用 [Raw Input](https://learn.microsoft.com/en-us/windows/win32/api/winuser/ns-winuser-rawinputdevice) 接收鼠标短按和滚轮增量，仅注册鼠标。系统继续正常投递输入。应用没有键盘监听、光标替换或鼠标定位操作。
2. 根据实际时间间隔做指数平滑。跟随响应调节收敛速度，移动距离推动步态，快速移动时限幅至每秒 5.1 个周期。转向使用最短角差，脸部领先，躯干和尾巴随后转动。跨屏跳变有最大落后距离，屏幕边角会影响朝向。
3. 黑猫按关节和曲线路径实时绘制。动画包根据动作名、时间和 FPS 选择 PNG 源矩形。冲刺进入和退出使用不同阈值，减少临界速度来回换动作。点击、翻滚和摇晃由事件触发，按素材时长播放，拖动和新事件可以打断。没有重绘的帧就无法产生真正的新姿势。
4. 检测鼠标上一次位置到当前位置的连线，再沿运动方向预判是否迎面穿过宠物。触发后用 225 毫秒绕到指针另一侧，按屏幕余量选取侧跳方向。收爪、转身和落地回弹与不透明度同步变化。两次起跳至少间隔 370 毫秒，拖动时不触发。逐帧动画和贴纸共用弧线、倾斜和落地变形。
5. 所有画法共享透明保护区。落点半径 15 个逻辑像素，按下时扩大到 22。通常沿运动方向保护未来约 85 毫秒的直线路径，最多 140 个逻辑像素。起跳时始终保留落点保护，并在 65 毫秒内逐步恢复前方保护长度，避免直接切掉正在跃起的身体。整体不透明度逐帧平滑变化，拖选时渐变到 30%。输入预测无法提前知道用户下一次转弯或想点哪个控件。
6. [分层窗口](https://learn.microsoft.com/en-us/windows/win32/winmsg/window-features#layered-windows)使用 WS_EX_TRANSPARENT 和 WS_EX_NOACTIVATE，命中测试返回 HTTRANSPARENT。即使画面来不及跟上鼠标，输入仍由下面的应用处理。工坊本身是正常的可交互设置窗口。
7. 重用透明位图、绘图对象和解码后的帧条。按显示器报告的刷新率调度，上限 240 Hz，使用[高精度等待计时器](https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-createwaitabletimerexw)。通常静止 2 秒后降到 30 Hz，10 秒后降到 15 Hz，按当前帧条需要和入睡过渡提高下限。暂停时隐藏窗口并注销鼠标接收，恢复时重新注册。

## 验证范围

- `-Test` 检查 30、60、120、144、240 Hz 的模拟轨迹、静止、唤醒、拖动、边角、摇晃和前方 16 个运动方向的透明像素。另在 60、120、144 Hz 模拟输入下检查蓝羽点击、滚轮、摇晃的帧序和结束时机。
- 素材检查覆盖尺寸、透明度、错误包、序列与横条混合、动作缺失回退、同名保护、偏好读写和导出回读。工坊测试创建实际 WPF 控件，试播、逐帧检查、另存并切换宠物。
- `-Desktop` 创建真实 Win32 窗口，核对系统命中测试、窗口样式、前台焦点、Raw Input 注册以及暂停恢复。计时阶段按合成轨迹绘制黑猫并通过 UpdateLayeredWindow 提交，最终全局透明度设为零以减少干扰。另检查 WPF 窗口创建、隐藏、再次显示与退出。
- [本次实测记录](VERIFICATION.md)区分绘图时间、提交间隔和屏幕呈现。独占全屏、跨机器远程桌面、触摸板特殊驱动、多屏混合 DPI 与实际高刷体验仍需对应硬件验证。

## 进一步扩展

现有版本对任意角色开放八种输入触发、每动作帧率与单一水平镜像轴。对于水母、鸟类和四足动物，优先继续使用帧包。要增加上下视角、每帧独立时长或新输入事件，建议在下一版声明格式版本与回退规则，保留 v1 读取路径。若需要鳍、翅膀等连续变形，再为相应种类增加独立的程序化骨架。
