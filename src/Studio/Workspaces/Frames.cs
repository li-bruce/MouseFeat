using System;
using System.IO;

namespace MouseFeat
{
    internal sealed partial class Studio
    {
        // The 2D workshop owns the vector and frame-pack workflows. No rig,
        // mesh mapper or Blender resources are needed to open its examples.
        sealed class FramesWorkspace : Workspace
        {
            internal FramesWorkspace()
            {
                Name="2D";
                Accent="#176C59";
                Tint="#E5F3ED";
                ImportTitle="导入作品";
                ImportHint="导入动作 ZIP、透明 PNG、Aseprite JSON 或 2D 作品";
                Filter="二维作品与素材|*.zip;*.json;*.png|动画包|*.zip|桌宠或 Aseprite|*.json|透明图片|*.png";
                ExampleTitle="墨团逐帧示例";
                ExampleCaption="查看 15 组动作与原始帧图";
                GuideTitle="动画制作指南";
                GuideCaption="画布、分镜、帧数与 AI 提示词";
                KitCaption="离线绘制工具与空白帧条";
            }
            internal override int Count(Studio owner){return owner.originals.Length+2;}
            internal override void Populate(Studio owner,string query)
            {
                foreach(var item in owner.originals)owner.AddCard(item,0,null,false,query);
                owner.AddCard(owner.originals[0],1,null,false,query);
                owner.AddCard(owner.originals[0],2,null,false,query);
            }
            internal override Pet Example(Studio owner,Options opt)
            {
                var example=Import.FromBytes(Import.Resource("kit/examples/ink-cat-2d.zip"));
                return ProjectProfile.Snapshot(example,opt,owner.Unique("墨团 · 逐帧示例"));
            }
            internal override void Guide(Studio owner)
            {
                var path=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"templates","creator.html");
                if(!File.Exists(path)){
                    var dir=Path.Combine(Packs.Root,"Guide");
                    Directory.CreateDirectory(dir);
                    path=Path.Combine(dir,"creator.html");
                    File.WriteAllBytes(path,Import.Resource("kit/templates/creator.html"));
                }
                System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo(path){UseShellExecute=true});
            }
        }
    }
}
