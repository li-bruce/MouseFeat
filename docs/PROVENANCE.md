# 代码、动画和示例素材从哪里来

MouseFeat 仓库对自有代码、画稿、模板和示例采用 [MIT 许可](../LICENSE)。依赖的许可与署名汇总在 [THIRD_PARTY_NOTICES.txt](../THIRD_PARTY_NOTICES.txt)。其他作者的作品、产品名称、品牌标记和用户导入的文件各有其权利归属。要公开自己的桌宠包，请先核对其中每份模型、贴图和动画的分发权限。

## 可以在源码中核对的内容

以下路径从源码仓库根目录起算。Windows 单文件版 `MouseFeat.exe` 内含运行组件和许可声明。完整 ZIP 另附模板、示例与说明，完整的生成脚本随源码提供。

| 内容 | 实现或生成方法 |
| --- | --- |
| 2D 实时猫、3D 关节猫 | `native/src/art/cat.rs`、`native/src/volume.rs` 和 `native/src/volume/` 绘制身体。步态、探爪、追尾与自由行为由程序计算。配色与动作参数见 [2D 样例](../examples/cat-2d.pet.json)、[3D 样例](../examples/cat-3d.pet.json) 和 [关节文件](../examples/ink-cat.rig.json) |
| 逐帧猫、蓝羽与绘制模板 | [离线制作页](../templates/creator.html) 绘制并打包示例帧条。`tools/MakeBird.cs` 绘制蓝羽，`tools/MakeGuides.cs` 生成参考线与空白格 |
| 麦芽的网格、骨骼与动画 | `tools/blender_dog.py` 创建几何体、顶点颜色、骨架和动作，导出 [Blender 工程](../examples/dog/dog.blend) 和 [GLB](../examples/dog/dog.glb)。墨团的[关节编辑脚本](../templates/blender/mousefeat_rig.py)另行提供 |
| 工坊画面与动画演示 | `build.ps1 -Test -Demo` 生成工坊截图和图标。`tools/feline_preview.py` 调用工坊渲染库录制[猫咪动作](feline.gif)。跨文字演示使用项目自己的渲染器。`tools/BuildPreviews.ps1` 用合成轨迹回放追逐、激光点和鱼群。`tools/motion_compare.py` 对照两版工坊的输出 |

[交互设计调研](ARCHITECTURE.md)中的 Cat Cursor 等项目，以及[猫咪动作参考](FELINE.md)中的照片和影片，供读者了解行为和动作节拍。上述生成流程无需获取这些项目的源码、角色帧或网页脚本。历史静态宣传图可沿 Git 记录追溯到加入仓库的版本，单凭提交记录无法确认原始创作过程。

## 依赖与制作工具

- Windows 版本的 Rust 依赖以 `native/Cargo.lock` 和目标平台实际选用的构建树为准。许可文件保留了 [tiny-skia 的 BSD 条款](https://github.com/linebender/tiny-skia/blob/v0.11.4/LICENSE)、[Rust 工具链声明](https://rust-lang.org/policies/licenses/)以及 [GCC 运行库例外文本](https://gcc.gnu.org/onlinedocs/gcc-13.4.0/libstdc%2B%2B/manual/manual/license.html)等内容。
- 工坊调用系统提供的 .NET Framework、WPF 和本机字体。图片和视频中可见排版后的文字，便携包不附带字体文件。字体文件与渲染输出的不同使用场景见[微软字体说明](https://learn.microsoft.com/en-us/typography/fonts/font-faq)。
- Blender、Aseprite、Pillow 和 FFmpeg 等用于创作、导入示例说明或生成演示。便携包不捆绑这些工具的安装程序、编辑器或编码器。

## 发布前怎样复核

在 Windows 源码目录中，先审查并将准备发布的新文件加入 Git，尤其要检查 `templates`、`examples`、`pets` 和 `docs` 中有无私人草稿。使用与构建相同的 Rust 工具链和 Cargo 缓存。检查脚本可用 Python 3.14 运行，Python 3.10–3.13 需要另装 `zstandard` 来读取压缩的 Blender 工程。

```powershell
.\build.ps1 -Test -Package -OutputDirectory build\release-check
python -B tools/audit_release.py build\release-check\MouseFeat-Windows-x64.zip
```

检查脚本离线核对依赖名称、版本与许可表达式，检查构建目录中的未跟踪输入，逐项比对发布包与本次构建输出、源码目录中的公开文件。它还读取示例 ZIP 和解压后的 Blender 数据，查找常见用户目录、密钥标记和异常文件类型。脚本不执行导入的模型或脚本。依赖或工具链变更后，应先用 `tools/GenerateNotices.ps1` 更新声明，人工检查差异，再重新打包。

自动检查只能覆盖列出的规则。它无法判断一张图片是否获得授权、截图中是否含私人文字，或二进制文件是否可从源码逐字节复现。这些项目需要人工复核。
