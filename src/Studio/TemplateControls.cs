using System;
using System.IO;
using System.Linq;
using System.Text;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using Microsoft.Win32;

namespace MouseFeat
{
    internal sealed partial class Studio
    {
        const string FrameExample="kit/examples/ink-cat-2d.zip";
        static readonly string[] ClipTitles=Clips.Titles.Concat(new[]{"追赶","提速","传送"}).Concat(Clips.FreeTitles).ToArray();
        static readonly string[] TemplateProps={"","laser","bait","wand","none"};
        readonly Button[] clipButtons=new Button[Motions.Length];
        readonly string[] descriptions=new string[Motions.Length];
        Pet samplePet;
        Options sampleOptions;
        int sampleIndex;
        string initialProjectName;
        bool fillingSample;

        void CreateTemplateControls()
        {
            Btn("DemoDog").Click+=(s,e)=>Try(LoadDog);
            Btn("Guide").Click+=(s,e)=>Try(Guide);
            Btn("Kit").Click+=(s,e)=>Try(ExportKit);
            Btn("Demo2D").Click+=(s,e)=>Try(()=>SelectExample(1));
            Btn("Demo3D").Click+=(s,e)=>Try(()=>SelectExample(2));
            Btn("DemoCurrent").Click+=(s,e)=>Try(()=>SelectExample(0));
            Btn("StoreProject").Click+=(s,e)=>Try(StoreProject);
            Btn("UseProject").Click+=(s,e)=>Try(()=>{StoreProject(); Apply();});
            Btn("DownloadDemo").Click+=(s,e)=>Try(DownloadAsset);
            Btn("ExportProject").Click+=(s,e)=>Try(ExportProject);
            Btn("EditRig").Click+=(s,e)=>Try(EditSampleRig);
            Btn("TestPointer").Click+=(s,e)=>Try(()=>TestClip(17));
            Btn("TestRun").Click+=(s,e)=>Try(()=>TestClip(8));
            Btn("TestSequence").Click+=(s,e)=>Try(()=>TestClip(16));
            Btn("TestRandom").Click+=(s,e)=>Try(()=>TestClip(15));
            var pointer=Get<ComboBox>("TemplatePointer");
            var active=Get<CheckBox>("ProjectInteractive");
            active.Click+=(s,e)=>{if(sampleOptions!=null)sampleOptions.ChasePlay=active.IsChecked==true;};
            pointer.ItemsSource=new[]{"沿用交互配置","激光点","鱼饵","逗猫棒","仅系统指针"};
            pointer.SelectionChanged+=(s,e)=>{
                if(fillingSample || sampleOptions==null || pointer.SelectedIndex<0)return;
                sampleOptions.ScenePointer=TemplateProps[pointer.SelectedIndex];
                Btn("TestPointer").IsEnabled=pointer.SelectedIndex!=0;
                if(pointer.SelectedIndex!=0)Try(()=>TestClip(17));
                else TestClip(0);
            };
            AddGroup("基础",0,4);
            AddGroup("交互",4,4);
            AddGroup("追赶",8,3);
            AddGroup("随机",11,4);
        }

        void AddGroup(string title,int start,int count)
        {
            var row=new DockPanel{Height=36};
            row.Children.Add(new TextBlock{Text=title,Width=40,Foreground=Color("#45665C"),
                FontSize=12,VerticalAlignment=VerticalAlignment.Center});
            var grid=new UniformGrid{Rows=1,Columns=count};
            for(int i=start;i<start+count;i++){
                int index=i;
                var b=clipButtons[i]=new Button{Content=ClipTitles[i],Margin=new Thickness(2,2,2,2),
                    Padding=new Thickness(1,1,1,1),FontSize=12};
                System.Windows.Automation.AutomationProperties.SetAutomationId(b,"Clip_"+Motions[i]);
                b.Click+=(s,e)=>Try(()=>TestClip(index));
                grid.Children.Add(b);
            }
            row.Children.Add(grid);
            Panel("ClipRows").Children.Add(row);
        }

        void OpenTemplates()
        {
            ShowTool(ToolPage.Templates);
            try{
                // Start with a working demo on a fresh install. An imported
                // work-in-progress always stays a single click away.
                SelectExample(scene!=0 || (!imported && !dirty && pet.Name==originals[0].Name &&
                    !options.Cat3D && pet.Name==baseline.Name)?1:0);
            }catch{CloseTools();throw;}
        }

        void SelectExample(int index)
        {
            KeepMeshSettings();
            bool sample=index!=0;
            var next=index==1?Import.FromBytes(Import.Resource(FrameExample)):index==2?originals[0]:pet;
            var settings=options.Copy();
            if(sample){
                settings.Scene=settings.SceneName="";
                settings.ScenePointer="laser"; settings.ChasePlay=true;
                settings.CatRig=""; settings.Cat3D=index==2;
            }
            if(index==2)settings.CatRig=Encoding.UTF8.GetString(Import.Resource("InkCatRig.json")).TrimStart('\uFEFF');
            stage.Change(next);
            samplePet=next;
            sampleOptions=settings;
            sampleIndex=index;
            stage.Cat3DAllowed=settings.Cat3D;
            Btn("DemoCurrent").IsEnabled=scene==0;
            Pick(Btn("Demo2D"),index==1);Pick(Btn("Demo3D"),index==2);Pick(Btn("DemoCurrent"),index==0);
            Label("PetName").Text=index==2?"墨团  ·  3D":next.Name;
            Label("PetType").Text=next.IsMesh?"GLB 模型":settings.Cat3D?"关节动画":Sprite(next)?"逐帧动画":"实时动画";
            Label("PetType").Visibility=Visibility.Visible;
            Label("TemplateIntro").Text=next.IsMesh?"点动作检查场景效果。用「动作映射」更换每种情境播放的 Blender 动画。":settings.Cat3D?
                "可单独调节关节，也可导出模板用 Blender 编辑。缺少的动作沿用内置姿态。":
                Sprite(next)?"仅待机必备。先做移动、冲刺和点击，再为互动、追赶和休息添加动作。":
                "先选动作检查效果。点「墨团 2D」或「墨团 3D」查看可编辑的完整示例。";
            initialProjectName=Unique(index==2?"墨团 · 立体":next.Name);
            Get<TextBox>("ProjectName").Text=initialProjectName;
            Btn("EditRig").Content=next.IsMesh?"动作映射":"编辑关节";
            Btn("EditRig").ToolTip=next.IsMesh?"分配 GLB 模型的动作":"编辑当前墨团的关节";
            Btn("EditRig").IsEnabled=settings.Cat3D||next.IsMesh;
            fillingSample=true;
            Get<ComboBox>("TemplatePointer").SelectedIndex=Math.Max(0,Array.IndexOf(TemplateProps,settings.ScenePointer));
            fillingSample=false;
            Btn("TestPointer").IsEnabled=settings.ScenePointer!="";
            Get<CheckBox>("ProjectInteractive").IsChecked=settings.ChasePlay;
            Btn("TestRandom").IsEnabled=ActivityPolicy.Weights(settings).Sum()>0;
            int[] counts=settings.Cat3D?RigEditor.FrameCounts(settings.CatRig):null;
            var map=next.IsMesh?MeshAsset.Bindings.Read(next.Mapping):null;
            int supplied=0;
            for(int i=0;i<Motions.Length;i++){
                var info=next.IsMesh?(String.IsNullOrEmpty(map.Clips[i])?"沿用":map.Clips[i]):Sprite(next)?stage.Info(Motions[i]):counts==null?"程序动作":
                    counts[i]>0?counts[i]+" 个关节关键帧":"内置或沿用";
                bool provided=next.IsMesh?!String.IsNullOrEmpty(map.Clips[i]):counts!=null?counts[i]>0:Sprite(next)&&!info.StartsWith("沿用");
                if(provided)supplied++;
                descriptions[i]=Motions[i]+"   ·   "+info;
                clipButtons[i].ToolTip=descriptions[i];
                clipButtons[i].Opacity=provided || (!next.IsMesh&&!Sprite(next)&&counts==null)?1:0.65;
            }
            Label("CoverageLabel").Text=next.IsMesh?"绑定 "+supplied+" / 15":Sprite(next)||counts!=null?"自制 "+supplied+" / 15":"内置动作";
            TestClip(12);
            Note("试播不影响桌面。导入 ZIP、Aseprite JSON 或 .rig.json，也可另存到个人库。");
        }

        void TestClip(int index)
        {
            for(int i=0;i<clipButtons.Length;i++)Pick(clipButtons[i],i==index);
            Play(index);
            Label("DemoLabel").Text=index<Motions.Length?ClipTitles[index]+"   ·   "+Motions[index]:
                index==15?"随机试播":index==16?"四项连播":"指针测试";
            Label("ClipDetail").Text=index<Motions.Length?descriptions[index]:
                index==17?"仅互动时显示道具，保留系统指针":index==15?"按当前权重抽取，试播已缩短等待":"张望 → 伸懒腰 → 洗脸 → 扑玩";
            if(index<8)Label("Tip").Text="点下方按钮可暂停或慢放";
        }

        void EditSampleRig()
        {
            if(samplePet.IsMesh){ShowMesh();return;}
            string data=sampleOptions.CatRig;
            int action=stage.Playing;
            if(sampleIndex==2 && (dirty || imported || pet.Name!=baseline.Name))
                throw new InvalidOperationException("请先回「桌宠工坊」保存手头的作品，再编辑 3D 示例。");
            if(sampleIndex==2){
                CloseTools();
                Choose(originals[0],false);
            }
            ShowRig();
            if(!String.IsNullOrWhiteSpace(data))Rig.Load(data);
            Play(action<Motions.Length?action:0);
        }

        internal Pet CurrentProject()
        {
            return ProjectProfile.Snapshot(samplePet,sampleOptions,Get<TextBox>("ProjectName").Text.Trim());
        }
        void StoreProject()
        {
            var project=CurrentProject();
            if(NameTaken(project.Name))throw new InvalidDataException("库中已有同名作品，请修改名称后再保存。");
            Packs.Save(project);
            library.Add(catalog.Remember(project));
            mine=true;
            Choose(project,false);
            Tab(false);
            Note("已存入个人库。选中卡片后可继续调整，点击「应用到桌面」才会启用。");
        }
        void ExportProject()
        {
            var project=CurrentProject();
            var dialog=new SaveFileDialog{FileName=project.Name+".pet.json",Filter="完整作品|*.pet.json"};
            if(dialog.ShowDialog(win)!=true)return;
            Packs.Export(project,dialog.FileName);
            Note("已导出作品，包含素材、自由行为、指针和追赶规则。");
        }
        void DownloadAsset()
        {
            if(samplePet.IsMesh){SaveModel(samplePet);return;}
            bool rig=sampleOptions.Cat3D, frames=Sprite(samplePet);
            var dialog=new SaveFileDialog {
                FileName=sampleIndex==2?"ink-cat.rig.json":sampleIndex==1?"ink-cat-2d.zip":
                    samplePet.Name+(rig?".rig.json":frames?".zip":".pet.json"),
                Filter=rig?"关节配置|*.rig.json":frames?"动画素材|*.zip":"桌宠|*.pet.json"};
            if(dialog.ShowDialog(win)!=true)return;
            if(rig)File.WriteAllText(dialog.FileName,String.IsNullOrEmpty(sampleOptions.CatRig)?"{\"version\":1}":sampleOptions.CatRig,new UTF8Encoding(false));
            else if(frames)File.WriteAllBytes(dialog.FileName,Import.RenamedZip(samplePet));
            else Packs.Export(samplePet,dialog.FileName);
            Note("素材已保存。完整作品另含指针和触发条件。");
        }
    }
}
