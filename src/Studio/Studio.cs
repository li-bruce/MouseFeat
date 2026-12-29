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
        readonly List<Pet> library=new List<Pet>();
        readonly List<Button> actions=new List<Button>();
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
        static readonly string[] Props={"laser","bait","wand"};
        static readonly string[] PropTitles={"激光点","鱼饵","逗猫棒"};
        string SceneTitle {get{return String.IsNullOrEmpty(options.SceneName)?SceneTitles[scene]:options.SceneName;}}
        bool NameTaken(string name){
            return library.Any(x=>Same(x.Name,name)) || presets.Any(x=>Same(x.SceneName,name)) ||
                SceneTitles.Skip(1).Any(x=>Same(x,name));
        }
        static readonly string[] SceneKeys={"","laser","fish"};
        static readonly string[] SceneTitles={"","黑猫追激光","鱼群追饵"};
        bool Personal(Pet p) {return !originals.Any(x=>Same(x.Name,p.Name));}
        string SavedName {
            get {int n=Array.IndexOf(SceneKeys,committed.Scene); return n>0?(String.IsNullOrEmpty(committed.SceneName)?SceneTitles[n]:committed.SceneName):committed.Selected;}
        }
        public Window Window { get {return win;} }
        internal Action<int> Notify;
        internal bool InSettings {get;private set;}
        internal Interaction Settings {get;private set;}
        internal void TestFrame() { stage.Render(options,true); ShowFrame(); }
        public bool Over { get {return win.IsVisible && win.IsMouseOver;} }
        public T Get<T>(string key) where T:FrameworkElement { return (T)win.FindName(key); }
        Button Btn(string key) { return Get<Button>(key); }
        TextBlock Label(string key) { return Get<TextBlock>(key); }
        StackPanel Panel(string key) { return Get<StackPanel>(key); }
        static Brush Color(string s) { return (Brush)new BrushConverter().ConvertFromString(s); }
        static bool Same(string a,string b) { return string.Equals(a,b,StringComparison.OrdinalIgnoreCase); }
        static bool Sprite(Pet p) { return !string.IsNullOrEmpty(p.Animation); }
        static bool CustomPicture(Pet p) { return Sprite(p) || !string.IsNullOrEmpty(p.Image); }
        static void Pick(Button b,bool yes)
        {
            b.Background=Color(yes?"#176C59":"#FFFFFF");
            b.BorderBrush=Color(yes?"#176C59":"#DDE4DE");
            b.Foreground=yes?Brushes.White:Color("#28443D");
        }

        public Studio(Pet[] builtin,Pet[] personal,Options initial,Action<Pet,Options> applied,Action toggle)
        {
            originals=builtin; library.AddRange(builtin); library.AddRange(personal);
            select=applied; pause=toggle; committed=initial.Copy(); options=initial.Copy();
            using(var stream=new MemoryStream(Import.Resource("Window.xaml"))) win=(Window)XamlReader.Load(stream);
            stage=new Stage(Get<Image>("Preview"));
            win.Closing+=(s,e)=>{ if(!shuttingDown) {e.Cancel=true; win.Hide();} };
            win.IsVisibleChanged+=(s,e)=>{
                CompositionTarget.Rendering-=Render;
                if(win.IsVisible) CompositionTarget.Rendering+=Render;
            };
            win.PreviewDragOver+=(s,e)=>{e.Effects=e.Data.GetDataPresent(DataFormats.FileDrop)?DragDropEffects.Copy:DragDropEffects.None;e.Handled=true;};
            win.PreviewDrop+=(s,e)=>{
                var data=e.Data.GetData(DataFormats.FileDrop) as string[];
                if(data!=null && data.Length>0) Try(()=>Open(data[0]));
                e.Handled=true;
            };
            Btn("FollowTab").Click+=(s,e)=>Tab(false);
            Btn("SkinTab").Click+=(s,e)=>Tab(true);
            Btn("Pause").Click+=(s,e)=>pause();
            Btn("Apply").Click+=(s,e)=>Try(Apply);
            Get<RadioButton>("View25D").Checked+=(s,e)=>ChangeView(false);
            Get<RadioButton>("View3D").Checked+=(s,e)=>ChangeView(true);
            Btn("Guide").Click+=(s,e)=>Try(Guide);
            Btn("Kit").Click+=(s,e)=>Try(ExportKit);
            Settings=new Interaction();
            Settings.Committed=code=>{
                if(Notify!=null)Notify(code);
                ReadingStatus();
            };
            Get<ContentControl>("SettingsHost").Content=Settings.View;
            Btn("Interactions").Click+=(s,e)=>Page(true);
            Btn("ReadingLink").Click+=(s,e)=>Page(true);
            Btn("PetsTab").Click+=(s,e)=>Page(false);
            Page(false);
            ReadingStatus();
            var prop=Get<ComboBox>("ScenePointer");
            prop.ItemsSource=PropTitles;
            prop.SelectionChanged+=(s,e)=>{
                if(loading || scene==0 || prop.SelectedIndex<0)return;
                options.ScenePointer=Props[prop.SelectedIndex];
                ChaseTip();
            };
            Btn("Keep").Click+=(s,e)=>Try(()=>{
                SavePet();
                mine=true;
                Choose(pet,false);
                Note("已加入自制库。桌面仍使用「"+SavedName+"」。");
            });
            Btn("SaveScene").Click+=(s,e)=>Try(SaveScene);
            Btn("Replay").Click+=(s,e)=>{stage.Change(originals[0],scene); stage.Play(0);ChaseTip();};
            Btn("All").Click+=(s,e)=>{ mine=false; Cards(false); };
            Btn("Mine").Click+=(s,e)=>{ mine=true; Cards(false); };
            Btn("Remove").Click+=(s,e)=>Try(()=>{
                if(MessageBox.Show(win,"从本地库移除「"+(scene==0?baseline.Name:SceneTitle)+"」？导入时的原文件会保留。","移除自制桌宠",
                    MessageBoxButton.YesNo,MessageBoxImage.Question,MessageBoxResult.No)==MessageBoxResult.Yes)
                    RemovePersonal();
            });
            Btn("Reset").Click+=(s,e)=>{
                if(Panel("Rules").Visibility==Visibility.Visible){
                    options.BoostPercent=35;options.PortalClicks=4;options.ChasePlay=false;
                    ShowRules();
                    Note("追赶已恢复默认触发条件。普通桌宠可按 Ctrl + Alt + M 开启互动。");
                    return;
                }
                if(scene!=0) {
                    var original=presets.FirstOrDefault(p=>Same(p.SceneName,options.SceneName));
                    Choose(originals[0],false,scene,original);
                    Note("已恢复场景原有设置，应用后生效。");
                }
                else if(editing) Choose(baseline,imported);
                else {options=new Options{Selected=committed.Selected,Cat3D=options.Cat3D,CatRig=options.CatRig}; Sync(); Note("已恢复跟随默认值，应用后生效。");}
            };
            Btn("ImportButton").Click+=(s,e)=>Try(ChooseFile);
            Btn("Export").Click+=(s,e)=>Try(Export);
            Get<TextBox>("NameBox").TextChanged+=(s,e)=>{
                if(loading) return;
                pet.Name=Get<TextBox>("NameBox").Text.Trim();
                Label("PetName").Text=pet.Name;
                UpdateButton();
            };
            // The last button exercises the controller, not a ninth imported clip.
            for(int i=0;i<=Clips.States.Length;i++)
            {
                int n=i;
                bool chase=i==Clips.States.Length;
                var b=new Button{Content=chase?"追赶":Clips.Titles[i],Margin=new Thickness(2,0,2,0),Padding=new Thickness(2)};
                if(chase){
                    b.ToolTip="跟着小球起跑、变向、减速。使用桌面上的跟随设置。";
                    System.Windows.Automation.AutomationProperties.SetAutomationId(b,"ChasePreview");
                }
                b.Click+=(s,e)=>Play(n);
                actions.Add(b);
                Get<System.Windows.Controls.Primitives.UniformGrid>("Actions").Children.Add(b);
            }
            var sliders=Panel("Sliders");
            SliderRow(sliders,"桌宠大小",60,200,"%",()=>options.Size,v=>options.Size=v,false);
            SliderRow(sliders,"额外间距",0,80," px",()=>scene==0?options.Distance:options.SceneDistance,v=>{if(scene==0)options.Distance=v;else options.SceneDistance=v;},false);
            SliderRow(sliders,"跟随响应",0,100,"%",()=>scene==0?options.Response:options.SceneResponse,v=>{if(scene==0)options.Response=v;else options.SceneResponse=v;},false);
            SliderRow(sliders,"静止后入睡",3,120," 秒",()=>options.Sleep,v=>options.Sleep=v,false);
            var outline=Get<CheckBox>("Outline"); var gestures=Get<CheckBox>("Gestures");
            var economy=Get<CheckBox>("Economy");
            economy.Click+=(s,e)=>options.Economy=economy.IsChecked==true;
            refresh.Add(()=>economy.IsChecked=options.Economy);
            outline.Click+=(s,e)=>options.Outline=outline.IsChecked==true;
            gestures.Click+=(s,e)=>options.Gestures=gestures.IsChecked==true;
            refresh.Add(()=>{outline.IsChecked=options.Outline;gestures.IsChecked=options.Gestures;});
            InitChase();
            MakeEditor();
            RestoreSelection();
            Tab(false);
        }
        void Page(bool settings)
        {
            CloseRig();
            InSettings=settings;
            Get<ContentControl>("SettingsHost").Visibility=settings?Visibility.Visible:Visibility.Collapsed;
            Get<Border>("Editor").Visibility=Panel("Library").Visibility=settings?Visibility.Collapsed:Visibility.Visible;
            Pick(Btn("Interactions"),settings);
            Pick(Btn("PetsTab"),!settings);
        }
        void ReadingStatus(){
            Btn("ReadingLink").Content="阅读与打字避让  ·  "+(Settings.Get<CheckBox>("Reading").IsChecked==true?"开":"关")+"    ›";
        }
        void RestoreSelection()
        {
            int mode=Math.Max(0,Array.IndexOf(SceneKeys,committed.Scene));
            var normal=library.FirstOrDefault(p=>Same(p.Name,committed.Selected))??originals[0];
            Choose(mode>0?originals[0]:normal,false,mode,committed);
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
            mine=true;
            Choose(originals[0],false,scene,saved);
            Note("已在本地保存「"+name+"」。点击「应用到桌面」启用。");
        }
        void ChaseTip()
        {
            int i=Array.IndexOf(Props,options.ScenePointer);
            Label("Tip").Text="移入画布接管"+PropTitles[Math.Max(0,i)]+"，移出后自动演示";
            Label("ChaseInfo").Text=scene==2?"六条小鱼各自转向，围着目标聚拢。":"快速移动目标，再停下来，看墨团扑向它。";
        }
        void Render(object sender,EventArgs args)
        {
            if(!InSettings && win.WindowState!=WindowState.Minimized) {SyncKey();stage.Render(options);ShowFrame();}
        }
        void ShowFrame()
        {
            if(frame==null) return;
            frame.Text=stage.Counter;
            playPause.Content=stage.Frozen?"继续":"暂停";
        }
        void SliderRow(StackPanel panel,string title,int lo,int hi,string unit,Func<int> read,Action<int> write,bool skin)
        {
            var row=new DockPanel{Margin=new Thickness(0,0,0,5)};
            var value=new TextBlock{Foreground=Color("#186F5C"),FontWeight=FontWeights.SemiBold};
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
        void Swatch(Panel row,string name,Func<string> read,Action<string> write)
        {
            var wrap=new StackPanel{Width=72};
            var b=new Button{Width=59,Height=26,ToolTip="选择"+name};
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
            UpdateButton();
        }
        void Sync()
        {
            loading=true;
            Get<TextBox>("NameBox").Text=pet.Name;
            foreach(var read in refresh) read();
            loading=false;
        }
        void Tab(bool skin)
        {
            Panel("Rules").Visibility=Visibility.Collapsed;
            Pick(Btn("RuleTab"),false);
            editing=skin;
            Panel("Follow").Visibility=skin?Visibility.Collapsed:Visibility.Visible;
            Panel("Skin").Visibility=skin && scene==0?Visibility.Visible:Visibility.Collapsed;
            Panel("SceneEditor").Visibility=skin && scene!=0?Visibility.Visible:Visibility.Collapsed;
            Pick(Btn("FollowTab"),!skin); Pick(Btn("SkinTab"),skin);
        }
        void Play(int n)
        {
            if(Rig!=null)Rig.SelectMotion(Motions[n]);
            if(scene==0 || Rig!=null || n>=9){
                bool chase=n>=Clips.States.Length;
                Get<Canvas>("Stars").Visibility=chase?Visibility.Hidden:Visibility.Visible;
                Label("Tip").Text=n==10?"传送门演示 · 缩入后在目标旁出现":n==9?"提速演示 · 加快脚步后自然减速":chase?"观察起跑和变向，移入画布接管目标，双击或连击":"移动鼠标、点击或滚动，试试它的反应";
            }
            stage.Play(n);
            for(int i=0;i<actions.Count;i++) Pick(actions[i],n==i);
        }
        void ChangeView(bool use3D)
        {
            if(!stage.Cat3DAllowed || options.Cat3D==use3D)return;
            options.Cat3D=use3D;
            stage.Render(options,true);
            Note("正在预览 "+(use3D?"3D":"2.5D")+"，点击「应用到桌面」保存。");
        }
        void SyncView()
        {
            bool available=scene==1 || (scene==0 && !imported && !dirty &&
                baseline.Name==originals[0].Name && pet.Name==baseline.Name && !CustomPicture(pet));
            stage.Cat3DAllowed=available;
            if(!available)options.Cat3D=false;
            Get<Border>("CatViews").Visibility=available?Visibility.Visible:Visibility.Collapsed;
            Label("PetType").Visibility=available?Visibility.Collapsed:Visibility.Visible;
            Get<RadioButton>(options.Cat3D?"View3D":"View25D").IsChecked=true;
        }
        void UpdateButton()
        {
            SyncView();
            Label("Applied").Text="已保存到桌面  ·  "+SavedName+(committed.Cat3D?"  ·  3D":"");
            bool modified=scene==0 && (dirty || imported || pet.Name!=baseline.Name);
            Btn("Keep").Visibility=modified?Visibility.Visible:Visibility.Collapsed;
            Btn("Apply").Content=modified?"保存并启用":"应用到桌面";
        }
        void Cards(bool reveal=true)
        {
            var container=Get<WrapPanel>("Cards");
            var shelf=Get<ScrollViewer>("Shelf");
            container.Children.Clear();
            int count=library.Count-originals.Length+presets.Count;
            Btn("All").Content="全部  "+(library.Count+2+presets.Count);
            Btn("Mine").Content="自制  "+count;
            Pick(Btn("All"),!mine);Pick(Btn("Mine"),mine);
            Label("LibraryStatus").Text=mine && count==0?"尚无自制内容":"";
            int selected=-1;
            Action<Pet,int,Options> add=(item,mode,preset)=>{
                bool custom=preset!=null || (mode==0 && Personal(item));
                string title=preset!=null?preset.SceneName:mode>0?SceneTitles[mode]:item.Name;
                bool chosen=!imported && scene==mode && (mode==0?Same(item.Name,baseline.Name):Same(title,SceneTitle));
                string key=mode+":"+title;
                int prop=preset==null?0:Array.IndexOf(Props,preset.ScenePointer)+1;
                BitmapSource img;
                if(!portraits.TryGetValue(key,out img))portraits[key]=img=Stage.Portrait(item,mode,prop,preset!=null && preset.Cat3D);
                var content=new StackPanel{Orientation=Orientation.Horizontal,Width=144};
                content.Children.Add(new Image{Source=img,Width=69,Height=56});
                var caption=new StackPanel{VerticalAlignment=VerticalAlignment.Center,Width=73,Margin=new Thickness(2,0,0,0)};
                caption.Children.Add(new TextBlock{Text=title,FontSize=13,TextTrimming=TextTrimming.CharacterEllipsis,
                    FontWeight=chosen?FontWeights.Bold:FontWeights.SemiBold});
                caption.Children.Add(new TextBlock{Text=preset!=null?(preset.Cat3D?"3D 场景":"自制场景"):mode>0?"互动场景":custom?"自制":Sprite(item)?"逐帧动画":"实时动画",
                    FontSize=11,Foreground=Color("#58746C"),Margin=new Thickness(0,4,0,0)});
                content.Children.Add(caption);
                var button=new Button{Content=content,Width=151,Height=78,Padding=new Thickness(0),
                    Margin=new Thickness(0,0,3,7),ToolTip=title,BorderThickness=new Thickness(chosen?2:1),
                    BorderBrush=Color(chosen?"#247B67":"#DCE4DE"),
                    Background=Color(chosen?"#E7F6EE":mode==1?"#FFF3EE":mode==2?"#E9F5F5":"#FFFFFF")};
                System.Windows.Automation.AutomationProperties.SetName(button,title);
                System.Windows.Automation.AutomationProperties.SetAutomationId(button,preset!=null?"CustomScene"+container.Children.Count:mode==1?"LaserCard":mode==2?"FishCard":"PetCard"+container.Children.Count);
                if(chosen)selected=container.Children.Count;
                button.Click+=(s,e)=>Try(()=>{
                    Choose(item,false,mode,preset);
                    Note(mode==0?"预览中，点击「应用到桌面」切换。":"正在工坊内试玩。应用到桌面后，下次启动也会使用此场景。");
                });
                container.Children.Add(button);
            };
            if(!mine){
                foreach(var item in originals)add(item,0,null);
                add(originals[0],1,null);add(originals[0],2,null);
            }
            foreach(var item in library.Skip(originals.Length))add(item,0,null);
            foreach(var saved in presets)add(originals[0],Array.IndexOf(SceneKeys,saved.Scene),saved);
            if(!reveal)shelf.ScrollToTop();
            else if(selected>=0){
                double y=selected/3*85;
                if(y<shelf.VerticalOffset)shelf.ScrollToVerticalOffset(y);
                else if(y+78>shelf.VerticalOffset+170)shelf.ScrollToVerticalOffset(Math.Max(0,y-85));
            }
        }
        internal void RemovePersonal()
        {
            if(scene!=0){
                string name=options.SceneName;
                if(String.IsNullOrEmpty(name))throw new InvalidOperationException("内置场景不能移除。");
                if(Same(name,committed.SceneName))throw new InvalidOperationException("这个场景正在使用。请先应用另一张卡片。");
                LocalScenes.Remove(name);
                presets.RemoveAll(p=>Same(p.SceneName,name));
                portraits.Remove(scene+":"+name);
            } else {
                if(imported || !Personal(baseline))throw new InvalidOperationException("只能移除已保存的自制桌宠。");
                if(Same(baseline.Name,committed.Selected))throw new InvalidOperationException("这只桌宠仍在使用中。请先应用另一只普通桌宠。");
                Packs.Remove(baseline);
                library.RemoveAll(p=>Same(p.Name,baseline.Name));
                portraits.Remove("0:"+baseline.Name);
            }
            mine=false;
            RestoreSelection();
            Note("已从本地库移除。");
        }
        void Choose(Pet value,bool fresh,int mode=0,Options preset=null)
        {
            CloseRig();
            bool leaving=scene!=0;
            bool rulesOpen=Panel("Rules").Visibility==Visibility.Visible;
            scene=mode;
            if(mode!=0){
                var saved=preset??committed;
                options=committed.Copy();
                options.Scene=SceneKeys[mode];
                options.Cat3D=mode==1 && saved.Cat3D;
                if(mode==1)options.CatRig=saved.CatRig;
                options.BoostPercent=saved.BoostPercent;
                options.PortalClicks=saved.PortalClicks;
                options.SceneName=preset==null?"":saved.SceneName;
                options.ScenePointer=preset==null || !Props.Contains(saved.ScenePointer)?(mode==1?"laser":"bait"):saved.ScenePointer;
                options.SceneDistance=preset!=null && saved.SceneDistance>=0?saved.SceneDistance:mode==1?15:6;
                options.SceneResponse=preset!=null && saved.SceneResponse>=0?saved.SceneResponse:mode==1?18:12;
                options.Size=saved.Size;options.Sleep=saved.Sleep;options.Outline=saved.Outline;options.Economy=saved.Economy;
                Get<ComboBox>("ScenePointer").SelectedIndex=Array.IndexOf(Props,options.ScenePointer);
                Get<TextBox>("SceneName").Text=Unique(SceneTitle);
            }else{
                if(leaving)options=committed.Copy();
                options.Cat3D=committed.Cat3D;
                options.Scene=options.SceneName=options.ScenePointer="";
                options.SceneDistance=options.SceneResponse=-1;
            }
            imported=fresh; dirty=false; baseline=value.Copy(); pet=value.Copy();
            stage.Change(pet,mode);
            bool media=CustomPicture(pet),demo=mode>0,fish=mode==2;
            if(demo || leaving || rulesOpen)Tab(false);
            Label("PetName").Text=demo?SceneTitle:pet.Name;
            Label("PetType").Text=demo?"互动场景":Sprite(pet)?"逐帧动画":media?"PNG 贴纸":"实时动画";
            Get<Border>("Backdrop").Background=Color(fish?"#D2EDEE":mode==1?"#F8E8DC":"#D9EFE6");
            var rowActions=Get<System.Windows.Controls.Primitives.UniformGrid>("Actions");
            rowActions.Visibility=demo?Visibility.Collapsed:Visibility.Visible;
            rowActions.Columns=media?Clips.States.Length:actions.Count;
            actions[Clips.States.Length].Visibility=media?Visibility.Collapsed:Visibility.Visible;
            Get<FrameworkElement>("ChaseBar").Visibility=demo?Visibility.Visible:Visibility.Collapsed;
            if(demo){
                Get<Canvas>("Stars").Visibility=Visibility.Hidden;
                ChaseTip();
            }
            Label("FollowHint").Text=demo?"在「场景编辑」更换道具并另存。按 Ctrl + Alt + 0 临时返回普通桌宠。":"始终保留系统指针，自动避开鼠标落点。";
            Btn("Export").Visibility=demo?Visibility.Collapsed:Visibility.Visible;
            Btn("Remove").Visibility=(!fresh && !demo && Personal(value)) || (demo && !String.IsNullOrEmpty(options.SceneName))?Visibility.Visible:Visibility.Collapsed;
            Get<CheckBox>("Gestures").Visibility=demo?Visibility.Collapsed:Visibility.Visible;
            Get<CheckBox>("Outline").Visibility=fish?Visibility.Collapsed:Visibility.Visible;
            Get<CheckBox>("Outline").IsEnabled=!media;
            Btn("SkinTab").Content=demo?"场景编辑":media?"素材详情":"造型编辑";
            Panel("Parts").Visibility=media?Visibility.Collapsed:Visibility.Visible;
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
                    row.Children.Add(new TextBlock{Text=stage.Info(Clips.States[i]),Foreground=Color("#186F5C"),HorizontalAlignment=HorizontalAlignment.Right});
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
                frame=new TextBlock{FontSize=13,Foreground=Color("#186F5C"),VerticalAlignment=VerticalAlignment.Center,
                    Margin=new Thickness(6,0,0,0)};
                controls.Children.Add(frame); details.Children.Add(controls);
            }
            if(media)
                details.Children.Add(new TextBlock{Margin=new Thickness(0,7,0,0),TextWrapping=TextWrapping.Wrap,FontSize=12,Foreground=Color("#60736E"),
                    Text=Sprite(pet)?"选择左侧动作，可逐帧检查循环接缝。":"单张图片支持跟随、弹动和旋转。要单独绘制走路、飞行或睡觉，请打开动画制作指南。"});
            Sync(); Play(0); Cards(); UpdateButton();
        }
        public void Open(string path)
        {
            if(path.EndsWith(".rig.json",StringComparison.OrdinalIgnoreCase)){
                string json=Packs.ReadText(path,32768);
                if(String.IsNullOrWhiteSpace(json))throw new InvalidDataException("关节文件为空。");
                RigEditor.Validate(json);
                ShowRig();
                Rig.Load(json);
                return;
            }
            var value=Import.Load(path);
            value.Name=Unique(value.Name);
            Page(false); mine=false; Choose(value,true); Tab(true);
            Note("已读入预览。检查动作后可仅保存到本地，或保存并启用。");
        }
        void ChooseFile()
        {
            var dialog=new OpenFileDialog{Title="选择宠物包、.rig.json、透明图片或动画目录中的 pet.json",
                Filter="桌宠文件|*.zip;*.json;*.png|动画包|*.zip|宠物或动画配置|*.json|透明图片|*.png"};
            if(dialog.ShowDialog(win)==true) Open(dialog.FileName);
        }
        void SavePet()
        {
            if(NameTaken(pet.Name))
            {
                Tab(true); Get<TextBox>("NameBox").Focus();
                throw new InvalidDataException("已经有同名桌宠或场景，请换个名字另存。");
            }
            Packs.Save(pet);
            library.Add(pet.Copy());
        }
        internal void Apply()
        {
            if(scene==0 && (imported || dirty || pet.Name!=baseline.Name)) SavePet();
            options.Scene=SceneKeys[scene];
            if(scene==0)options.Selected=pet.Name;
            Packs.SaveOptions(options);
            committed=options.Copy();
            select(pet,options);
            Choose(pet,false,scene,committed);
            Note("已启用「"+SavedName+"」。关闭窗口后继续跟随，双击托盘图标可重新打开。");
        }
        void Export()
        {
            bool zip=Sprite(pet);
            var dialog=new SaveFileDialog{FileName=pet.Name+(zip?".zip":".pet.json"),
                Filter=zip?"动作帧包|*.zip":"桌宠包|*.pet.json",OverwritePrompt=true};
            if(dialog.ShowDialog(win)!=true) return;
            if(zip) File.WriteAllBytes(dialog.FileName,Import.RenamedZip(pet));
            else Packs.Export(pet,dialog.FileName);
            Note("已导出 "+Path.GetFileName(dialog.FileName));
        }
        void Guide()
        {
            var path=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"templates","creator.html");
            if(!File.Exists(path))
            {
                var dir=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"MouseFeat","Guide");
                Directory.CreateDirectory(dir);
                path=Path.Combine(dir,"creator.html");
                File.WriteAllBytes(path,Import.Resource("kit/templates/creator.html"));
            }
            System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo(path){UseShellExecute=true});
        }
        void ExportKit()
        {
            var result=MessageBox.Show(win,"1   画在 128 × 128 透明画布上，保持每帧中心点一致。\n\n2   每个动作可以用一行 PNG 帧条，或一个放有 0001.png、0002.png 等图片的目录。先做 idle 待机和 walk 移动即可。\n\n3   把包含 pet.json 的文件夹拖进窗口，逐个试播，再保存。\n\n要导出空白模板、分格参考线、AI 提示词和蓝羽示例吗？","制作自己的动画",MessageBoxButton.YesNo,MessageBoxImage.Information);
            if(result!=MessageBoxResult.Yes)return;
            using(var folder=new Forms.FolderBrowserDialog{Description="选择模板导出位置"})
            {
                if(folder.ShowDialog()!=Forms.DialogResult.OK)return;
                string path=Import.ExportKit(folder.SelectedPath);
                Note("已导出模板和制作指南。");
                System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo(path){UseShellExecute=true});
            }
        }
        void Note(string text) {Label("Note").Text=text;Label("Note").ToolTip=text;}
        void Try(Action task)
        {
            try {task();}
            catch(Exception ex) {MessageBox.Show(win,ex.Message,"MouseFeat",MessageBoxButton.OK,MessageBoxImage.Warning);}
        }
        public void Status(bool paused) { Btn("Pause").Content=paused?"恢复跟随":"暂停跟随"; }
        public void Show()
        {
            win.Show();
            if(win.WindowState==WindowState.Minimized)win.WindowState=WindowState.Normal;
            win.Activate();
        }
        public void Dispose()
        {
            shuttingDown=true;
            CompositionTarget.Rendering-=Render;
            win.Close(); stage.Dispose();
        }
    }
}
