using System;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;

namespace MouseFeat
{
    internal static class StudioChecks
    {
        static void Click(Button button)
        {
            button.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        }
        static void Capture(Studio studio,string name)
        {
            Snapshot(studio.Window,name,1064,732);
        }
        static void Card(Studio studio,int index)
        {
            var cards=studio.Get<WrapPanel>("Cards");
            Checks.Require(studio.AtHome && index>=0 && index<cards.Children.Count,"card must be on the current shelf");
            Click((Button)cards.Children[index]);
            Checks.Require(!studio.AtHome && !studio.InSettings &&
                studio.Get<Grid>("CasePage").Visibility==Visibility.Visible &&
                studio.Get<Grid>("Home").Visibility==Visibility.Collapsed,"card opens a single project");
            studio.TestFrame();
        }
        static void Home(Studio studio)
        {
            Click(studio.Get<Button>("PetsTab"));
            Checks.Require(studio.AtHome && studio.Get<Grid>("Home").Visibility==Visibility.Visible &&
                studio.Get<Grid>("CasePage").Visibility==Visibility.Collapsed,"return to gallery");
        }
        static void Library(Studio studio,bool render)
        {
            var cards=studio.Get<WrapPanel>("Cards");
            var empty=studio.Get<StackPanel>("Empty");
            var search=studio.Get<TextBox>("Search");
            Checks.Require(studio.AtHome && !studio.Is3D && cards.Children.Count==6 &&
                studio.Get<Grid>("Subpage").Visibility==Visibility.Collapsed,"2D starts on the library without an editor");
            if(render)Capture(studio,"library-2d");
            CheckShelfLayout(studio);
            Click(studio.Get<Button>("Mine"));
            Checks.Require(cards.Children.Count==0 && empty.Visibility==Visibility.Visible,"empty personal library");
            if(render)Capture(studio,"library-empty");
            Click(studio.Get<Button>("EmptyAll"));
            Checks.Require(cards.Children.Count==6 && empty.Visibility==Visibility.Collapsed,"recover from an empty library");
            search.Text="鱼群";
            Checks.Require(cards.Children.Count==1 && studio.Get<Button>("ClearSearch").Visibility==Visibility.Visible,"filter 2D scene by name");
            search.Text="no-such-pet-947";
            Checks.Require(cards.Children.Count==0 && empty.Visibility==Visibility.Visible,"empty search");
            Click(studio.Get<Button>("ClearSearch"));
            Checks.Require(search.Text=="" && cards.Children.Count==6,"clear search");
            Click(studio.Get<Button>("SwitchStudio"));
            Checks.Require(studio.AtHome && studio.Is3D && cards.Children.Count==3,"3D starts with its own three cards");
            if(render)Capture(studio,"library-3d");
            CheckShelfLayout(studio);
            Checks.Require(studio.Get<Image>("Preview").Source==null,"no preview surface on the shelf");
            Click(studio.Get<Button>("Guide"));
            Checks.Require(studio.Get<Grid>("ModelGuide").Visibility==Visibility.Visible &&
                studio.Get<Image>("GuideArt").Source!=null,"3D guide has its own model example");
            if(render)Capture(studio,"blender-guide");
            Home(studio);
            search.Text="麦芽";
            Checks.Require(cards.Children.Count==1,"find 3D model");
            Click(studio.Get<Button>("SwitchStudio"));
            Checks.Require(!studio.Is3D && search.Text=="" && cards.Children.Count==6,"switching studios resets the search");
            search.Text="麦芽";
            Checks.Require(cards.Children.Count==0,"3D models stay out of 2D search");
            Click(studio.Get<Button>("ClearSearch"));
            Click(studio.Get<Button>("Interactions"));
            Checks.Require(studio.InSettings && !studio.AtHome,"global preferences from gallery");
            Home(studio);
        }
        static void CheckShelfLayout(Studio studio)
        {
            var shell=studio.Get<Grid>("Shell");
            shell.Measure(new Size(1064,732));
            shell.Arrange(new Rect(0,0,1064,732));
            shell.UpdateLayout();
            var cards=studio.Get<WrapPanel>("Cards").Children;
            var shelf=studio.Get<ScrollViewer>("Shelf");
            Point first=cards[0].TranslatePoint(new Point(),shelf);
            Point third=cards[2].TranslatePoint(new Point(),shelf);
            var last=(Button)cards[cards.Count-1];
            Point bottom=last.TranslatePoint(new Point(last.ActualWidth,last.ActualHeight),shelf);
            Checks.Require(third.X>first.X && Math.Abs(first.Y-third.Y)<1 &&
                bottom.X<=shelf.ActualWidth+1 && bottom.Y<=shelf.ActualHeight+1,
                "all built-ins fit on the first screen in three columns");
        }
        static void SettingsFromCase(Studio studio,bool render)
        {
            int notice=0;
            studio.Notify=n=>notice=n;
            string title=studio.Get<TextBlock>("PageTitle").Text;
            var economy=studio.Get<CheckBox>("Economy");
            economy.IsChecked=false;
            economy.RaiseEvent(new RoutedEventArgs(CheckBox.ClickEvent));
            Click(studio.Get<Button>("Interactions"));
            Checks.Require(studio.InSettings && studio.Get<ContentControl>("SettingsHost").Content==studio.Settings.View &&
                studio.Get<Grid>("CasePage").Visibility==Visibility.Collapsed,"global preferences hide the project editor");
            studio.Settings.Get<CheckBox>("Reading").IsChecked=true;
            string[] pages={"Mouse","Pointer","Keys"};
            foreach(string key in pages){
                studio.Settings.Get<RadioButton>(key+"Nav").IsChecked=true;
                studio.Window.Dispatcher.Invoke(DispatcherPriority.Render,new Action(()=>{}));
                foreach(string page in pages)
                    Checks.Require(studio.Settings.Get<StackPanel>(page+"Page").Visibility==
                        (page==key?Visibility.Visible:Visibility.Collapsed),"only selected settings page is visible: "+key);
                if(render)Capture(studio,key=="Mouse"?"interaction":"interaction-"+key.ToLowerInvariant());
            }
            Click(studio.Settings.Get<Button>("KeepMode"));
            Checks.Require(notice==10 && new Interaction().Get<CheckBox>("Reading").IsChecked==true,"save while keeping mode");
            Click(studio.Get<Button>("PetsTab"));
            Checks.Require(!studio.InSettings && !studio.AtHome && studio.Get<TextBlock>("PageTitle").Text==title &&
                studio.Get<Grid>("CasePage").Visibility==Visibility.Visible && economy.IsChecked==false &&
                Packs.LoadOptions().Economy,"global settings preserve the draft and leave the desktop alone");
            economy.IsChecked=true;
            economy.RaiseEvent(new RoutedEventArgs(CheckBox.ClickEvent));
        }
        static void Snapshot(Window window,string name,int w,int h)
        {
            var view=(Viewbox)window.Content;
            var panel=(Grid)view.Child;
            window.Dispatcher.Invoke(DispatcherPriority.Render,new Action(()=>{}));
            panel.Measure(new Size(w,h));
            panel.Arrange(new Rect(0,0,w,h));
            panel.UpdateLayout();
            var capture=new RenderTargetBitmap((int)Math.Ceiling(w*1.25),(int)Math.Ceiling(h*1.25),120,120,PixelFormats.Pbgra32);
            capture.Render(panel);
            var png=new PngBitmapEncoder();
            png.Frames.Add(BitmapFrame.Create(capture));
            using(var stream=File.Create("build/"+name+".png")) png.Save(stream);
        }
        static void PreviewTrace(Pet cat)
        {
            var canvas=new WriteableBitmap(964,586,192,192,PixelFormats.Pbgra32,null);
            var data=new int[canvas.PixelWidth*canvas.PixelHeight];
            var stamps=new System.Collections.Generic.HashSet<int>();
            for(int mode=0;mode<=2;mode++)using(var view=new NativePreview(cat,mode)){
                int hash=0;
                for(int i=0;i<90;i++){
                    var f=new NativePreview.Frame{Size=100,Distance=12,Response=25,Sleep=12,Outline=1,
                        Time=i/60.0,Delta=1.0/60,Live=i>=25 && i<65?1:0,
                        X=900-i*10,Y=310,Action=2,Clicks=i==33?1:0,Wheel=i==47?1:0,
                        Gestures=1,Prop=mode};
                    view.Draw(canvas,f);
                    if(i%5!=0)continue;
                    canvas.CopyPixels(data,canvas.PixelWidth*4,0);
                    int visible=0;
                    for(int j=0;j<data.Length;j+=13)if(data[j]!=0) {
                        hash=unchecked(hash*31+data[j]);
                        visible++;
                    }
                    Checks.Require(visible>80,"empty procedural preview");
                }
                Checks.Require(stamps.Add(hash),"duplicate procedural scene");
            }
            Console.WriteLine("PASS 270 shared renderer frames, hover, return, gestures and distinct visible output");
        }
        static void CompareCatViews(Pet cat)
        {
            // Same clock and action in fresh previews: animation alone cannot make the images differ.
            var canvas=new WriteableBitmap(964,586,192,192,PixelFormats.Pbgra32,null);
            var flat=new int[canvas.PixelWidth*canvas.PixelHeight];
            var model=new int[flat.Length];
            for(int mode=0;mode<=1;mode++){
                for(int view=0;view<=1;view++)using(var preview=new NativePreview(cat,mode)){
                    preview.Draw(canvas,new NativePreview.Frame{Action=2,Size=100,Time=.24,Delta=.016,
                        Distance=15,Response=18,Outline=1,Sleep=12,Cat3D=view});
                    canvas.CopyPixels(view==0?flat:model,canvas.PixelWidth*4,0);
                }
                int changed=0, visible=0;
                for(int i=0;i<flat.Length;i++){
                    if(flat[i]!=model[i])changed++;
                    if(model[i]!=0)visible++;
                }
                Checks.Require(changed>500 && visible>500,"3D cat must change the rendered image in mode "+mode);
            }
        }
        static void ChaseTrace(Studio studio,Pet cat,bool render)
        {
            // Replay both renderers on the real preview surface with a fixed
            // clock, so screen captures and travel checks do not depend on CPU speed.
            var canvas=(WriteableBitmap)studio.Get<Image>("Preview").Source;
            int w=canvas.PixelWidth,h=canvas.PixelHeight;
            var pixels=new int[w*h];
            for(int model=0;model<2;model++)using(var view=new NativePreview(cat,0)){
                int first=0,peak=0,turn=0,right=0,last=0;
                for(int i=0;i<=240;i++){
                    view.Draw(canvas,new NativePreview.Frame {Action=8,Size=100,Time=i/30.0,Delta=1.0/30,
                        Distance=12,Response=70,Outline=1,Gestures=1,Sleep=12,Cat3D=model});
                    if(render && i==138 && model==1) Capture(studio,"studio-chase");
                    if(i%3!=0)continue;
                    canvas.CopyPixels(pixels,w*4,0);
                    int count=0,sum=0;
                    for(int y=0;y<h;y+=3)for(int x=0;x<w;x+=3){
                        int pixel=pixels[y*w+x];
                        // Isolate black fur from the white outline and the amber target.
                        if(((uint)pixel >> 24)<224 || ((pixel>>16)&255)>110)continue;
                        count++; sum+=x;
                        Checks.Require(x>3 && x<w-4 && y>3 && y<h-4,"chase actor clipped");
                    }
                    Checks.Require(count>140,"missing chase actor");
                    int center=sum/count;
                    if(i==24)first=center;
                    if(i>=36 && i<84)peak=Math.Max(peak,center);
                    if(i==111)turn=center;
                    if(i==177)right=center;
                    if(i==240)last=center;
                }
                Checks.Require(peak>first+130 && peak>turn+130 && right>turn+300 && right>last+300,
                    "chase must turn before the first catch and finish the next run "+first+"/"+peak+"/"+turn+"/"+right+"/"+last);
            }
            Console.WriteLine("PASS 2.5D and 3D chase, reversal, second run and visible actor");
        }
        public static void Run(bool render)
        {
            string env=Environment.GetEnvironmentVariable("MOUSEFEAT_DATA");
            string tmp=Directory.CreateDirectory(Path.Combine(Path.GetTempPath(),"mousefeat-studio-"+Guid.NewGuid().ToString("N"))).FullName;
            Environment.SetEnvironmentVariable("MOUSEFEAT_DATA",tmp);
            try
            {
                var pets=Program.Originals();
                LibraryIndexChecks.Run();
                PreviewTrace(pets[0]);
                CompareCatViews(pets[0]);
                Checks.Require(pets.Length==4 && pets[3].Name=="蓝羽","built-ins");
                var folder=Import.Load(Path.GetFullPath("examples/蓝羽"));
                folder.Name="测试鸟";
                Checks.Require(Clips.Check(Import.RenamedZip(folder))=="测试鸟","renamed pack");
                string kit=Import.ExportKit(tmp);
                WorkshopChecks.Run(kit,pets,(studio,name)=>{if(render)Capture(studio,name);});
                MeshChecks.Run(kit,pets,(studio,name)=>{if(render)Capture(studio,name);});
                Checks.Require(File.Exists(Path.Combine(kit,"templates/creator.html")),"offline creator missing");
                Checks.Require(File.Exists(Path.Combine(kit,"templates/128px/pet.json")) && File.Exists(Path.Combine(kit,"docs/ANIMATION.md")),"kit missing");
                var project=Directory.CreateDirectory(Path.Combine(tmp,"new animation")).FullName;
                File.Copy(Path.Combine(kit,"templates/128px/pet.json"),Path.Combine(project,"pet.json"));
                var idle=Directory.CreateDirectory(Path.Combine(project,"idle")).FullName;
                using(var one=new System.Drawing.Bitmap(128,128))
                {
                    one.SetPixel(64,64,System.Drawing.Color.Red);
                    one.Save(Path.Combine(idle,"0002.png"),System.Drawing.Imaging.ImageFormat.Png);
                    one.SetPixel(64,64,System.Drawing.Color.Blue);
                    one.Save(Path.Combine(idle,"0001.png"),System.Drawing.Imaging.ImageFormat.Png);
                }
                File.Copy("examples/蓝羽/walk.png",Path.Combine(project,"walk.png"));
                var interactive=new Interaction();
                Checks.Require(interactive.Mappings.Length==9 && interactive.Get<CheckBox>("Reading").IsChecked==true,"interaction defaults");
                Checks.Require(interactive.Mappings[0].SelectedIndex==0 && interactive.Mappings[1].SelectedIndex==7 &&
                    interactive.Mappings[7].SelectedIndex==9 && interactive.Mappings[8].SelectedIndex==9,
                    "single click probes, both wheels chase tail");
                File.WriteAllText(Path.Combine(tmp,"play.json"),"{\"Press\":\"click\",\"Single\":\"none\",\"WheelUp\":\"roll\",\"WheelDown\":\"dizzy\"}");
                var migrated=new Interaction();
                Checks.Require(migrated.Mappings[8].SelectedIndex==9 && migrated.Mappings[0].SelectedIndex==0 &&
                    migrated.Mappings[1].SelectedIndex==7,"legacy click and wheel defaults migrate together");
                migrated.Mappings[8].SelectedIndex=10;
                migrated.Save();
                Checks.Require(new Interaction().Mappings[8].SelectedIndex==10,"explicit wheel mapping survives a reload");
                interactive.Get<CheckBox>("Reading").IsChecked=false;
                interactive.Mappings[2].SelectedIndex=6;
                interactive.ImportPointer(Path.Combine(idle,"0001.png"));
                interactive.ImportPointer(Path.Combine(idle,"0001.png"));
                interactive.Save();
                var restored=new Interaction();
                Checks.Require(restored.Mappings[2].SelectedIndex==6 && restored.Get<CheckBox>("Reading").IsChecked==false &&
                    restored.Get<ComboBox>("Pointer").SelectedItem.ToString()=="自定义 · 0001 2" && Directory.GetFiles(Path.Combine(tmp,"Pointers")).Length==2,"custom pointer and command round trip");
                restored.Mappings[2].SelectedIndex=3;
                restored.Get<ComboBox>("Pointer").SelectedIndex=0;
                restored.Get<CheckBox>("Reading").IsChecked=true;
                restored.Save();
                Console.WriteLine("PASS interaction settings, 9 bindings and imported pointer persistence");
                var custom=Import.Load(Path.Combine(project,"pet.json"));
                using(var clips=new Clips(Convert.FromBase64String(custom.Animation)))
                {
                    Checks.Require(clips.Frames(0)==2 && clips.Frames(1)==12 && clips.Frames(2)==12 && clips.Frames(3)==2,"sequence, strip, fallback");
                }
                File.Copy("examples/蓝羽/idle.png",Path.Combine(project,"idle.png"));
                bool rejected=false;
                try { Import.Load(project); } catch(InvalidDataException) { rejected=true; }
                Checks.Require(rejected,"conflicting frame sources");
                using(var trial=new Studio(pets,new Pet[0],new Options(),(p,o)=>{},()=>{})){
                    trial.OpenWorkspace(true);
                    Card(trial,0);
                    Checks.Require(trial.Is3D && trial.Get<Button>("RigTab").Visibility==Visibility.Visible &&
                        trial.Get<Button>("SkinTab").Visibility==Visibility.Visible,"3D ink cat exposes rig and coat tools");
                    Click(trial.Get<Button>("SkinTab"));
                    Checks.Require(trial.Get<StackPanel>("Coat").Visibility==Visibility.Visible &&
                        trial.Get<StackPanel>("Parts").Visibility==Visibility.Collapsed &&
                        trial.Get<StackPanel>("CatSwatches").Children.Count==3,"3D exposes supported coat colors only");
                    Click(trial.Get<Button>("RuleTab"));
                    Click(trial.Get<Button>("BasicRules"));
                    Checks.Require(!trial.Get<Button>("TestBoost").IsEnabled && !trial.Get<Button>("TestPortal").IsEnabled,"basic profile");
                    Click(trial.Get<Button>("FullRules"));
                    trial.TestFrame();
                    Checks.Require(trial.Get<Slider>("BoostSlider").Value==35 && trial.Get<ComboBox>("PortalCount").SelectedIndex==1,"full preset defaults");
                    if(render)Capture(trial,"chase-rules");
                    Click(trial.Get<Button>("TestPortal"));
                    trial.TestFrame();
                    var canvas=(WriteableBitmap)trial.Get<Image>("Preview").Source;
                    using(var preview=new NativePreview(pets[0],0)) {
                        for(int i=0;i<=38;i++)
                            preview.Draw(canvas,new NativePreview.Frame{Action=10,Size=100,Time=i/60.0,Delta=1.0/60,
                                Distance=12,Response=70,Sleep=12,Outline=1,PortalClicks=4,BoostPercent=35});
                        if(render)Capture(trial,"portal-preview");
                    }
                    Click(trial.Get<Button>("BasicRules"));
                    Checks.Require(trial.Get<TextBlock>("Tip").Text.Contains("变向"),"disabled demo returns to normal pursuit");
                    Click(trial.Get<Button>("FullRules"));
                    trial.Get<Slider>("BoostSlider").Value=45;
                    trial.Get<ComboBox>("PortalCount").SelectedIndex=2;
                    Click(trial.Get<Button>("RigTab"));
                    Click((Button)trial.Rig.Root.FindName("Example"));
                    ((ComboBox)trial.Rig.Root.FindName("Motion")).SelectedIndex=9;
                    trial.TestFrame();
                    Checks.Require(trial.Get<Border>("RigPanel").IsVisible || trial.Get<Border>("RigPanel").Visibility==Visibility.Visible,"3D page");
                    Click(trial.Get<Button>("FrameLock"));
                    int[] before=new int[canvas.PixelWidth*canvas.PixelHeight];
                    int[] after=new int[before.Length];
                    canvas.CopyPixels(before,canvas.PixelWidth*4,0);
                    ((Slider)trial.Rig.Root.FindName("Rig_head")).Value=17;
                    canvas.CopyPixels(after,canvas.PixelWidth*4,0);
                    Checks.Require(!before.SequenceEqual(after),"joint changes affect the frozen 3D pose");
                    trial.TestFrame();canvas.CopyPixels(before,canvas.PixelWidth*4,0);
                    Checks.Require(before.SequenceEqual(after),"freeze selected key");
                    if(render)Capture(trial,"rig-editor");
                    Click(trial.Get<Button>("FrameLock"));
                    trial.Apply();
                    var chosen=Packs.LoadOptions();
                    Checks.Require(chosen.Cat3D && chosen.CatRig.Contains("boost") && chosen.ChasePlay &&
                        chosen.BoostPercent==45 && chosen.PortalClicks==5,"persist rig and conditions");
                    Home(trial);
                    Card(trial,2);
                    Click(trial.Get<Button>("RuleTab"));
                    Checks.Require(trial.Get<Slider>("BoostSlider").Value==35 &&
                        trial.Get<ComboBox>("PortalCount").SelectedIndex==1,"laser starts independently from the 3D cat");
                    trial.Get<Slider>("BoostSlider").Value=42;
                    trial.Get<ComboBox>("PortalCount").SelectedIndex=2;
                    Click(trial.Get<Button>("SkinTab"));
                    trial.Get<TextBox>("SceneName").Text="测试五击";
                    Click(trial.Get<Button>("SaveScene"));
                    var saved=LocalScenes.All().Single();
                    Checks.Require(saved.Cat3D && saved.CatRig=="" && saved.PortalClicks==5 && saved.BoostPercent==42,"independent 3D scene rules");
                    trial.RemovePersonal();
                    Checks.Require(trial.AtHome && trial.Is3D,"deleting a scene returns to the same library");
                    trial.Open(Path.Combine(kit,"examples/ink-cat.rig.json"));
                    trial.TestFrame();
                    Checks.Require(trial.Rig!=null,"open standalone rig file");
                    trial.Open(Path.Combine(kit,"蓝羽.zip"));
                    Checks.Require(!trial.Is3D && trial.Rig==null && trial.Get<Button>("RigTab").Visibility==Visibility.Collapsed,
                        "opening sprites routes from the 3D editor to 2D");
                    Click(trial.Get<Button>("RuleTab"));
                    trial.TestFrame();
                    Click(trial.Get<Button>("TestBoost"));
                    trial.TestFrame();
                    Checks.Require(trial.Get<TextBlock>("RuleCoverage").Text.Contains("8 / 15"),"preview authored clips");
                    trial.Open(Path.GetFullPath("examples/cat-chase.zip"));
                    Click(trial.Get<Button>("RuleTab"));
                    trial.TestFrame();
                    Checks.Require(trial.Get<TextBlock>("RuleCoverage").Text.Contains("11 / 15"),"legacy creator chase expansion");
                    Click(trial.Get<Button>("TestPortal"));
                    trial.TestFrame();
                    Click(trial.Get<Button>("Reset"));
                    Checks.Require(trial.Get<Slider>("BoostSlider").Value==35 && !trial.Get<CheckBox>("ChasePlay").IsChecked.Value,"reset only chase configuration");
                    Checks.Require(trial.Get<TextBlock>("RulePreset").Text=="互动未开启","prompt for chase activation");
                    if(render)Capture(trial,"chase-pack");
                }
                Packs.SaveOptions(new Options());
                Console.WriteLine("PASS 3D workshop, rules, .rig.json, local scene and frame pack preview");
                string active=null;
                using(var studio=new Studio(pets,new Pet[0],new Options(),(p,o)=>active=p.Name,()=>{}))
                {
                    var cards=studio.Get<WrapPanel>("Cards");
                    var actions=studio.Get<System.Windows.Controls.Primitives.UniformGrid>("Actions");
                    Library(studio,render);
                    Card(studio,0);
                    Checks.Require(actions.Children.Count==10 && actions.Columns==5 && actions.Rows==2 &&
                        studio.Get<Button>("RigTab").Visibility==Visibility.Collapsed &&
                        studio.Get<Button>("SkinTab").Visibility==Visibility.Visible,"2D controls follow the selected pet");
                    if(render)Capture(studio,"studio");
                    SettingsFromCase(studio,render);
                    Home(studio);
                    studio.OpenWorkspace(true);
                    Card(studio,0);
                    Checks.Require(studio.Is3D && !Packs.LoadOptions().Cat3D,"preview leaves desktop unchanged");
                    if(render)Capture(studio,"studio-3d");
                    for(int i=1;i<9;i++){
                        Click((Button)actions.Children[i]);
                        studio.TestFrame();
                        if(i==5 || i==6)Checks.Require(studio.Get<TextBlock>("Tip").Text.Contains(i==5?"向左追尾":"向右追尾"),"directional wheel preview");
                        if(render && i==2)Capture(studio,"studio-3d-run");
                    }
                    var chase=(Button)actions.Children[9];
                    Click(chase);
                    studio.TestFrame();
                    Checks.Require(chase.Content.ToString()=="追赶" && chase.Visibility==Visibility.Visible &&
                        studio.Get<TextBlock>("Tip").Text.Contains("变向"),"chase scenario selectable");
                    ChaseTrace(studio,pets[0],render);
                    studio.Apply();
                    Checks.Require(!studio.AtHome && Packs.LoadOptions().Cat3D,"apply 3D cat and remain in detail");
                    using(var reopened=new Studio(pets,new Pet[0],Packs.LoadOptions(),(p,o)=>{},()=>{})){
                        Checks.Require(reopened.AtHome && reopened.Is3D,"restore active 3D library");
                        Card(reopened,0);
                        Checks.Require(reopened.Get<TextBlock>("PageTitle").Text=="墨团","open restored 3D cat");
                    }
                    studio.OpenWorkspace(false);
                    Card(studio,1);
                    Checks.Require(!studio.Is3D && studio.Get<TextBlock>("PetName").Text=="枫糖" &&
                        Packs.LoadOptions().Cat3D,"2D browsing leaves 3D resident alone");
                    Home(studio);
                    Card(studio,0);
                    studio.Apply();
                    Checks.Require(!Packs.LoadOptions().Cat3D,"switch back to 2D");
                    foreach(int index in new[]{4,5}) {
                        string scene=index==4?"laser":"fish";
                        Home(studio);
                        Card(studio,index);
                        Checks.Require(studio.Get<TextBlock>("PetName").Text==(index==4?"黑猫追激光":"鱼群追饵") &&
                            actions.Visibility==Visibility.Collapsed,"chase card preview");
                        Checks.Require(studio.Get<Button>("TemplateTab").Visibility==Visibility.Collapsed &&
                            studio.Get<Button>("RuleTab").Visibility==(index==4?Visibility.Visible:Visibility.Collapsed),
                            "scene navigation shows only applicable tools");
                        for(int n=0;n<8;n++)studio.TestFrame();
                        if(render) Capture(studio,"studio-"+scene);
                        Click(studio.Get<Button>("Replay"));
                        studio.Apply();
                        Checks.Require(Packs.LoadOptions().Scene==scene && Packs.LoadOptions().Selected=="墨团","persist scene");
                        using(var reopened=new Studio(pets,new Pet[0],Packs.LoadOptions(),(p,o)=>{},()=>{})) {
                            Checks.Require(reopened.AtHome && !reopened.Is3D,"restore 2D scene library");
                            Card(reopened,index);
                            Checks.Require(reopened.Get<TextBlock>("PetName").Text==studio.Get<TextBlock>("PetName").Text,"restore scene");
                        }
                    }
                    studio.OpenWorkspace(true);
                    Card(studio,2);
                    if(render) Capture(studio,"studio-3d-laser");
                    Click(studio.Get<Button>("SkinTab"));
                    studio.Get<ComboBox>("ScenePointer").SelectedIndex=2;
                    studio.Get<TextBox>("SceneName").Text="墨团追羽毛";
                    studio.TestFrame();
                    if(render)Capture(studio,"scene-editor");
                    Click(studio.Get<Button>("SaveScene"));
                    var local=LocalScenes.All().Single();
                    Checks.Require(!studio.AtHome && local.ScenePointer=="wand" && local.Cat3D,"save 3D chase and keep its detail open");
                    studio.Apply();
                    var saved=Packs.LoadOptions();
                    Checks.Require(saved.Scene=="laser" && saved.SceneName=="墨团追羽毛" && saved.ScenePointer=="wand" && saved.Cat3D,"apply custom chase");
                    using(var reopened=new Studio(pets,new Pet[0],saved,(p,o)=>{},()=>{})) {
                        Checks.Require(reopened.AtHome && reopened.Is3D && reopened.Get<WrapPanel>("Cards").Children.Count==4,
                            "restore 3D cards and personal scene");
                        Click(reopened.Get<Button>("Mine"));
                        Checks.Require(reopened.Get<WrapPanel>("Cards").Children.Count==1,"3D personal filter");
                        Card(reopened,0);
                        Checks.Require(reopened.Get<TextBlock>("PetName").Text=="墨团追羽毛","open personal scene");
                    }
                    studio.OpenWorkspace(false);
                    Checks.Require(cards.Children.Count==6,"3D scenes absent from 2D library");
                    Click(studio.Get<Button>("Mine"));
                    Checks.Require(cards.Children.Count==0,"3D scenes absent from 2D personal filter");
                    Click(studio.Get<Button>("All"));
                    Card(studio,0);
                    studio.Apply();
                    studio.OpenWorkspace(true);
                    Click(studio.Get<Button>("Mine"));
                    Card(studio,0);
                    studio.RemovePersonal();
                    Checks.Require(studio.AtHome && cards.Children.Count==3 && LocalScenes.All().Length==0,"scene removal");
                    studio.OpenWorkspace(false);
                    Card(studio,0);
                    for(int i=0;i<9;i++){Click((Button)actions.Children[i]);studio.TestFrame();}
                    Click((Button)actions.Children[0]);
                    var economy=studio.Get<CheckBox>("Economy");
                    Checks.Require(economy.IsChecked==true,"economy default");
                    economy.IsChecked=false;
                    economy.RaiseEvent(new RoutedEventArgs(CheckBox.ClickEvent));
                    Click(studio.Get<Button>("SkinTab"));
                    ((ComboBox)((DockPanel)studio.Get<StackPanel>("Parts").Children[0]).Children[1]).SelectedIndex=1;
                    Checks.Require(!studio.Is3D && studio.Get<Button>("RigTab").Visibility==Visibility.Collapsed &&
                        actions.Children.Count==9 && ((Button)actions.Children[5]).Content.ToString()==Clips.Titles[5],
                        "editing the cat into a non-cat restores regular 2D actions");
                    if(render){studio.TestFrame(); Capture(studio,"editor");}
                    studio.Apply();
                    Checks.Require(!Packs.LoadOptions().Economy && !Packs.LoadOptions().Cat3D,"save 2.5D edited skin");
                    Checks.Require(active=="墨团 2" && Packs.Custom()[0].Ears=="round","save edited pet");
                    studio.Open(Path.Combine(kit,"蓝羽.zip"));
                    Checks.Require(actions.Columns==4 && actions.Rows==2 && chase.Visibility==Visibility.Collapsed,"frame packs keep their eight slots");
                    for(int i=0;i<8;i++)
                    {
                        Click((Button)actions.Children[i]);
                        studio.TestFrame();
                        var transport=(StackPanel)studio.Get<StackPanel>("Details").Children[8];
                        Click((Button)transport.Children[2]);
                        studio.TestFrame();
                        Checks.Require(((Button)transport.Children[1]).Content.ToString()=="继续","step frame");
                        if(i==4 && render) Capture(studio,"bird");
                        Click((Button)transport.Children[0]); Click((Button)transport.Children[1]);
                    }
                    studio.Apply();
                    Checks.Require(active=="蓝羽 2" && Packs.LoadOptions().Selected==active,"import new bird");
                    Home(studio);
                    Click(studio.Get<Button>("All"));
                    Card(studio,0);
                    studio.Apply();
                    Checks.Require(active=="墨团" && Packs.Custom().Length==2 && Packs.LoadOptions().Scene=="","switch back");
                    Home(studio);
                    Click(studio.Get<Button>("Mine"));
                    Checks.Require(cards.Children.Count==2,"local filter");
                    Card(studio,0); studio.RemovePersonal();
                    Checks.Require(studio.AtHome && Packs.Custom().Length==1 && cards.Children.Count==7,"remove local, keep six built-ins");
                    studio.Open(Path.GetFullPath("examples/cat-walk.zip"));
                    for(int i=0;i<8;i++){Click((Button)actions.Children[i]);studio.TestFrame();}
                    Click(studio.Get<Button>("Keep"));
                    Checks.Require(!studio.AtHome && Packs.Custom().Length==2 &&
                        active=="墨团" && Packs.LoadOptions().Selected=="墨团","save locally without applying");
                    studio.Apply();
                    Checks.Require(active==Packs.LoadOptions().Selected && active!="墨团","apply saved cat");
                    Home(studio);
                    Click(studio.Get<Button>("Mine"));
                    Checks.Require(cards.Children.Count==2,"saved assets show up on returning to personal library");
                    studio.OpenWorkspace(true);
                    Checks.Require(cards.Children.Count==3,"2D imports absent from 3D library");
                    Console.WriteLine("PASS shared Rust preview, project navigation, 2D and 3D libraries, search, scenes and personal filters");
                }
                Console.WriteLine("PASS WPF controls, all 8 actions, kit, import, clone, apply and persist");
            }
            finally
            {
                Environment.SetEnvironmentVariable("MOUSEFEAT_DATA",env);
                Directory.Delete(tmp,true);
            }
        }
    }
}
