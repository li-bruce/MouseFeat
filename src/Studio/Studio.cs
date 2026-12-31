using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Markup;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using Forms=System.Windows.Forms;
using Microsoft.Win32;

namespace MouseFeat
{
    internal sealed partial class Studio : IDisposable
    {
        readonly Window win;
        readonly Stage stage;
        readonly Pet[] originals;
        readonly Pet fullCat=Packs.FullCatPet();
        Pet DefaultCat { get {return is3D?fullCat:originals[0];} }
        bool SimpleCat { get {return is3D && scene==0 && !imported && baseline!=null && baseline.Name=="墨团";} }
        string PetTypeLabel {get{return scene!=0?"互动场景":pet.IsMesh?"GLB 模型":Sprite(pet)?"逐帧动画":
            CustomPicture(pet)?"PNG 贴纸":pet.FullCat?"完整版":SimpleCat?"简化版":is3D?"3D 关节":"2D 实时";}}
        readonly List<Pet> library=new List<Pet>();
        readonly Dictionary<string,BitmapSource> portraits=new Dictionary<string,BitmapSource>();
        readonly List<Action> refresh=new List<Action>();
        readonly Action<Pet,Options> select;
        readonly Action pause;
        TextBlock frame;
        Button playPause;
        Options options, committed;
        Pet pet, baseline;
        bool loading,editing,dirty,imported,shuttingDown,mine;
        int scene;
        readonly List<Options> presets=new List<Options>(LocalScenes.All());
        static readonly string[] Props={"laser","bait","wand","none"};
        static readonly string[] PropTitles={"激光点","鱼饵","逗猫棒","仅系统指针"};
        static void PickPetPointer(Options draft,string pointer)
        {
            if(draft.ScenePointer==pointer)return; // Refreshing a panel must not enable interaction.
            draft.ScenePointer=pointer;
            // The resident only draws props while interaction is active.
            // Hiding a prop leaves the user's chase rules untouched.
            if(pointer=="laser" || pointer=="bait" || pointer=="wand")draft.ChasePlay=true;
        }
        internal int PreviewPointer {get{return stage.PointerCode(PreviewOptions.ScenePointer);}}
        internal bool ShowingQuietZone {get{return stage.ShowQuietZone;}}
        internal double QuietGuideRadius {get{return stage.QuietGuideRadius;}}
        bool SceneSuspended {get{return committed.Scene!="" && committed.StartupMode=="off";}}
        string DesktopSummary {get{return SceneSuspended?"普通跟随   "+committed.Selected+"  ·  场景已关闭":
            SavedName+"  ·  "+(Active3D()?"3D":"2D");}}
        string SceneTitle {get{return String.IsNullOrEmpty(options.SceneName)?SceneTitles[scene]:options.SceneName;}}
        bool NameTaken(string name){
            return Same(name,fullCat.Name) || Same(name,"黑炭（内置）") ||
                library.Any(x=>Same(x.Name,name)) || presets.Any(x=>Same(x.SceneName,name)) ||
                SceneTitles.Skip(1).Any(x=>Same(x,name));
        }
        static readonly string[] SceneKeys={"","laser","fish"};
        static readonly string[] SceneTitles={"","激光追逐","鱼群追饵"};
        bool Personal(Pet p) {return !p.FullCat && !originals.Any(x=>Same(x.Name,p.Name));}
        string SavedName {
            get {int n=Array.IndexOf(SceneKeys,committed.Scene); return n>0?(String.IsNullOrEmpty(committed.SceneName)?SceneTitles[n]:committed.SceneName):committed.Selected;}
        }
        public Window Window { get {return win;} }
        internal Action<int> Notify;
        internal bool InSettings {get;private set;}
        internal Interaction Settings {get;private set;}
        internal void TestFrame() { if(atHome||InSettings)return;stage.Render(PreviewOptions,true); ShowFrame(); }
        public bool Over { get {return win.IsVisible && win.IsMouseOver;} }
        public T Get<T>(string key) where T:FrameworkElement
        {
            return (T)(win.FindName(key) ?? (activityPanel==null?null:activityPanel.FindName(key))
                ?? (templatePanel==null?null:templatePanel.FindName(key))
                ?? (meshPanel==null?null:meshPanel.FindName(key)));
        }
        Button Btn(string key) { return Get<Button>(key); }
        TextBlock Label(string key) { return Get<TextBlock>(key); }
        StackPanel Panel(string key) { return Get<StackPanel>(key); }
        static Brush Color(string s) { return (Brush)new BrushConverter().ConvertFromString(s); }
        static bool Same(string a,string b) { return string.Equals(a,b,StringComparison.OrdinalIgnoreCase); }
        static bool Sprite(Pet p) { return !string.IsNullOrEmpty(p.Animation); }
        static bool CustomPicture(Pet p) { return Sprite(p) || !string.IsNullOrEmpty(p.Image); }
        static void Pick(Button b,bool yes)
        {
            b.Background=Color(yes?"#B94327":"#FFFFFF");
            b.BorderBrush=Color(yes?"#B94327":"#E7E6E2");
            b.Foreground=yes?Brushes.White:Color("#262830");
        }

        public Studio(Pet[] builtin,Pet[] personal,Options initial,Action<Pet,Options> applied,Action toggle,bool? initialWorkspace=null)
        {
            originals=builtin; library.AddRange(builtin); library.AddRange(personal??catalog.Scan());
            select=applied; pause=toggle; committed=Packs.UpgradeLaser(initial).Copy(); options=committed.Copy();
            using(var stream=new MemoryStream(Import.Resource("Window.xaml"))) win=(Window)XamlReader.Load(stream);
            stage=new Stage(Get<Image>("Preview"));
            win.PreviewDragOver+=(s,e)=>{e.Effects=e.Data.GetDataPresent(DataFormats.FileDrop)?DragDropEffects.Copy:DragDropEffects.None;e.Handled=true;};
            win.PreviewDrop+=(s,e)=>{
                var data=e.Data.GetData(DataFormats.FileDrop) as string[];
                if(data!=null && data.Length>0) Try(()=>{
                    if(data[0].EndsWith(".motion.json",StringComparison.OrdinalIgnoreCase)){
                        if(atHome || InSettings)throw new InvalidDataException("请先打开一个作品，再导入动作。");
                        if(toolPage!=ToolPage.Catalog)OpenIndex();
                        ImportMotion(data[0]);
                    }else if(CanLeave())Open(data[0]);
                });
                e.Handled=true;
            };
            Btn("FollowTab").Click+=(s,e)=>Tab(false);
            Btn("SkinTab").Click+=(s,e)=>Try(()=>{if(pet.IsMesh)ShowMesh();else Tab(true);});
            Btn("Pause").Click+=(s,e)=>pause();
            Btn("Apply").Click+=(s,e)=>Try(Apply);
            InitializeTools();
            Settings=new Interaction();
            stage.SetPointerVisibility(Settings.HideProps);
            Settings.Committed=code=>{
                // Persist the explicit choice only. "Keep mode" must not
                // capture a temporary hotkey state or the open editor draft.
                if(code==6 || code==9){
                    var next=committed.Copy();
                    next.StartupMode=code==9?"off":"on";
                    Packs.SaveOptions(next);
                    committed=next;
                }
                if(Notify!=null)Notify(code);
                stage.SetPointerVisibility(Settings.HideProps);
                InvalidateSceneArt();
                if(!atHome){
                    Label("Applied").Text="桌面正在使用   "+DesktopSummary;
                    if(scene!=0)ChaseTip();
                }
                ReadingStatus();
                if(toolPage==ToolPage.Bindings)OpenEventList();
                else if(toolPage==ToolPage.Catalog && inspecting!=null)InspectAction(inspecting);
            };
            Get<ContentControl>("SettingsHost").Content=Settings.View;
            Btn("Interactions").Click+=(s,e)=>Page(true);
            Btn("ReadingLink").Click+=(s,e)=>{Page(true);Settings.ShowReading();};
            Btn("PointerLink").Click+=(s,e)=>{Page(true);Settings.ShowPointer();};
            Btn("PetsTab").Click+=(s,e)=>Back();
            ReadingStatus();
            var pointer=Get<ComboBox>("PetPointer");
            pointer.ItemsSource=new[]{"沿用全局设置"}.Concat(PropTitles);
            pointer.SelectionChanged+=(s,e)=>{
                if(loading || scene!=0 || pointer.SelectedIndex<0)return;
                PickPetPointer(options,TemplateProps[pointer.SelectedIndex]);
            };
            var prop=Get<ComboBox>("ScenePointer");
            prop.ItemsSource=PropTitles;
            prop.SelectionChanged+=(s,e)=>{
                if(loading || scene==0 || prop.SelectedIndex<0)return;
                options.ScenePointer=Props[prop.SelectedIndex];
                ChaseTip();
            };
            Btn("SaveScene").Click+=(s,e)=>Try(SaveScene);
            Btn("SaveCurrentScene").Click+=(s,e)=>Try(SaveCurrentScene);
            Btn("Replay").Click+=(s,e)=>{stage.Change(originals[0],scene); stage.Play(0);ChaseTip();};
            Btn("All").Click+=(s,e)=>{ mine=builtInOnly=false; Cards(false); };
            Btn("Mine").Click+=(s,e)=>{ builtInOnly=false;mine=true; Cards(false); };
            InitializeDesignTools();
            Btn("Remove").Click+=(s,e)=>Try(()=>{
                if(MessageBox.Show(win,"从本地库移除「"+(scene==0?baseline.Name:SceneTitle)+"」？导入时的原文件会保留。","移除自制桌宠",
                    MessageBoxButton.YesNo,MessageBoxImage.Question,MessageBoxResult.No)==MessageBoxResult.Yes)
                    RemovePersonal();
            });
            Btn("Reset").Click+=(s,e)=>{
                if(Panel("Rules").Visibility==Visibility.Visible){
                    options.BoostPercent=SimpleCat?0:35;
                    options.PortalClicks=SimpleCat?0:4;
                    options.ChasePlay=options.FullCat;
                    ShowRules();
                    Note("追赶已恢复默认触发条件。普通桌宠可按 Ctrl + Alt + M 开启互动。");
                    return;
                }
                // A reset belongs to this panel. Keep unrelated edits and
                // do not discard a hand-authored motion when resetting size.
                var original=presets.FirstOrDefault(p=>Same(p.SceneName,options.SceneName));
                var defaults=CaseOptions(baseline,imported,scene,original,is3D,true);
                if(editing && scene==0){
                    pet.Body=baseline.Body;pet.Inner=baseline.Inner;pet.Iris=baseline.Iris;pet.Belly=baseline.Belly;
                    pet.Coat=baseline.Coat;pet.Tail=baseline.Tail;pet.Ears=baseline.Ears;pet.Mark=baseline.Mark;
                    pet.TailLength=baseline.TailLength;pet.Bulk=baseline.Bulk;
                    stage.Change(pet);index=null;ConfigureTools();ConfigureActions();Play(0);
                }else if(editing){
                    options.ScenePointer=defaults.ScenePointer;
                    Get<ComboBox>("ScenePointer").SelectedIndex=Array.IndexOf(Props,options.ScenePointer);
                }else{
                    options.Size=defaults.Size;options.Sleep=defaults.Sleep;
                    options.Economy=defaults.Economy;options.Gestures=defaults.Gestures;options.Outline=defaults.Outline;
                    options.Distance=defaults.Distance;options.Response=defaults.Response;
                    if(scene==0)options.ScenePointer=defaults.ScenePointer;
                    options.SceneDistance=defaults.SceneDistance;options.SceneResponse=defaults.SceneResponse;
                    options.EffectiveQuietRadius=defaults.EffectiveQuietRadius;
                }
                Sync();SyncView();
                Note("当前页已重置，其他修改已保留。");
            };
            Btn("ImportButton").Click+=(s,e)=>Try(ChooseFile);
            Btn("Export").Click+=(s,e)=>Try(Export);
            Get<TextBox>("NameBox").TextChanged+=(s,e)=>{
                if(loading) return;
                pet.Name=Get<TextBox>("NameBox").Text.Trim();
                Label("PetName").Text=Label("PageTitle").Text=pet.Name;
                UpdateButton();
            };
            InitializeRail();
            var sliders=Panel("Sliders");
            SliderRow(sliders,"桌宠大小",60,200,"%",()=>options.Size,v=>{options.Size=v;ShowRadiusValue();},false);
            SliderRow(sliders,"额外间距",0,80," px",()=>scene==0?options.Distance:options.SceneDistance,v=>{
                if(scene==0)options.Distance=v;else options.SceneDistance=v;
                ShowRadiusValue();
            },false);
            SliderRow(sliders,"跟随响应",0,100,"%",()=>scene==0?options.Response:options.SceneResponse,v=>{if(scene==0)options.Response=v;else options.SceneResponse=v;},false);
            SliderRow(sliders,"静止后入睡",3,120," 秒",()=>options.Sleep,v=>options.Sleep=v,false);
            SetupQuietZone();
            var outline=Get<CheckBox>("Outline"); var gestures=Get<CheckBox>("Gestures");
            var economy=Get<CheckBox>("Economy");
            economy.Click+=(s,e)=>options.Economy=economy.IsChecked==true;
            refresh.Add(()=>economy.IsChecked=options.Economy);
            outline.Click+=(s,e)=>options.Outline=outline.IsChecked==true;
            gestures.Click+=(s,e)=>options.Gestures=gestures.IsChecked==true;
            refresh.Add(()=>{outline.IsChecked=options.Outline;gestures.IsChecked=options.Gestures;});
            InitChase();
            SetupNavigation(initialWorkspace);
        }
        void ReadingStatus(){
            Btn("ReadingLink").Content="阅读与打字避让  ·  "+(Settings.Get<CheckBox>("Reading").IsChecked==true?"开":"关")+"    ›";
        }
        void SaveScene()
        {
            if(scene==0)return;
            string name=Get<TextBox>("SceneName").Text.Trim();
            if(NameTaken(name))throw new InvalidDataException("已有同名的桌宠或场景，请换个名字。");
            var saved=options.Copy();
            saved.SceneName=name;
            LocalScenes.Save(saved);
            presets.Add(saved);
            FocusPersonalLibrary();
            Choose(originals[0],false,scene,saved);
            Note("已在本地保存「"+name+"」。点击「应用到桌面」启用。");
        }
        void SaveCurrentScene()
        {
            if(scene==0 || atHome || InSettings)return;
            bool active=CasePreferences.SaveScene(committed,options);
            if(active){
                var desktop=options.Copy();
                desktop.StartupMode=committed.StartupMode;
                committed=desktop;
                if(Notify!=null)Notify(4);
            }
            InvalidateSceneArt();
            originalControls=Fingerprint(options);
            Note(active && !SceneSuspended?"已保存当前场景，桌面已同步。":"已保存当前场景，下次打开时生效。");
        }
        void ChaseTip()
        {
            int i=Array.IndexOf(Props,options.ScenePointer);
            Label("Tip").Text=PreviewPointer==4?"移入画布开始追逐，仅显示系统指针":"移入画布接管"+PropTitles[Math.Max(0,i)]+"，移出后自动演示";
            Btn("PointerLink").Visibility=Settings.HideProps?Visibility.Visible:Visibility.Collapsed;
            Label("PointerHint").Text=Settings.HideProps?"全局已隐藏道具，当前仅显示系统指针。":
                options.ScenePointer=="none"?"本场景只隐藏道具，保留追逐。":"选择「仅系统指针」可隐藏本场景的道具。";
            Label("ChaseInfo").Text=scene==2?"六条小鱼各自转向，围着目标聚拢。":"快速移动目标，再停下来，看它扑向目标。";
        }
        void Render(object sender,EventArgs args)
        {
            if(!atHome && !InSettings && win.WindowState!=WindowState.Minimized) {SyncKey();stage.Render(PreviewOptions);ShowFrame();}
        }
        void ShowFrame()
        {
            if(frame==null) return;
            frame.Text=stage.Counter;
            if(stage.InspectStrip)Label("DemoLabel").Text=frame.Text;
            playPause.Content=stage.Frozen?"继续":"暂停";
        }
        void SetupQuietZone()
        {
            var radius=Get<Slider>("QuietRadiusSlider");
            radius.Maximum=Options.MaxQuietRadius;
            radius.Minimum=Options.MinQuietRadius;
            radius.ValueChanged+=(s,e)=>{
                if(loading)return;
                options.EffectiveQuietRadius=(int)Math.Round(radius.Value);
                ShowRadiusValue();
            };
            refresh.Add(()=>{
                radius.Value=options.EffectiveQuietRadius;
                ShowRadiusValue();
            });
            // A visual aid belongs to this editor session. Toggling it must
            // neither dirty the project nor disable the desktop behaviour.
            var show=Get<CheckBox>("ShowQuietZone");
            show.Checked+=(s,e)=>stage.ShowQuietZone=true;
            show.Unchecked+=(s,e)=>stage.ShowQuietZone=false;
        }
        void ShowRadiusValue()
        {
            // Preserve the requested radius when the current gap limits it.
            // Increasing the gap can restore the full setting without re-entry.
            int requested=options.EffectiveQuietRadius;
            double actual=Stage.EffectiveQuietRadius(options,scene);
            Label("QuietRadiusValue").Text=requested+" px"+
                (Math.Abs(actual-requested)<.05?"":"  ·  生效 "+actual.ToString("0.#")+" px");
        }
        void SliderRow(StackPanel panel,string title,int lo,int hi,string unit,Func<int> read,Action<int> write,bool skin)
        {
            var row=new DockPanel{Margin=new Thickness(0,0,0,5)};
            var value=new TextBlock{Foreground=Color("#B94327"),FontWeight=FontWeights.SemiBold};
            DockPanel.SetDock(value,Dock.Right); row.Children.Add(value);
            row.Children.Add(new TextBlock{Text=title});
            panel.Children.Add(row);
            var slider=new Slider{Minimum=lo,Maximum=hi,Margin=new Thickness(0,0,0,skin?5:8)};
            System.Windows.Automation.AutomationProperties.SetName(slider,title);
            panel.Children.Add(slider);
            slider.ValueChanged+=(s,e)=>{
                value.Text=Math.Round(slider.Value)+unit;
                if(!loading){write((int)Math.Round(slider.Value)); if(skin) Modify();}
            };
            refresh.Add(()=>{slider.Value=read();value.Text=read()+unit;});
        }
        void Feature(string name,string[] choices,string[] keys,Func<string> read,Action<string> write)
        {
            var line=new DockPanel{Margin=new Thickness(0,0,0,7)};
            line.Children.Add(new TextBlock{Text=name,Width=68,VerticalAlignment=VerticalAlignment.Center});
            var list=new ComboBox{ItemsSource=choices};
            list.SelectionChanged+=(s,e)=>{ if(!loading && list.SelectedIndex>=0) {write(keys[list.SelectedIndex]);Modify();} };
            line.Children.Add(list); Panel("Parts").Children.Add(line);
            refresh.Add(()=>list.SelectedIndex=Array.IndexOf(keys,read()));
        }
        void MakeEditor()
        {
            Feature("耳朵",new[]{"尖耳","圆耳","长耳","垂耳","无"},new[]{"point","round","long","fold","none"},()=>pet.Ears,v=>pet.Ears=v);
            Feature("尾巴",new[]{"弯尾","蓬松尾","绒球","无"},new[]{"curve","brush","puff","none"},()=>pet.Tail,v=>pet.Tail=v);
            Feature("花纹",new[]{"纯色","白袜","面罩","斑点"},new[]{"solid","socks","blaze","spots"},()=>pet.Mark,v=>pet.Mark=v);
            var swatches=new StackPanel{Orientation=Orientation.Horizontal,Margin=new Thickness(0,4,0,12)};
            Panel("Parts").Children.Add(swatches);
            Swatch(swatches,"毛色",()=>pet.Body,v=>pet.Body=v); Swatch(swatches,"花纹",()=>pet.Belly,v=>pet.Belly=v);
            Swatch(swatches,"内耳",()=>pet.Inner,v=>pet.Inner=v); Swatch(swatches,"眼睛",()=>pet.Iris,v=>pet.Iris=v);
            SliderRow(Panel("Parts"),"体型",75,130,"%",()=> (int)Math.Round(pet.Bulk*100),v=>pet.Bulk=v/100f,true);
            SliderRow(Panel("Parts"),"尾长",60,140,"%",()=> (int)Math.Round(pet.TailLength*100),v=>pet.TailLength=v/100f,true);
        }
        void MakeCoat()
        {
            var swatches=Panel("CatSwatches");
            Swatch(swatches,"毛色",()=>pet.Body,v=>pet.Body=v);
            Swatch(swatches,"内耳",()=>pet.Inner,v=>pet.Inner=v);
            Swatch(swatches,"虹膜",()=>pet.Iris,v=>pet.Iris=v);
            Btn("InkCoat").Click+=(s,e)=>ApplyCoat(originals[0].Body,originals[0].Inner,originals[0].Iris);
            Btn("GoldCoat").Click+=(s,e)=>ApplyCoat("#D88A43","#F5B29A","#6FCFB0");
            Btn("SnowCoat").Click+=(s,e)=>ApplyCoat("#EFEDE3","#EBAFBA","#75BDEC");
        }
        void ApplyCoat(string body,string inner,string iris)
        {
            if(pet.Body==body && pet.Inner==inner && pet.Iris==iris)return;
            pet.Body=body;pet.Inner=inner;pet.Iris=iris;
            Modify();
            Sync();
        }
        void Swatch(Panel row,string name,Func<string> read,Action<string> write)
        {
            var wrap=new StackPanel{Width=72};
            var b=new Button{Width=59,Height=26,ToolTip="选择"+name};
            System.Windows.Automation.AutomationProperties.SetName(b,"选择"+name);
            b.Click+=(s,e)=>{
                using(var picker=new Forms.ColorDialog{FullOpen=true,Color=System.Drawing.ColorTranslator.FromHtml(read())})
                {
                    if(picker.ShowDialog()!=Forms.DialogResult.OK)return;
                    write("#"+(picker.Color.ToArgb() & 0xffffff).ToString("X6"));
                    b.Background=Color(read()); Modify();
                }
            };
            refresh.Add(()=>b.Background=Color(read()));
            wrap.Children.Add(b);
            wrap.Children.Add(new TextBlock{Text=name,FontSize=12,Margin=new Thickness(0,4,0,0),HorizontalAlignment=HorizontalAlignment.Center});
            row.Children.Add(wrap);
        }
        string Unique(string name)
        {
            if(!NameTaken(name))return name;
            string stem=name.Substring(0,Math.Min(25,name.Length));
            int n=2;
            while(NameTaken(stem+" "+n))n++;
            return stem+" "+n;
        }
        void Modify()
        {
            if(!dirty && !imported && pet.Name==baseline.Name)
                Get<TextBox>("NameBox").Text=Unique(pet.Name);
            dirty=true;
            stage.Change(pet);
            Btn("PaintCoat").Visibility=scene==0 && Feline?Visibility.Visible:Visibility.Collapsed;
            // A coat slider does not change the set of actions. Rebuild the
            // navigator only if the user switched animal type.
            if(index==null || index.Actions.Any(x=>x.Id=="arch")!=Feline)ConfigureActions();
            if(!Feline && (stage.Playing==21 || ArrivalIds.Contains(stage.Playing)))Play(0);
            UpdateButton();
        }
        void Sync()
        {
            loading=true;
            Get<TextBox>("NameBox").Text=pet.Name;
            Get<ComboBox>("PetPointer").SelectedIndex=Array.IndexOf(TemplateProps,options.ScenePointer);
            foreach(var read in refresh) read();
            loading=false;
        }
        void Tab(bool skin)
        {
            CloseTools();
            CloseRig();
            SetInput(true);
            Section(skin?"SkinTab":"FollowTab");
            Panel("Rules").Visibility=Visibility.Collapsed;
            editing=skin;
            Panel("Follow").Visibility=skin?Visibility.Collapsed:Visibility.Visible;
            Get<DockPanel>("PetPointerRow").Visibility=scene==0?Visibility.Visible:Visibility.Collapsed;
            if(scene==0)Get<ComboBox>("PetPointer").SelectedIndex=Array.IndexOf(TemplateProps,options.ScenePointer);
            Panel("Skin").Visibility=skin && scene==0?Visibility.Visible:Visibility.Collapsed;
            Panel("SceneEditor").Visibility=skin && scene!=0?Visibility.Visible:Visibility.Collapsed;

        }
        void ConfigureActions()
        {
            index=null;RefreshRail();
        }
        void Play(int n)
        {
            int arrival=Array.IndexOf(ArrivalIds,n);
            if(Rig!=null)Rig.SelectMotion(RigEditor.SlotForPlay(n));
            if(scene==0 || Rig!=null || n>=9){
                bool chase=n>=Clips.States.Length && n!=21 && arrival<0;
                Get<Canvas>("Stars").Visibility=chase?Visibility.Hidden:Visibility.Visible;
                Label("Tip").Text=n==10?"传送门演示 · 缩入后在目标旁出现":n==9?"提速演示 · 加快脚步后自然减速":chase?"观察起跑和变向，移入画布接管目标，双击或连击":"移动鼠标、点击或滚动，试试它的反应";
            }
            if(n>=11)Label("Tip").Text=ActivityCaption(n);
            if(Feline && n==5)Label("Tip").Text="向左追尾 · 对应滚轮向上";
            stage.Play(n);
            Btn("PauseDemo").Content=locked?"播放":"暂停";
            string slot=arrival>=0?ArrivalKeys[arrival]:n==21?"turnRight":RigEditor.SlotForPlay(n);
            int activity=Array.IndexOf(ActivityIds,n);
            Label("NowPlaying").Text=arrival>=0?ArrivalNames[arrival]:activity>=0?ActivityNames[activity]:n==15?"随机试播":n==16?SequenceTitle:n==17?"指针道具":slot??"预览";
            Label("DemoLabel").Text=arrival>=0?"抵达鼠标":n>=11 && n<=17?"":slot;
            HighlightMotion(editingEntry??slot);
            if(Rig!=null){
                SyncKey();Label("Tip").Text="拖动骨架圆点调节姿态，拖动网格旋转视角";
                if(editingEntry!=null)Label("DemoLabel").Text="自定义";
            }
        }
        void SyncView()
        {
            stage.Cat3DAllowed=is3D && !pet.IsMesh;
            options.Cat3D=stage.Cat3DAllowed;
            Label("PetType").Visibility=Visibility.Visible;
        }
        void UpdateButton()
        {
            SyncView();
            Label("Applied").Text="桌面正在使用   "+DesktopSummary;
            bool modified=scene==0 && (dirty || imported || pet.Name!=baseline.Name);
            Btn("Apply").Content=modified?"保存并启用":"应用到桌面";
        }
        void Choose(Pet value,bool fresh,int mode=0,Options preset=null,bool example=false)
        {
            CloseTools();
            CloseRig();
            scene=mode;
            if(mode==2)is3D=false;
            else if(mode==1 && preset!=null)is3D=preset.Cat3D;
            else if(mode==0 && (fresh || !Same(value.Name,originals[0].Name)))is3D=Model(value);
            ConfigureWorkspace();
            sampleCard=example;
            options=CaseOptions(value,fresh,mode,preset,is3D);
            if(mode!=0){
                Get<ComboBox>("ScenePointer").SelectedIndex=Array.IndexOf(Props,options.ScenePointer);
                Get<TextBox>("SceneName").Text=originalSceneName=Unique(SceneTitle);
            }
            imported=fresh; dirty=false; baseline=value.Copy(); pet=value.Copy();
            ResetDesignTools(value,preset,example);
            stage.Change(pet,mode);
            bool media=CustomPicture(pet),demo=mode>0,fish=mode==2;
            atHome=false;
            Page(false);
            if(!is3D && !media && !demo && Panel("Parts").Children.Count==0)MakeEditor();
            if(is3D && !pet.IsMesh && !demo && Panel("CatSwatches").Children.Count==0)MakeCoat();
            ConfigureTools();
            Tab(false);
            Label("PetName").Text=demo?SceneTitle:pet.Name;
            Label("PetType").Text=PetTypeLabel;
            Get<Border>("Backdrop").Background=Color(fish?"#E1EFF4":mode==1?"#F7EFE8":"#F8F8F6");
            ResetRail();
            ConfigureActions();
            Get<FrameworkElement>("ChaseBar").Visibility=demo?Visibility.Visible:Visibility.Collapsed;
            if(demo){
                Get<Canvas>("Stars").Visibility=Visibility.Hidden;
                ChaseTip();
            }
            Label("FollowHint").Text=demo?"在「场景编辑」隐藏或更换道具。点「保存当前场景」保留设置。":
                pet.FullCat?"完整版 · 默认开启追逐、抵达动作和自由游荡。":
                SimpleCat?"简化版 · 默认保留 4 项停留动作，动作更少。":"始终保留系统指针，自动避开鼠标落点。";
            Btn("Export").Visibility=demo?Visibility.Collapsed:Visibility.Visible;
            Btn("Remove").Visibility=(!fresh && !demo && Personal(value)) || (demo && !String.IsNullOrEmpty(options.SceneName))?Visibility.Visible:Visibility.Collapsed;
            Get<CheckBox>("Gestures").Visibility=demo?Visibility.Collapsed:Visibility.Visible;
            Get<CheckBox>("Outline").Visibility=fish?Visibility.Collapsed:Visibility.Visible;
            Get<CheckBox>("Outline").IsEnabled=!media;
            Panel("Parts").Visibility=media || is3D?Visibility.Collapsed:Visibility.Visible;
            Panel("Coat").Visibility=is3D && !pet.IsMesh && !demo?Visibility.Visible:Visibility.Collapsed;
            var details=Panel("Details");
            details.Visibility=media?Visibility.Visible:Visibility.Collapsed;
            details.Children.Clear();
            frame=null;
            if(Sprite(pet))
            {
                for(int i=0;i<Clips.States.Length;i++)
                {
                    var row=new DockPanel{Height=29};
                    row.Children.Add(new TextBlock{Text=Clips.Titles[i]+"  ·  "+Clips.States[i],Width=140});
                    row.Children.Add(new TextBlock{Text=stage.Info(Clips.States[i]),Foreground=Color("#B94327"),HorizontalAlignment=HorizontalAlignment.Right});
                    details.Children.Add(row);
                }
                var controls=new StackPanel{Orientation=Orientation.Horizontal,Margin=new Thickness(0,5,0,0)};
                foreach(int direction in new[]{-1,0,1})
                {
                    int dir=direction;
                    var button=new Button{Content=dir<0?"上一帧":dir>0?"下一帧":"暂停",
                        Padding=new Thickness(9,6,9,6),Margin=new Thickness(0,0,5,0)};
                    if(dir==0) playPause=button;
                    button.Click+=(s,e)=>{stage.Seek(dir);ShowFrame();};
                    controls.Children.Add(button);
                }
                frame=new TextBlock{FontSize=13,Foreground=Color("#B94327"),VerticalAlignment=VerticalAlignment.Center,
                    Margin=new Thickness(6,0,0,0)};
                controls.Children.Add(frame); details.Children.Add(controls);
            }
            if(media)
                details.Children.Add(new TextBlock{Margin=new Thickness(0,7,0,0),TextWrapping=TextWrapping.Wrap,FontSize=12,Foreground=Color("#686B72"),
                    Text=Sprite(pet)?"选择左侧动作，可逐帧检查循环接缝。":"单张图片支持跟随、弹动和旋转。要单独绘制走路、飞行或睡觉，请打开动画制作指南。"});
            Sync(); Play(0); UpdateButton();
            originalControls=Fingerprint(options);
            Note("预览只在工坊中播放，应用后才会更换桌宠。");
        }
        public void Open(string path)
        {
            if(path.EndsWith(".rig.json",StringComparison.OrdinalIgnoreCase)){
                string json=Packs.ReadText(path,32768);
                if(String.IsNullOrWhiteSpace(json))throw new InvalidDataException("关节文件为空。");
                RigEditor.Validate(json);
                is3D=true;
                Choose(fullCat,false);
                ShowRig();
                Rig.Load(json);
                return;
            }
            var value=Import.Load(path);
            value.Name=Unique(value.Name);
            mine=false; Choose(value,true);
            if(value.IsMesh){ShowMesh();return;}
            OpenIndex();
            Note("导入预览 · 核对必备动作后另存。");
        }
        void ChooseFile()
        {
            var dialog=new OpenFileDialog{Title="导入 "+ModeName+" 作品",Filter=workspace.Filter};
            if(dialog.ShowDialog(win)==true && CanLeave())Open(dialog.FileName);
        }
        void SavePet()
        {
            if(NameTaken(pet.Name))
            {
                if(pet.IsMesh){ShowMesh();Get<TextBox>("MeshName").Focus();}
                else {Tab(true); Get<TextBox>("NameBox").Focus();}
                throw new InvalidDataException("已经有同名桌宠或场景，请换个名字另存。");
            }
            pet=ProjectProfile.Snapshot(pet,options,pet.Name);
            Packs.Save(pet);
            library.Add(catalog.Remember(pet));
            FocusPersonalLibrary();
        }
        internal void Apply()
        {
            if(scene==0 && (imported || dirty || pet.Name!=baseline.Name)) SavePet();
            options.Scene=SceneKeys[scene];
            if(scene==0)options.Selected=pet.Name;
            options.FullCat=scene==0 && pet.FullCat;
            SaveCaseOptions();
            if(scene!=0 || options.FullCat)InvalidateSceneArt();
            committed=options.Copy();
            select(pet,options);
            Choose(pet,false,scene,committed);
            Note("已启用「"+SavedName+"」。关闭窗口后继续跟随，双击托盘图标可重新打开。");
        }
        void Export()
        {
            bool zip=Sprite(pet);
            string path=ExportPath(pet.Name,"完整作品|*.pet.json"+(zip?"|仅导出动作帧包|*.zip":""),".pet.json",".zip");
            if(path==null)return;
            if(zip && path.EndsWith(".zip",StringComparison.OrdinalIgnoreCase))File.WriteAllBytes(path,Import.RenamedZip(pet));
            else Packs.Export(ProjectProfile.Snapshot(pet,options,pet.Name),path);
            Note("已导出 "+Path.GetFileName(path));
        }
        void ExportKit()
        {
            using(var folder=new Forms.FolderBrowserDialog{Description="导出 "+ModeName+" 工坊的示例、素材和制作指南"})
            {
                if(folder.ShowDialog()!=Forms.DialogResult.OK)return;
                string path=Import.ExportKit(folder.SelectedPath,is3D);
                Note("已导出模板和制作指南。");
                System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo(path){UseShellExecute=true});
            }
        }
        void Note(string text) {Label("Note").Text=text;Label("Note").ToolTip=text;}
        void Try(Action task)
        {
            try {task();}
            catch(Exception ex) {
                // Off-screen control tests have no owner to dismiss a dialog.
                if(!win.IsLoaded)throw;
                MessageBox.Show(win,ex.Message,"MouseFeat",MessageBoxButton.OK,MessageBoxImage.Warning);
            }
        }
        public void Status(bool paused) {
            isPaused=paused;UpdateDesktopBadge();
            Btn("Pause").Content=paused?"恢复跟随":"暂停跟随";
            Btn("Pause").Tag=paused?"M10 1.8 A8.2 8.2 0 1 0 10 18.2 A8.2 8.2 0 1 0 10 1.8 M8 6 L14 10 L8 14 Z":"M10 1.8 A8.2 8.2 0 1 0 10 18.2 A8.2 8.2 0 1 0 10 1.8 M8 7 V13 M12 7 V13";
        }
        public void Show()
        {
            if(!win.IsLoaded){
                win.Height=Math.Min(win.Height,SystemParameters.WorkArea.Height);
                win.Width=Math.Min(win.Width,SystemParameters.WorkArea.Width);
            }
            win.Show();
            if(win.WindowState==WindowState.Minimized)win.WindowState=WindowState.Normal;
            win.Activate();
        }
        public void Dispose()
        {
            StopAssistant();
            shuttingDown=true;
            CompositionTarget.Rendering-=Render;
            win.Close(); stage.Dispose();
        }
    }
}
