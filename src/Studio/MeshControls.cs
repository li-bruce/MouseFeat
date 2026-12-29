using System;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using Microsoft.Win32;

namespace MouseFeat
{
    // Edit the event -> Action table, never the source rig. Changing a binding
    // updates the native player's lookup table; geometry and textures stay alive.
    internal sealed partial class Studio
    {
        readonly Button[] meshGroups=new Button[4];
        readonly Button[] meshRows=new Button[15];
        readonly ComboBox[] meshLists=new ComboBox[15];
        static readonly int[] MeshStarts={0,4,8,11,15};
        static readonly string[] MeshHints={
            "停稳时播放。只制作一条动作时，优先绑定待机。","近距离跟随时播放，建议使用原地步态。","高速跑动时播放，尽量与行走使用相同的起步脚。",
            "点击时播放。可以换成叫声口型、伸爪或点头。","按住并移动时播放。","滚轮翻滚时播放。","快速摇晃时播放。","静止入睡后播放。节能模式会在熟睡时保留最后一帧。",
            "长距离追赶时播放。实际方向由鼠标轨迹决定。","追赶中在空白处双击提速。需在追赶规则里开启互动。","追赶中多击开门。换位和门环由程序绘制。",
            "固定和空闲时随机播放。可以绑定嗅闻或环顾。","固定和空闲时随机播放。可以绑定伸展或打哈欠。","固定和空闲时随机播放。可以绑定理毛或挠耳。","固定和空闲时随机播放。可以绑定扑玩或摇尾。"
        };
        MeshAsset.Bindings bindings;
        int boundSlot;
        bool fillingMesh;
        void InitializeMesh()
        {
            meshPanel=LoadPanel("MeshPanel.xaml");
            Btn("OpenGlb").Click+=(s,e)=>Try(ChooseGlb);
            Btn("SampleDog").Click+=(s,e)=>Try(LoadDog);
            Btn("SaveGlb").Click+=(s,e)=>Try(()=>SaveModel(pet));
            Btn("MeshBack").Click+=(s,e)=>{Page(false);Tab(false);};
            Btn("MeshSave").Click+=(s,e)=>Try(()=>SaveModelProject(false));
            Btn("MeshUse").Click+=(s,e)=>Try(()=>SaveModelProject(true));
            Btn("MeshExport").Click+=(s,e)=>Try(Export);
            Btn("AutoMap").Click+=(s,e)=>Try(()=>{
                var next=stage.Catalog.Suggest(bindings.Yaw);
                UpdateModel(next);
                DisplayBindings();
                InspectClip(boundSlot);
            });
            Btn("TestBound").Click+=(s,e)=>Try(()=>MeshScenario(boundSlot));
            Btn("DogPursuit").Click+=(s,e)=>Try(()=>MeshScenario(8));
            Btn("DogSequence").Click+=(s,e)=>Try(()=>MeshScenario(15));
            Btn("ResetYaw").Click+=(s,e)=>Get<Slider>("Yaw").Value=0;
            Get<Slider>("Yaw").ValueChanged+=(s,e)=>{
                if(fillingMesh || toolPage!=ToolPage.Mesh)return;
                Try(()=>{
                    var next=MeshAsset.Bindings.Read(pet.Mapping);
                    next.Yaw=(int)e.NewValue;
                    UpdateModel(next);
                    Btn("ResetYaw").Content=bindings.Yaw+"°";
                    if(stage.Paused) InspectClip(boundSlot);
                });
            };
            Get<TextBox>("MeshName").TextChanged+=(s,e)=>{
                if(!fillingMesh && toolPage==ToolPage.Mesh)
                    Get<TextBox>("NameBox").Text=Get<TextBox>("MeshName").Text.Trim();
            };
            for(int g=0;g<meshGroups.Length;g++){
                int group=g;
                var tab=meshGroups[g]=new Button{Content=new[]{"基础","互动","追赶","自由"}[g],Padding=new Thickness(2),Margin=new Thickness(2,0,2,0)};
                tab.Click+=(s,e)=>SelectGroup(group);
                Get<UniformGrid>("MeshGroups").Children.Add(tab);
            }
            for(int i=0;i<Motions.Length;i++){
                int slot=i;
                var row=new DockPanel{Height=33,Margin=new Thickness(0,3,0,3)};
                var test=meshRows[i]=new Button{Content="▷  "+ClipTitles[i],Width=87,FontSize=12,
                    ToolTip="播放 "+Motions[i]+" 的原始动画",Padding=new Thickness(2),Margin=new Thickness(0,0,7,0)};
                test.Click+=(s,e)=>InspectClip(slot);
                var list=meshLists[i]=new ComboBox{FontSize=12,VerticalContentAlignment=VerticalAlignment.Center};
                AutomationProperties.SetName(list,ClipTitles[i]+"绑定动作");
                AutomationProperties.SetAutomationId(list,"Map_"+Motions[i]);
                list.SelectionChanged+=(s,e)=>{
                    if(fillingMesh || toolPage!=ToolPage.Mesh || list.SelectedIndex<0)return;
                    Try(()=>{
                        var next=MeshAsset.Bindings.Read(pet.Mapping);
                        next.Clips[slot]=list.SelectedIndex==0?"":stage.Catalog.Names[list.SelectedIndex-1];
                        UpdateModel(next);
                        InspectClip(slot);
                    });
                };
                row.Children.Add(test);row.Children.Add(list);
                Panel("MeshRows").Children.Add(row);
            }
        }

        void ChooseGlb()
        {
            var dialog=new OpenFileDialog{Title="从 Blender 导入自包含的 glTF 2.0 模型",Filter="三维模型 (*.glb)|*.glb"};
            if(dialog.ShowDialog(win)==true && CanReplaceMesh())Open(dialog.FileName);
        }

        // Card selection and example imports should never silently drop a
        // hand-authored binding. Returning to an editor keeps the same draft.
        bool CanReplaceMesh()
        {
            KeepMeshSettings();
            if(!pet.IsMesh || (!dirty && !imported && Same(pet.Name,baseline.Name)))return true;
            return MessageBox.Show(win,"「"+pet.Name+"」尚未保存。切换后会丢失当前草稿。要放弃草稿并继续吗？",
                "更换模型",MessageBoxButton.YesNo,MessageBoxImage.Question,MessageBoxResult.No)==MessageBoxResult.Yes;
        }

        void KeepMeshSettings()
        {
            if(toolPage!=ToolPage.Templates || samplePet!=pet || !pet.IsMesh || sampleOptions==null)return;
            string name=Get<TextBox>("ProjectName").Text.Trim();
            bool changed=options.ChasePlay!=sampleOptions.ChasePlay || options.ScenePointer!=sampleOptions.ScenePointer;
            options=sampleOptions.Copy();
            if(changed || name!=initialProjectName){
                Get<TextBox>("NameBox").Text=name;
                dirty=true;
                initialProjectName=name;
            }
        }

        void LoadDog()
        {
            if(!CanReplaceMesh())return;
            var value=MeshAsset.Import(Import.Resource("kit/examples/dog/dog.glb"),Unique("麦芽"));
            var demo=new Options{ChasePlay=true,ScenePointer="wand"};
            Page(false);Choose(ProjectProfile.Snapshot(value,demo,value.Name),true);
            ShowMesh();
        }

        void ShowMesh()
        {
            ShowTool(ToolPage.Mesh);
            bindings=MeshAsset.Bindings.Read(pet.Mapping);
            options.Cat3D=false;
            Label("PetType").Visibility=Visibility.Visible;
            Label("PetType").Text="GLB  ·  3D";
            DisplayBindings();
            SelectGroup(0);
            Note("点击动作名看原片，点「场景试播」查看触发效果。「模板与创作」可配置指针。");
        }

        void DisplayBindings()
        {
            fillingMesh=true;
            try{
                Get<TextBox>("MeshName").Text=pet.Name;
                Get<Slider>("Yaw").Value=bindings.Yaw;
                Btn("ResetYaw").Content=bindings.Yaw+"°";
                string[] names=new[]{"沿用默认"}.Concat(stage.Catalog.Names).ToArray();
                for(int i=0;i<meshLists.Length;i++){
                    meshLists[i].ItemsSource=names;
                    meshLists[i].SelectedIndex=Array.IndexOf(stage.Catalog.Names,bindings.Clips[i])+1;
                }
            }finally{fillingMesh=false;}
            ShowMappingCount();
        }
        void ShowMappingCount()
        {
            int count=bindings.Clips.Count(c=>!String.IsNullOrEmpty(c));
            Label("MeshCount").Text=stage.Catalog.Names.Length+" 条动画   ·   已绑定 "+count+" / 15";
        }
        void UpdateModel(MeshAsset.Bindings next)
        {
            string mapping=next.Write();
            if(mapping==pet.Mapping)return;
            stage.BindMesh(mapping);
            pet.Mapping=mapping;
            bindings=next;
            if(!imported && !dirty && Same(pet.Name,baseline.Name))Get<TextBox>("MeshName").Text=Unique(pet.Name);
            dirty=true;
            ShowMappingCount();
        }
        internal void SelectGroup(int group)
        {
            for(int i=0;i<4;i++)Pick(meshGroups[i],i==group);
            for(int i=0;i<meshRows.Length;i++)
                ((DockPanel)meshRows[i].Parent).Visibility=i>=MeshStarts[group] && i<MeshStarts[group+1]?Visibility.Visible:Visibility.Collapsed;
            InspectClip(MeshStarts[group]);
        }

        void InspectClip(int slot)
        {
            boundSlot=slot;
            for(int i=0;i<meshRows.Length;i++)Pick(meshRows[i],i==slot);
            string clip=bindings.Clips[slot];
            stage.ClipSeconds=stage.Catalog.Seconds(clip);
            Play(slot);
            Label("Tip").Text=String.IsNullOrEmpty(clip)?"未单独绑定  ·  预览回退效果":"原始动作  ·  "+clip;
            Label("DemoLabel").Text=ClipTitles[slot]+"   ·   "+(stage.ClipSeconds>0?stage.ClipSeconds.ToString("0.##")+" 秒":"沿用");
            Label("BindHint").Text=stage.Catalog.Names.Length==0?"模型没有动画。可预览静态形态，或在 Blender 导出时勾选动画。":MeshHints[slot];
        }
        void MeshScenario(int slot)
        {
            stage.ClipSeconds=0;
            Play(slot);
            Label("DemoLabel").Text=slot==15?"随机休息":ClipTitles[slot]+"  ·  场景试播";
            if(slot==9 || slot==10)Note("使用追赶规则中的提速和传送参数。若已禁用，可在「桌宠工坊 → 追赶规则」开启。");
        }

        void SaveModel(Pet value)
        {
            var dialog=new SaveFileDialog{FileName=value.Name+".glb",Filter="glTF 二进制模型|*.glb"};
            if(dialog.ShowDialog(win)==true)File.WriteAllBytes(dialog.FileName,MeshAsset.Bytes(value));
        }
        void SaveModelProject(bool enable)
        {
            if(!imported && !dirty && Same(pet.Name,baseline.Name) && !enable)
                Get<TextBox>("MeshName").Text=Unique(pet.Name);
            if(enable){Apply();return;}
            SavePet();
            mine=true;
            Choose(pet,false);
            Tab(false);
            Note("已将模型和场景绑定存入个人库。");
        }
    }
}
