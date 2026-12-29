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
    internal sealed class Studio : IDisposable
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
        bool loading,editing,dirty,imported,shuttingDown;
        public Window Window { get {return win;} }
        internal Action<int> Notify;
        internal bool InSettings {get;private set;}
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
            Btn("Guide").Click+=(s,e)=>Try(Guide);
            Btn("Kit").Click+=(s,e)=>Try(ExportKit);
            Btn("Interactions").Click+=(s,e)=>Try(()=>{
                var panel=new Interaction();
                panel.Window.Owner=win;
                InSettings=true;
                if(Notify!=null)Notify(2);
                try {
                    if(panel.Window.ShowDialog()==true){
                        if(Notify!=null)Notify(panel.Result);
                        Note(panel.Result==9?"设置已保存。当前为普通跟随。":"互动已开启。移出工坊试玩，从托盘右键菜单可退出互动。");
                    }
                } finally {
                    InSettings=false;
                    if(Notify!=null)Notify(Over?2:3);
                }
            });
            Btn("Reset").Click+=(s,e)=>{
                if(editing) Choose(baseline,imported);
                else {options=new Options{Selected=committed.Selected}; Sync(); Note("已恢复跟随默认值，应用后生效。");}
            };
            Btn("ImportButton").Click+=(s,e)=>Try(ChooseFile);
            Btn("Export").Click+=(s,e)=>Try(Export);
            Get<TextBox>("NameBox").TextChanged+=(s,e)=>{
                if(loading) return;
                pet.Name=Get<TextBox>("NameBox").Text.Trim();
                Label("PetName").Text=pet.Name;
                UpdateButton();
            };
            for(int i=0;i<Clips.States.Length;i++)
            {
                int n=i;
                var b=new Button{Content=Clips.Titles[i],Margin=new Thickness(2,0,2,0),Padding=new Thickness(2)};
                b.Click+=(s,e)=>Play(n);
                actions.Add(b);
                Get<System.Windows.Controls.Primitives.UniformGrid>("Actions").Children.Add(b);
            }
            var sliders=Panel("Sliders");
            SliderRow(sliders,"桌宠大小",60,200,"%",()=>options.Size,v=>options.Size=v,false);
            SliderRow(sliders,"额外间距",0,80," px",()=>options.Distance,v=>options.Distance=v,false);
            SliderRow(sliders,"跟随响应",0,100,"%",()=>options.Response,v=>options.Response=v,false);
            SliderRow(sliders,"静止后入睡",3,120," 秒",()=>options.Sleep,v=>options.Sleep=v,false);
            var outline=Get<CheckBox>("Outline"); var gestures=Get<CheckBox>("Gestures");
            var economy=Get<CheckBox>("Economy");
            economy.Click+=(s,e)=>options.Economy=economy.IsChecked==true;
            refresh.Add(()=>economy.IsChecked=options.Economy);
            outline.Click+=(s,e)=>options.Outline=outline.IsChecked==true;
            gestures.Click+=(s,e)=>options.Gestures=gestures.IsChecked==true;
            refresh.Add(()=>{outline.IsChecked=options.Outline;gestures.IsChecked=options.Gestures;});
            MakeEditor();
            Choose(library.FirstOrDefault(p=>Same(p.Name,initial.Selected))??library[0],false);
            Tab(false);
        }
        void Render(object sender,EventArgs args)
        {
            if(!InSettings && win.WindowState!=WindowState.Minimized) {stage.Render(options);ShowFrame();}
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
            if(!library.Any(x=>Same(x.Name,name)))return name;
            string stem=name.Substring(0,Math.Min(25,name.Length));
            int n=2;
            while(library.Any(x=>Same(x.Name,stem+" "+n))) n++;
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
            editing=skin;
            Panel("Follow").Visibility=skin?Visibility.Collapsed:Visibility.Visible;
            Panel("Skin").Visibility=skin?Visibility.Visible:Visibility.Collapsed;
            Pick(Btn("FollowTab"),!skin); Pick(Btn("SkinTab"),skin);
        }
        void Play(int n)
        {
            stage.Play(n);
            for(int i=0;i<actions.Count;i++) Pick(actions[i],n==i);
        }
        void UpdateButton()
        {
            Btn("Apply").Content=dirty || imported || pet.Name!=baseline.Name ? "保存并启用" : "应用到桌面";
        }
        void Cards()
        {
            var container=Panel("Cards");
            container.Children.Clear();
            foreach(var entry in library)
            {
                var item=entry;
                bool chosen=!imported && Same(item.Name,baseline.Name);
                var content=new StackPanel();
                BitmapSource img;
                if(!portraits.TryGetValue(item.Name,out img)) portraits[item.Name]=img=Stage.Portrait(item);
                content.Children.Add(new Image{Source=img,Width=88,Height=59});
                content.Children.Add(new TextBlock{Text=item.Name,HorizontalAlignment=HorizontalAlignment.Center,
                    TextTrimming=TextTrimming.CharacterEllipsis,MaxWidth=89,FontWeight=chosen?FontWeights.Bold:FontWeights.Normal});
                var button=new Button{Content=content,Width=111,Height=94,Padding=new Thickness(1),
                    Margin=new Thickness(0,0,item==library.Last()?0:11,0),ToolTip=item.Name,BorderThickness=new Thickness(chosen?2:1),
                    BorderBrush=Color(chosen?"#247B67":"#DCE4DE"),Background=Color(chosen?"#EDF8F2":"#FFFFFF")};
                button.Click+=(s,e)=>{Choose(item,false);Note("预览中，点击「应用到桌面」切换。");};
                container.Children.Add(button);
            }
        }
        void Choose(Pet value,bool fresh)
        {
            imported=fresh; dirty=false; baseline=value.Copy(); pet=value.Copy();
            stage.Change(pet);
            bool media=CustomPicture(pet);
            Label("PetName").Text=pet.Name;
            Label("PetType").Text=Sprite(pet)?"逐帧动画":media?"PNG 贴纸":"骨骼动画";
            Get<CheckBox>("Outline").IsEnabled=!media;
            Btn("SkinTab").Content=media?"素材详情":"造型编辑";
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
            var value=Import.Load(path);
            value.Name=Unique(value.Name);
            Choose(value,true); Tab(true);
            Note("已读入预览。确认动作和名称后，点击「保存并启用」。");
        }
        void ChooseFile()
        {
            var dialog=new OpenFileDialog{Title="选择宠物包、透明图片或动画目录中的 pet.json",
                Filter="桌宠文件|*.zip;*.json;*.png|动画包|*.zip|宠物或动画配置|*.json|透明图片|*.png"};
            if(dialog.ShowDialog(win)==true) Open(dialog.FileName);
        }
        internal void Apply()
        {
            if(imported || dirty || pet.Name!=baseline.Name)
            {
                if(library.Any(x=>Same(x.Name,pet.Name)))
                {
                    Tab(true); Get<TextBox>("NameBox").Focus();
                    throw new InvalidDataException("已经有同名桌宠，请换个名字另存。");
                }
                Packs.Save(pet); library.Add(pet.Copy());
            }
            options.Selected=pet.Name;
            Packs.SaveOptions(options);
            committed=options.Copy();
            select(pet,options);
            Choose(pet,false);
            if(library.Count>4) Get<ScrollViewer>("Shelf").ScrollToHorizontalOffset(121*Math.Max(0,library.FindIndex(p=>p.Name==pet.Name)-3));
            Note("已启用「"+pet.Name+"」。关闭窗口后继续跟随，双击托盘图标可重新打开。");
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
