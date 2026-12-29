using System;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Markup;

namespace MouseFeat
{
    // Each tool previews the open project on the same stage and animation clock.
    internal sealed partial class Studio
    {
        enum ToolPage { None, Activity, Templates, Mesh }
        ToolPage toolPage;
        FrameworkElement activityPanel,templatePanel,meshPanel;
        // Slots 15–17 are transport commands, not importable animation clips.
        static readonly int[] ActivityIds={11,12,13,14,18,19,20};
        static readonly string[] ActivityKeys=Clips.FreeStates.Concat(new[]{"arch","ball","lick"}).ToArray();
        static readonly string[] ActivityNames=Clips.FreeTitles.Concat(new[]{"弓背吼叫","玩球","舔毛"}).ToArray();
        readonly Slider[] weights=new Slider[ActivityIds.Length];
        readonly TextBlock[] amounts=new TextBlock[ActivityIds.Length];
        readonly Button[] activityButtons=new Button[ActivityIds.Length];
        bool Feline {get{return scene==1 || (scene==0 && pet!=null && !pet.IsMesh && !CustomPicture(pet) &&
            (is3D || (pet.Ears=="point" && pet.Tail=="curve")));}}
        string SequenceTitle {get{return Feline?"七项连播":"四项连播";}}
        bool fillingActivity;
        Options PreviewOptions {get {return toolPage==ToolPage.Templates ? sampleOptions : options;}}

        static FrameworkElement LoadPanel(string file)
        {
            using(var stream=new MemoryStream(Import.Resource(file)))
                return (FrameworkElement)XamlReader.Load(stream);
        }

        string ActivityCaption(int action)
        {
            if(action==15)return "随机试播 · 已缩短动作之间的等待";
            if(action==16)return SequenceTitle+" · 按动作库顺序播放，含权重为零的动作";
            if(action==17)return "指针道具 · 移入画布接管目标";
            if(action==21)return "向右追尾 · 对应滚轮向下";
            int index=Array.IndexOf(ActivityIds,action);
            return ActivityNames[index]+"  ·  "+ActivityKeys[index];
        }

        void InitializeTools()
        {
            activityPanel=LoadPanel("ActivityPanel.xaml");
            templatePanel=LoadPanel("TemplatePanel.xaml");
            Btn("ActivityTab").Click+=(s,e)=>Try(OpenActivity);
            Btn("TemplateTab").Click+=(s,e)=>Try(OpenTemplates);
            var speeds=Get<ComboBox>("DemoSpeed");
            speeds.ItemsSource=new[]{"0.5 倍","1 倍","1.5 倍"};
            speeds.SelectedIndex=1;
            speeds.SelectionChanged+=(s,e)=>stage.PlaybackRate=(speeds.SelectedIndex+1)*0.5;
            Btn("RestartDemo").Click+=(s,e)=>Play(stage.Playing);
            Btn("PauseDemo").Click+=(s,e)=>{
                stage.TogglePause();
                Btn("PauseDemo").Content=stage.Paused?"继续":"暂停";
            };
            CreateActivityControls();
            CreateTemplateControls();
        }

        void ShowTool(ToolPage target)
        {
            if(toolPage==target)return;
            CloseTools();
            CloseRig();
            toolPage=target;
            bool activity=target==ToolPage.Activity;
            Section(activity?"ActivityTab":target==ToolPage.Mesh?"RigTab":"TemplateTab");
            Get<Border>("Editor").Visibility=Visibility.Collapsed;
            Get<Border>("ToolPanel").Visibility=Visibility.Visible;
            Get<ContentControl>("ToolHost").Content=activity?activityPanel:target==ToolPage.Mesh?meshPanel:templatePanel;
            Get<FrameworkElement>("Actions").Visibility=Visibility.Collapsed;
            Get<FrameworkElement>("ChaseBar").Visibility=Visibility.Collapsed;
            Get<FrameworkElement>("Transport").Visibility=Visibility.Visible;
            Btn("Keep").Visibility=Btn("Export").Visibility=Btn("Remove").Visibility=Visibility.Collapsed;
        }

        void CloseTools()
        {
            if(toolPage==ToolPage.None)return;
            KeepProjectSettings();
            bool sample=toolPage==ToolPage.Templates;
            stage.ClipSeconds=0;
            toolPage=ToolPage.None;
            Get<ComboBox>("DemoSpeed").SelectedIndex=1;
            Get<ContentControl>("ToolHost").Content=null;
            Get<Border>("ToolPanel").Visibility=Visibility.Collapsed;
            Get<Border>("Editor").Visibility=Visibility.Visible;
            Get<FrameworkElement>("Transport").Visibility=Visibility.Collapsed;
            Get<FrameworkElement>("Actions").Visibility=scene==0?Visibility.Visible:Visibility.Collapsed;
            Get<FrameworkElement>("ChaseBar").Visibility=scene==0?Visibility.Collapsed:Visibility.Visible;
            if(sample){samplePet=null; sampleOptions=null;}
            Label("PetName").Text=scene==0?pet.Name:SceneTitle;
            Label("PetType").Text=scene!=0?"互动场景":pet.IsMesh?"GLB 模型":Sprite(pet)?"逐帧动画":CustomPicture(pet)?"PNG 贴纸":is3D?"3D 关节":"2D 实时";
            Btn("Export").Visibility=scene==0?Visibility.Visible:Visibility.Collapsed;
            Btn("Remove").Visibility=(!imported && scene==0 && Personal(baseline)) ||
                (scene!=0 && !String.IsNullOrEmpty(options.SceneName))?Visibility.Visible:Visibility.Collapsed;
            UpdateButton();
            Play(0);
            if(scene!=0)ChaseTip();
            Note("预览只在工坊中播放，应用后才会更换桌宠。");
        }

        void CreateActivityControls()
        {
            for(int i=0;i<ActivityIds.Length;i++){
                int index=i;
                var row=new DockPanel{Height=32};
                var button=activityButtons[i]=new Button{Content="▷  "+ActivityNames[i],Width=94,
                    Height=28,Padding=new Thickness(3,2,3,2),HorizontalContentAlignment=HorizontalAlignment.Center};
                button.Click+=(s,e)=>Try(()=>PreviewActivity(ActivityIds[index]));
                System.Windows.Automation.AutomationProperties.SetAutomationId(button,"Activity_"+ActivityKeys[i]);
                var value=amounts[i]=new TextBlock{Width=37,VerticalAlignment=VerticalAlignment.Center,
                    Foreground=Color("#176C59"),TextAlignment=TextAlignment.Right};
                DockPanel.SetDock(value,Dock.Right);
                var weight=weights[i]=new Slider{Minimum=0,Maximum=10,IsSnapToTickEnabled=true,TickFrequency=1,
                    VerticalAlignment=VerticalAlignment.Center,Margin=new Thickness(10,0,0,0)};
                System.Windows.Automation.AutomationProperties.SetName(weight,ActivityNames[i]+"权重");
                weight.ValueChanged+=(s,e)=>ActivityChanged();
                row.Children.Add(button);row.Children.Add(value);row.Children.Add(weight);
                Panel("ActivityRows").Children.Add(row);
            }
            foreach(string key in new[]{"Delay","Interval"})Get<Slider>(key).ValueChanged+=(s,e)=>ActivityChanged();
            int mode=0;
            foreach(string key in new[]{"ModeOff","ModeAuto","ModeFree"}){
                int index=mode++;
                Btn(key).Click+=(s,e)=>{options.FreeMode=index;ActivityChanged();};
            }
            Btn("ResetActivity").Click+=(s,e)=>{ActivityPolicy.Copy(options,new Options());FillActivity();PreviewActivity(15);};
            Btn("PreviewRandom").Click+=(s,e)=>Try(()=>PreviewActivity(15));
            Btn("PreviewSequence").Click+=(s,e)=>Try(()=>PreviewActivity(16));
            Btn("ApplyActivity").Click+=(s,e)=>Try(Apply);
        }

        void OpenActivity()
        {
            if(toolPage==ToolPage.Activity)return;
            ShowTool(ToolPage.Activity);
            Btn("ApplyActivity").Content=imported || dirty || pet.Name!=baseline.Name?"保存并启用":"应用到桌面";
            FillActivity();
            PreviewActivity(ActivityPolicy.Weights(options,Feline).Sum()>0?15:0);
            Note("点动作名可单独查看。调整完成后应用到桌面，也可在作品编辑中另存。");
        }

        void FillActivity()
        {
            fillingActivity=true;
            Get<Slider>("Delay").Value=options.FreeDelay;
            Get<Slider>("Interval").Value=options.FreeInterval;
            var values=ActivityPolicy.Weights(options,Feline);
            for(int i=0;i<weights.Length;i++){
                ((DockPanel)weights[i].Parent).Visibility=i<values.Length?Visibility.Visible:Visibility.Collapsed;
                if(i<values.Length)weights[i].Value=values[i];
            }
            Btn("PreviewSequence").Content=SequenceTitle;
            fillingActivity=false;ActivityChanged();
        }

        void ActivityChanged()
        {
            if(fillingActivity || options==null)return;
            options.FreeDelay=(int)Get<Slider>("Delay").Value;
            options.FreeInterval=(int)Get<Slider>("Interval").Value;
            options.LookWeight=(int)weights[0].Value; options.StretchWeight=(int)weights[1].Value;
            options.GroomWeight=(int)weights[2].Value; options.PlayWeight=(int)weights[3].Value;
            if(Feline){
                options.ArchWeight=(int)weights[4].Value;options.BallWeight=(int)weights[5].Value;
                options.LickWeight=(int)weights[6].Value;
            }
            Label("DelayLabel").Text=options.FreeDelay+" 秒";
            Label("IntervalLabel").Text=options.FreeInterval+" 秒";
            Get<DockPanel>("DelayRow").IsEnabled=options.FreeMode==1;
            Pick(Btn("ModeOff"),options.FreeMode==0); Pick(Btn("ModeAuto"),options.FreeMode==1);
            Pick(Btn("ModeFree"),options.FreeMode==2);
            Label("ModeHint").Text=new[]{
                "关闭自动播放。手动固定时仍会随机休息。",
                "停稳后自己玩，鼠标一动就恢复跟随。",
                "固定休息，按 Ctrl + Alt + F 召回。"}[options.FreeMode];
            int count=Feline?weights.Length:Clips.FreeStates.Length;
            int enabled=weights.Take(count).Count(w=>w.Value>0);
            for(int i=0;i<count;i++)amounts[i].Text=weights[i].Value==0?"关":weights[i].Value.ToString("0");
            Label("ActivityCount").Text="启用 "+enabled+" / "+count;
            Label("ActivityHint").Text=enabled==0?"所有权重均为 0，不会自动播放。":
                scene==2?"鱼群沿用游动姿态，动作效果会随角色改变。":
                Sprite(pet)?"未单独绘制的动作会沿用已有画稿。":
                "默认双击中键固定休息，再双击解除。";
            Btn("PreviewRandom").IsEnabled=enabled>0;
            if(enabled==0 && stage.Playing==15)PreviewActivity(0);
        }

        void PreviewActivity(int action)
        {
            int selected=Array.IndexOf(ActivityIds,action);
            for(int i=0;i<ActivityIds.Length;i++)Pick(activityButtons[i],selected==i);
            Label("DemoLabel").Text=action==0?"待机":action==15?"随机试播  ·  缩短等待":
                action==16?SequenceTitle:ActivityNames[selected];
            Play(action);
        }
    }
}
