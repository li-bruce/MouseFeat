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
        enum ToolPage { None, Activity, Templates, Mesh, Catalog, Bindings, Assistant }
        ToolPage toolPage;
        FrameworkElement activityPanel,templatePanel,meshPanel;
        static readonly int[] ActivityIds=Enumerable.Range(11,Clips.FreeStates.Length).Concat(ActionIndex.FelinePreviews).ToArray();
        static readonly string[] ActivityKeys=Clips.FreeStates.Concat(ActionIndex.FelineSlots).ToArray();
        static readonly string[] ActivityNames=Clips.FreeTitles.Concat(ActionIndex.FelineTitles).ToArray();
        // Arrival gestures are procedural preview commands. They have their
        // own weights and never take a portable clip or an idle timer slot.
        static readonly int[] ArrivalIds={22,23,24};
        static readonly string[] ArrivalKeys=ActivityPolicy.ArrivalKeys;
        static readonly string[] ArrivalNames={"扑击","快速转圈","探爪"};
        readonly WeightRow[] idleRows=new WeightRow[ActivityIds.Length];
        readonly WeightRow[] arrivalRows=new WeightRow[ArrivalIds.Length];
        readonly Random previewRandomizer=new Random();
        bool showingArrival;
        bool Feline {get{return scene==1 || (scene==0 && pet!=null && !pet.IsMesh && !CustomPicture(pet) &&
            (is3D || (pet.Ears=="point" && pet.Tail=="curve")));}}
        string SequenceTitle {get{return Feline?"八项连播":"四项连播";}}
        bool fillingActivity;
        Options PreviewOptions {get {
            if(alternatePreview!=null)return alternatePreview;
            if(toolPage==ToolPage.Assistant && proposal!=null)return proposal.Options;
            return toolPage==ToolPage.Templates ? sampleOptions : options;
        }}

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
            int arrival=Array.IndexOf(ArrivalIds,action);
            if(arrival>=0)return "抵达鼠标  /  "+ArrivalNames[arrival]+"   ·   追到鼠标后只触发一次";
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
            Btn("RestartDemo").Click+=(s,e)=>RestartPlayback();
            Btn("PauseDemo").Click+=(s,e)=>{
                if(locked || auditionPhase>0){RestartPlayback();return;}
                if(stage.Frozen){stage.Seek(0);Btn("PauseDemo").Content="暂停";return;}
                stage.TogglePause();
                Btn("PauseDemo").Content=stage.Paused?"继续":"暂停";
            };
            CreateActivityControls();
            CreateTemplateControls();
        }

        void RestartPlayback()
        {
            EndComparison();
            locked=false;SyncKey();Btn("FrameLock").Content="定格";
            stage.Play(stage.Playing);
            Btn("PauseDemo").Content="暂停";
        }

        void ShowTool(ToolPage target)
        {
            if(toolPage==target)return;
            CloseTools();
            CloseRig();
            toolPage=target;
            SetInput(target!=ToolPage.Catalog && target!=ToolPage.Assistant);
            bool activity=target==ToolPage.Activity;
            Section(activity?"ActivityTab":target==ToolPage.Mesh?"RigTab":"TemplateTab");
            Get<Border>("Editor").Visibility=Visibility.Collapsed;
            Get<Border>("ToolPanel").Visibility=Visibility.Visible;
            Get<ContentControl>("ToolHost").Content=activity?activityPanel:target==ToolPage.Mesh?meshPanel:target==ToolPage.Templates?templatePanel:null;
            Get<FrameworkElement>("ChaseBar").Visibility=Visibility.Collapsed;
            Btn("SaveAs").Visibility=scene!=0 || target==ToolPage.Mesh || target==ToolPage.Templates || target==ToolPage.Assistant
                ?Visibility.Collapsed:Visibility.Visible;
            Btn("Export").Visibility=Btn("Remove").Visibility=Visibility.Collapsed;
        }

        void CloseTools()
        {
            if(toolPage==ToolPage.None)return;
            LeaveDesignTool();
            SetInput(true);
            stage.InspectStrip=false;
            KeepProjectSettings();
            bool sample=toolPage==ToolPage.Templates;
            stage.ClipSeconds=0;
            toolPage=ToolPage.None;
            Btn("SaveAs").Visibility=scene==0?Visibility.Visible:Visibility.Collapsed;
            Get<ComboBox>("DemoSpeed").SelectedIndex=1;
            Get<ContentControl>("ToolHost").Content=null;
            Get<Border>("ToolPanel").Visibility=Visibility.Collapsed;
            Get<Border>("Editor").Visibility=Visibility.Visible;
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

        sealed class WeightRow
        {
            internal Button Preview;
            internal Slider Weight;
            internal TextBlock Amount;
            internal int Value {get{return (int)Weight.Value;}}
        }

        WeightRow WeightControl(string host,string key,string name,int action,bool arrival=false)
        {
            var panel=new DockPanel{Height=arrival?54:32};
            var button=Identify(new Button{Content="▷  "+name,Width=arrival?106:94,
                Height=arrival?36:28,Padding=new Thickness(3,2,3,2),HorizontalContentAlignment=HorizontalAlignment.Center},"Activity_"+key);
            button.Click+=(s,e)=>Try(()=>PreviewActivity(action));
            var value=new TextBlock{Width=37,VerticalAlignment=VerticalAlignment.Center,
                Foreground=Color("#B94327"),TextAlignment=TextAlignment.Right};
            var weight=Identify(new Slider{Minimum=0,Maximum=10,IsSnapToTickEnabled=true,TickFrequency=1,
                VerticalAlignment=VerticalAlignment.Center,Margin=new Thickness(10,0,0,0)},"Weight_"+key);
            if(key=="focus")button.ToolTip=weight.ToolTip="停稳后偶尔注视鼠标。固定休息或停在文字旁时跳过。";
            System.Windows.Automation.AutomationProperties.SetName(weight,(arrival?"抵达鼠标":"原地停留")+name+"权重");
            weight.ValueChanged+=(s,e)=>ActivityChanged();
            panel.Children.Add(button);DockTo(panel,value,Dock.Right);panel.Children.Add(weight);
            Panel(host).Children.Add(panel);
            return new WeightRow{Preview=button,Weight=weight,Amount=value};
        }

        void CreateActivityControls()
        {
            for(int i=0;i<ActivityIds.Length;i++)
                idleRows[i]=WeightControl("ActivityRows",ActivityKeys[i],ActivityNames[i],ActivityIds[i]);
            for(int i=0;i<ArrivalIds.Length;i++)
                arrivalRows[i]=WeightControl("ArrivalRows",ArrivalKeys[i],ArrivalNames[i],ArrivalIds[i],true);
            foreach(string key in new[]{"Delay","Interval"})Get<Slider>(key).ValueChanged+=(s,e)=>ActivityChanged();
            foreach(string key in new[]{"WanderEnabled","CuriousEnabled"}){
                var toggle=Get<CheckBox>(key);
                toggle.Checked+=(s,e)=>ActivityChanged();
                toggle.Unchecked+=(s,e)=>ActivityChanged();
            }
            int mode=0;
            foreach(string key in new[]{"ModeOff","ModeAuto","ModeFree"}){
                int index=mode++;
                Btn(key).Click+=(s,e)=>{options.FreeMode=index;ActivityChanged();};
            }
            Btn("IdleGroup").Click+=(s,e)=>Try(()=>SelectActivity(false));
            Btn("ArrivalGroup").Click+=(s,e)=>Try(()=>SelectActivity(true));
            Btn("ResetActivity").Click+=(s,e)=>Try(()=>{
                if(showingArrival)ActivityPolicy.CopyArrival(options,new Options());
                else ActivityPolicy.CopyIdle(options,new Options());
                SelectActivity(showingArrival);
            });
            Btn("DisableArrival").Click+=(s,e)=>Try(()=>{
                foreach(var row in arrivalRows)row.Weight.Value=0;
                PreviewActivity(0);
            });
            Btn("PreviewRandom").Click+=(s,e)=>Try(PreviewDraw);
            Btn("PreviewSequence").Click+=(s,e)=>Try(()=>PreviewActivity(16));
            Btn("ApplyActivity").Click+=(s,e)=>Try(Apply);
        }

        void OpenActivity()
        {
            if(toolPage==ToolPage.Activity)return;
            SelectActivity(false);
        }

        void SelectActivity(bool arrival,int action=-1)
        {
            if(arrival && !Feline)return;
            ShowTool(ToolPage.Activity);
            showingArrival=arrival;
            Get<FrameworkElement>("ActivityGroups").Visibility=Feline?Visibility.Visible:Visibility.Collapsed;
            Pick(Btn("ArrivalGroup"),arrival);Pick(Btn("IdleGroup"),!arrival);
            Panel("IdleActivities").Visibility=Btn("PreviewSequence").Visibility=arrival?Visibility.Collapsed:Visibility.Visible;
            Panel("ArrivalActivities").Visibility=Btn("DisableArrival").Visibility=arrival?Visibility.Visible:Visibility.Collapsed;
            Btn("PreviewRandom").Content=arrival?"随机抽一次":"随机试播";
            Btn("PreviewRandom").ToolTip=arrival?"按抵达动作权重抽取一个动作。":"试播会缩短实际等待时间。";
            Btn("ApplyActivity").Content=imported || dirty || pet.Name!=baseline.Name?"保存并启用":"应用到桌面";
            FillActivity();
            if(action>=0)PreviewActivity(action);
            else PreviewDraw();
            Note(scene==0?"应用到桌面后生效，也可保存到个人库。":"点「保存当前场景」保留动作设置。");
        }

        void PreviewDraw()
        {
            if(!Btn("PreviewRandom").IsEnabled){PreviewActivity(0);return;}
            if(!showingArrival){PreviewActivity(15);return;}
            var pool=ActivityPolicy.ArrivalWeights(options);
            int ticket=previewRandomizer.Next(pool.Sum());
            for(int i=0;i<pool.Length;i++){
                ticket-=pool[i];
                if(ticket<0){PreviewActivity(ArrivalIds[i]);return;}
            }
        }

        void FillActivity()
        {
            fillingActivity=true;
            Get<Slider>("Delay").Value=options.FreeDelay;
            Get<Slider>("Interval").Value=options.FreeInterval;
            Get<CheckBox>("WanderEnabled").IsChecked=options.WanderEnabled;
            Get<CheckBox>("CuriousEnabled").IsChecked=options.CuriousEnabled;
            var values=ActivityPolicy.Weights(options,Feline);
            for(int i=0;i<idleRows.Length;i++){
                ((DockPanel)idleRows[i].Weight.Parent).Visibility=i<values.Length?Visibility.Visible:Visibility.Collapsed;
                if(i<values.Length)idleRows[i].Weight.Value=values[i];
            }
            var arrivals=ActivityPolicy.ArrivalWeights(options);
            for(int i=0;i<arrivalRows.Length;i++)arrivalRows[i].Weight.Value=arrivals[i];
            Btn("PreviewSequence").Content=SequenceTitle;
            fillingActivity=false;ActivityChanged();
        }

        void ActivityChanged()
        {
            if(fillingActivity || options==null)return;
            options.FreeDelay=(int)Get<Slider>("Delay").Value;
            options.FreeInterval=(int)Get<Slider>("Interval").Value;
            options.WanderEnabled=Get<CheckBox>("WanderEnabled").IsChecked==true;
            options.CuriousEnabled=Get<CheckBox>("CuriousEnabled").IsChecked==true;
            int count=Feline?idleRows.Length:Clips.FreeStates.Length;
            for(int i=0;i<count;i++)ActivityPolicy.SetWeight(options,ActivityKeys[i],idleRows[i].Value);
            if(Feline)for(int i=0;i<arrivalRows.Length;i++)ActivityPolicy.SetWeight(options,ArrivalKeys[i],arrivalRows[i].Value);
            Label("DelayLabel").Text=options.FreeDelay+" 秒";
            Label("IntervalLabel").Text=options.FreeInterval+" 秒";
            Get<DockPanel>("DelayRow").IsEnabled=options.FreeMode==1;
            // The shoal has its own swimming controller and never takes land routes.
            var explore=Get<FrameworkElement>("ExploreOptions");
            explore.Visibility=scene==2?Visibility.Collapsed:Visibility.Visible;
            explore.IsEnabled=scene!=2 && options.FreeMode==1;
            Pick(Btn("ModeOff"),options.FreeMode==0); Pick(Btn("ModeAuto"),options.FreeMode==1);
            Pick(Btn("ModeFree"),options.FreeMode==2);
            Label("ModeHint").Text=new[]{
                "关闭自动播放。手动固定时仍会随机休息。",
                scene==2?"鱼群在空闲时随机游动。":
                    options.WanderEnabled || options.CuriousEnabled?"自动探索仅在桌面生效。固定后留在原地。":
                    "空闲时只做停留动作。勾选下方开关可探索桌面。",
                "固定休息，按 Ctrl + Alt + F 召回。"}[options.FreeMode];
            int enabled=idleRows.Take(count).Count(w=>w.Value>0);
            int arrivals=arrivalRows.Count(w=>w.Value>0);
            foreach(var row in idleRows.Concat(arrivalRows))row.Amount.Text=row.Value==0?"关":row.Value.ToString();
            Label("ArrivalCount").Text="启用 "+arrivals+" / "+arrivalRows.Length;
            Label("ArrivalHint").Text=arrivals==0?"已关闭抵达动作，不影响原地停留。":
                options.FreeMode==2?"自在玩时不会追逐，恢复跟随后生效。":"鼠标停在原处时，不会重复触发抵达动作。";
            Btn("DisableArrival").IsEnabled=arrivals>0;
            Label("ActivityCount").Text="启用 "+enabled+" / "+count;
            Label("ActivityHint").Text=enabled==0?"已关闭停留动作。":
                Feline && options.FocusWeight>0?"固定休息或停在文字旁时，跳过「注视指针」。":
                scene==2?"鱼群沿用游动姿态，动作效果会随角色改变。":
                Sprite(pet)?"未单独绘制的动作会沿用已有画稿。":
                "默认双击中键固定休息，再双击解除。";
            bool canDraw=ActivityPolicy.CanDrawIdle(options,Feline);
            Btn("PreviewRandom").IsEnabled=showingArrival?arrivals>0:canDraw;
            if(!showingArrival && !canDraw && stage.Playing==15)PreviewActivity(0);
        }

        void PreviewActivity(int action)
        {
            for(int i=0;i<ActivityIds.Length;i++)Pick(idleRows[i].Preview,ActivityIds[i]==action);
            for(int i=0;i<ArrivalIds.Length;i++)Pick(arrivalRows[i].Preview,ArrivalIds[i]==action);
            Play(action);
            if(action==15)Label("DemoLabel").Text="缩短等待";
        }
    }
}
