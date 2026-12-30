using System.Text;
using System.Windows;
using System.Windows.Controls;

namespace MouseFeat
{
    internal sealed partial class Studio
    {
        // GLB animation bindings and the procedural cat's joints have separate
        // editors. Both live in the 3D library and share a model import guide.
        sealed class ModelsWorkspace : Workspace
        {
            internal ModelsWorkspace()
            {
                Name="3D";
                Accent="#354F73";
                Tint="#E4EDF9";
                ImportTitle="导入模型";
                ImportHint="导入 GLB 模型、关节配置或 3D 作品";
                Filter="三维模型与作品|*.glb;*.rig.json;*.pet.json|GLB 模型|*.glb|关节配置|*.rig.json|桌宠作品|*.pet.json";
                ExampleTitle="墨团关节示例";
                ExampleCaption="查看 15 组动作与关节关键帧";
                GuideTitle="Blender 制作指南";
                GuideCaption="蒙皮、动作命名与 GLB 导出";
                KitCaption="麦芽源工程、骨架与导入示例";
            }
            internal override int Count(Studio owner){return 3;}
            internal override void Populate(Studio owner,string query)
            {
                owner.AddCard(owner.originals[0],0,null,false,query);
                owner.AddCard(null,0,null,true,query);
                owner.AddCard(owner.originals[0],1,null,false,query);
            }
            internal override Pet Example(Studio owner,Options opt)
            {
                opt.Cat3D=true;
                opt.CatRig=Encoding.UTF8.GetString(Import.Resource("InkCatRig.json")).TrimStart('\uFEFF');
                return ProjectProfile.Snapshot(owner.originals[0],opt,owner.Unique("墨团 · 关节示例"));
            }
            internal override void Guide(Studio owner)
            {
                var image=owner.DogPortrait();
                owner.Page(true);
                owner.SelectSection(owner.Btn("Interactions"),false);
                owner.Btn("Interactions").IsEnabled=true;
                owner.Btn("AiSettings").Visibility=Visibility.Collapsed;
                owner.Get<ContentControl>("SettingsHost").Visibility=Visibility.Collapsed;
                owner.Label("PageTitle").Text=GuideTitle;
                owner.Get<Grid>("ModelGuide").Visibility=Visibility.Visible;
                owner.Get<Image>("GuideArt").Source=image;
            }
        }
    }
}
