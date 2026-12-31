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
        static void HubPage(Studio studio,string expected)
        {
            Checks.Require(studio.AtHome && !studio.InSettings,"expected top level page "+expected);
            foreach(string name in new[]{"StartPage","Home","CreatePage","LearnPage"})
                Checks.Require(studio.Get<Grid>(name).Visibility==(name==expected?Visibility.Visible:Visibility.Collapsed),
                    expected+" is the only top level page, check "+name);
            Checks.Require(studio.Get<Grid>("Subpage").Visibility==Visibility.Collapsed &&
                studio.Get<Grid>("CasePage").Visibility==Visibility.Collapsed,"no editor or settings on "+expected);
        }
        static void OpenLibrary(Studio studio)
        {
            HubPage(studio,"StartPage");
            Click(studio.Get<Button>("LibraryPageNav"));
            HubPage(studio,"Home");
        }
        // Walking through the UI matters here. Raising a click directly on a
        // collapsed template button can otherwise pass even if it is unreachable.
        static void Hub(Studio studio,bool render)
        {
            Action<string> tap=name=>{
                var control=studio.Get<Button>(name);
                Checks.Require(control!=null && control.IsEnabled,"missing hub command "+name);
                for(FrameworkElement item=control;item!=null && !(item is Window);item=item.Parent as FrameworkElement)
                    Checks.Require(item.Visibility==Visibility.Visible,name+" hidden by "+item.Name);
                Click(control);
            };
            var cards=studio.Get<WrapPanel>("Cards");
            HubPage(studio,"StartPage");
            Checks.Require(!studio.Is3D && cards.Children.Count==0,"no gallery thumbnails on startup");
            tap("StartCreate");HubPage(studio,"CreatePage");
            var cells=studio.Get<System.Windows.Controls.Primitives.UniformGrid>("StudyFrames");
            Click((Button)cells.Children[cells.Children.Count-1]);
            tap("CreateMotion");studio.TestFrame();
            var counter=studio.Get<TextBlock>("DemoLabel").Text.Split('/');
            Checks.Require(counter.Length==2 && counter[0].Trim()==counter[1].Trim(),"last sampled frame opens paused on the final PNG");
            tap("PetsTab");HubPage(studio,"CreatePage");
            tap("ExampleCard");
            Checks.Require(!studio.AtHome && studio.Get<TextBlock>("CoverageLabel").Text.Contains("15 / 15"),
                "open 2D example from creation page");
            tap("PetsTab");HubPage(studio,"CreatePage");
            studio.OpenWorkspace(true);
            HubPage(studio,"StartPage");
            Checks.Require(studio.Is3D && cards.Children.Count==0,"3D landing without opening the shelf");
            tap("ManageDesktop");
            Checks.Require(!studio.Is3D && studio.DraftName=="墨团","open running 2D pet from the 3D hub");
            tap("PetsTab");HubPage(studio,"StartPage");
            tap("SwitchStudio");
            tap("StartPlay");studio.TestFrame();
            Checks.Require(!studio.AtHome && studio.Is3D && studio.Get<TextBlock>("PetName").Text=="黑炭" &&
                studio.DraftOptions.Scene=="" && studio.DraftOptions.FullCat,"start playing the editable full cat directly");
            tap("PetsTab");HubPage(studio,"StartPage");
            tap("StartAI");
            Checks.Require(!studio.AtHome && studio.Is3D && studio.DesignView!=null &&
                studio.Get<TextBlock>("PetName").Text=="黑炭","AI shortcut opens the full cat draft");
            tap("PetsTab");HubPage(studio,"StartPage");
            tap("CreateNav");HubPage(studio,"CreatePage");
            if(render)Capture(studio,"studio-create");
            var shots=studio.Get<System.Windows.Controls.Primitives.UniformGrid>("StudyFrames");
            var pose=studio.Get<Image>("StudyCat").Source;
            Click((Button)shots.Children[2]);
            Checks.Require(shots.Children.Count==4 && pose!=studio.Get<Image>("StudyCat").Source,"preview an authored key pose");
            tap("CreateMotion");studio.TestFrame();
            Checks.Require(studio.Rig!=null && studio.Rig.SelectedSlot=="click" && studio.Rig.SelectedFrame==2,"carry chosen pose into the editor");
            tap("PetsTab");HubPage(studio,"CreatePage");
            tap("CreateSkin");Checks.Require(studio.Get<StackPanel>("Skin").Visibility==Visibility.Visible,"coat tool shortcut");
            tap("PetsTab");HubPage(studio,"CreatePage");
            tap("ExampleCard");
            Checks.Require(!studio.AtHome && studio.DraftOptions.Cat3D,"open 3D example from creation page");
            tap("PetsTab");HubPage(studio,"CreatePage");
            tap("LearnNav");HubPage(studio,"LearnPage");
            if(render)Capture(studio,"studio-learn");
            Checks.Require(shots.Children.Count==0,"discard study frames outside the creation page");
            tap("Lesson1");tap("LessonGo");
            Checks.Require(studio.Rig!=null,"open exercise from learning topic");
            tap("PetsTab");HubPage(studio,"LearnPage");
            tap("Lesson2");tap("LessonGo");
            Checks.Require(studio.DesignView!=null,"open AI from learning topic");
            tap("PetsTab");HubPage(studio,"LearnPage");
            tap("Lesson3");tap("LessonGo");
            Checks.Require(studio.Get<Grid>("ModelGuide").Visibility==Visibility.Visible,"Blender guide from topics");
            tap("PetsTab");HubPage(studio,"LearnPage");
            tap("Lesson4");tap("LessonGo");tap("PetsTab");HubPage(studio,"LearnPage");
            tap("Lesson0");
            tap("Interactions");
            Checks.Require(studio.InSettings && !studio.AtHome,"settings from the learning page");
            tap("PetsTab");HubPage(studio,"LearnPage");
            tap("HomeNav");HubPage(studio,"StartPage");
            tap("BrowsePets");HubPage(studio,"Home");
            Checks.Require(cards.Children.Count==3,"browse shortcut loads the three 3D entries");
            var info=(DockPanel)((Grid)((Button)cards.Children[0]).Content).Children[1];
            Click(info.Children.OfType<Button>().Single(x=>System.Windows.Automation.AutomationProperties.GetAutomationId(x)=="PreviewPet"));
            Checks.Require(!studio.AtHome && studio.Get<StackPanel>("Follow").Visibility==Visibility.Visible,"preview opens the usage page");
            Click(studio.Player("click"));
            Checks.Require((string)studio.Get<Button>("ToggleInput").Content=="开启互动","solo playback exposes interactive action");
            tap("ToggleInput");
            Checks.Require((string)studio.Get<Button>("ToggleInput").Content=="关闭互动","return to interactive preview");
            tap("PetsTab");
            studio.Get<TextBox>("Search").Text="追";
            tap("CreateNav");tap("LibraryPageNav");
            Checks.Require(cards.Children.Count==1 && studio.Get<TextBox>("Search").Text=="追","library keeps query");
            tap("ClearSearch");
            var library=studio.Get<Grid>("Home");
            foreach(string control in new[]{"All","Mine","BuiltIn","TagFilter","Search","ImportButton"})
                Checks.Require(library.IsAncestorOf(studio.Get<FrameworkElement>(control)),"keep "+control+" in the library");
            foreach(string control in new[]{"ExampleCard","Kit","Guide"})
                Checks.Require(!library.IsAncestorOf(studio.Get<Button>(control)),"separate library and creation "+control);
            studio.OpenWorkspace(false);
            HubPage(studio,"StartPage");
            Console.WriteLine("PASS 2D and 3D hub, lazy shelf, creator, learning, direct scene, AI and return paths");
        }
        static void Card(Studio studio,int index)
        {
            HubPage(studio,"Home");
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
            OpenLibrary(studio);
            var cards=studio.Get<WrapPanel>("Cards");
            var empty=studio.Get<StackPanel>("Empty");
            var search=studio.Get<TextBox>("Search");
            Checks.Require(studio.AtHome && !studio.Is3D && cards.Children.Count==5 &&
                studio.Get<Grid>("Subpage").Visibility==Visibility.Collapsed,"2D gallery without an editor");
            if(render)Capture(studio,"library-2d");
            CheckShelfLayout(studio);
            Click(studio.Get<Button>("Mine"));
            Checks.Require(cards.Children.Count==0 && empty.Visibility==Visibility.Visible,"empty personal library");
            if(render)Capture(studio,"library-empty");
            Click(studio.Get<Button>("EmptyAll"));
            Checks.Require(cards.Children.Count==5 && empty.Visibility==Visibility.Collapsed,"recover from an empty library");
            search.Text="鱼群";
            Checks.Require(cards.Children.Count==1 && studio.Get<Button>("ClearSearch").Visibility==Visibility.Visible,"filter 2D scene by name");
            search.Text="no-such-pet-947";
            Checks.Require(cards.Children.Count==0 && empty.Visibility==Visibility.Visible,"empty search");
            Click(studio.Get<Button>("ClearSearch"));
            Checks.Require(search.Text=="" && cards.Children.Count==5,"clear search");
            Click(studio.Get<Button>("SwitchStudio"));
            HubPage(studio,"Home");
            Checks.Require(studio.AtHome && studio.Is3D && cards.Children.Count==3,"3D starts with its own three cards");
            CheckShelfLayout(studio);
            Checks.Require(studio.Get<Image>("Preview").Source==null,"no preview surface on the shelf");
            Click(studio.Get<Button>("CreateNav"));
            HubPage(studio,"CreatePage");
            Click(studio.Get<Button>("Guide"));
            Checks.Require(studio.Get<Grid>("ModelGuide").Visibility==Visibility.Visible &&
                studio.Get<Image>("GuideArt").Source!=null,"3D guide has its own model example");
            if(render)Capture(studio,"blender-guide");
            Click(studio.Get<Button>("PetsTab"));
            HubPage(studio,"CreatePage");
            Click(studio.Get<Button>("LibraryPageNav"));
            HubPage(studio,"Home");
            search.Text="麦芽";
            Checks.Require(cards.Children.Count==1,"find 3D model");
            Click(studio.Get<Button>("SwitchStudio"));
            HubPage(studio,"Home");
            Checks.Require(!studio.Is3D && search.Text=="" && cards.Children.Count==5,"switching studios resets the search");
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
            shell.Measure(new Size(shell.Width,shell.Height));
            shell.Arrange(new Rect(0,0,shell.Width,shell.Height));
            shell.UpdateLayout();
            var cards=studio.Get<WrapPanel>("Cards").Children;
            Checks.Require(cards.Cast<Button>().All(b=>b.ActualHeight>0 && Math.Abs(b.ActualHeight-((Button)cards[0]).ActualHeight)<1),
                "uniform library card heights");
            var shelf=studio.Get<ScrollViewer>("Shelf");
            Point first=cards[0].TranslatePoint(new Point(),shelf);
            Point third=cards[2].TranslatePoint(new Point(),shelf);
            var last=(Button)cards[cards.Count-1];
            Point bottom=last.TranslatePoint(new Point(last.ActualWidth,last.ActualHeight),shelf);
            Checks.Require(third.X>first.X && Math.Abs(first.Y-third.Y)<1 &&
                bottom.X<=shelf.ActualWidth+1 && bottom.Y<=shelf.ActualHeight+1,
                "all built-ins fit on the first screen in three columns");
        }
        static void QuietZoneControls(Studio studio,bool render)
        {
            var radius=studio.Get<Slider>("QuietRadiusSlider");
            var value=studio.Get<TextBlock>("QuietRadiusValue");
            var show=studio.Get<CheckBox>("ShowQuietZone");
            var controls=studio.Get<StackPanel>("Sliders").Children.OfType<Slider>().ToArray();
            Func<string,Slider> slider=name=>controls.Single(s=>System.Windows.Automation.AutomationProperties.GetName(s)==name);
            var size=slider("桌宠大小");
            var distance=slider("额外间距");
            double initial=studio.QuietGuideRadius;
            Checks.Require(radius.Minimum==4 && radius.Maximum==48 && radius.Value==18 && initial>0 &&
                show.IsChecked==true && studio.ShowingQuietZone && value.Text=="18 px","quiet radius starts at the installed default");
            radius.Value=48;
            studio.TestFrame();
            Checks.Require(studio.DraftOptions.QuietRadius==48 && value.Text.Contains("生效") &&
                Stage.EffectiveQuietRadius(studio.DraftOptions,0)==25 && studio.QuietGuideRadius>initial,
                "show capped radius without replacing the request");
            distance.Value=80;
            Checks.Require(value.Text=="48 px","increasing the gap restores the requested radius");
            size.Value=60;
            studio.TestFrame();
            Checks.Require(studio.QuietGuideRadius+8*1.625/Math.Sqrt(.60)<140,
                "the full outer ring fits even at minimum pet size and maximum radius");
            size.Value=100;
            Click(studio.Get<Button>("PauseDemo"));
            studio.TestFrame();
            double wide=studio.QuietGuideRadius;
            radius.Value=4;
            studio.TestFrame();
            Checks.Require(studio.QuietGuideRadius>0 && studio.QuietGuideRadius<wide,
                "paused previews redraw the guide while the radius slider moves");
            radius.Value=48;
            Click(studio.Get<Button>("PauseDemo"));
            size.Value=150;
            Checks.Require(value.Text.Contains("50 px"),"pet size updates the effective radius");
            show.IsChecked=false;
            studio.TestFrame();
            Checks.Require(!studio.ShowingQuietZone && studio.QuietGuideRadius==0 &&
                studio.DraftOptions.QuietRadius==48 && Packs.LoadOptions().QuietRadius==18,
                "hiding the preview does not change the draft radius or apply the draft");
            show.IsChecked=true;
            Click(studio.Get<Button>("SkinTab"));
            studio.TestFrame();
            Checks.Require(!studio.ShowingQuietZone && studio.QuietGuideRadius==0,"guide stays out of unrelated tools");
            Click(studio.Get<Button>("FollowTab"));
            Click(studio.Get<Button>("Reset"));
            Checks.Require(radius.Value==18 && value.Text=="18 px" && distance.Value==15 && size.Value==100,
                "reset restores radius, gap and size");
            studio.TestFrame();
            Checks.Require(studio.ShowingQuietZone && Math.Abs(studio.QuietGuideRadius-initial)<.01,
                "returning to the follow panel restores its preview guide");
            if(render)Capture(studio,"quiet-zone");
            Console.WriteLine("PASS quiet radius controls, gap cap, size adjustment, preview and reset");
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
        internal static void Capture(Studio studio,string name)
        {
            var window=studio.Window;
            var view=(Viewbox)window.Content;
            var panel=(Grid)view.Child;
            int w=(int)panel.Width,h=(int)panel.Height;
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
        static void Companion(Studio studio,Pet cat,bool render)
        {
            Checks.Require(studio.Get<Button>("CompanionTab").Visibility==Visibility.Visible,"3D cat interaction entry");
            var book=BehaviorBook.Defaults();
            int saves=0;
            using(var hub=new Studio.CompanionWorkspace(studio.Window,cat,Packs.FullCatDefaults(),book,
                b=>{b.Validate();saves++;},"wand")){
                var w=hub.Page;
                var view=(FrameworkElement)w.Content;
                ((Panel)view).Background=w.Background;
                Action<string> click=name=>Click((Button)w.FindName(name));
                click("Interact");click("Train");
                foreach(string page in new[]{"Train","Prop","Clip","Rule"}){
                    click(page+"Tab");
                    Checks.Require(((StackPanel)w.FindName(page+"Shelf")).Visibility==Visibility.Visible,"show "+page);
                    int width=page=="Prop"?850:1080, height=page=="Prop"?525:696;
                    view.Measure(new Size(width,height));
                    view.Arrange(new Rect(0,0,width,height));
                    view.UpdateLayout();
                    if(render){
                        var target=new RenderTargetBitmap(width,height,96,96,PixelFormats.Pbgra32);
                        target.Render(view);
                        var png=new PngBitmapEncoder();
                        png.Frames.Add(BitmapFrame.Create(target));
                        using(var file=File.Create("build/workshop-"+page+".png"))png.Save(file);
                    }
                }
                int count=book.Rules[0].B.Count;
                click("ClipTab");
                var rows=(StackPanel)w.FindName("Clips");
                Checks.Require(rows.Children.Count==ActionIndex.Slots.Length+BehaviorBook.Gestures.Length,"all static clips");
                foreach(Button clip in rows.Children)Click(clip);
                Checks.Require(hub.SelectedClip=="spin" && !((Button)w.FindName("Joint")).IsEnabled,
                    "procedural clips have no editable rig track");
                click("RuleTab");
                click("BranchB");click("AddWait");click("PlayBranch");
                ((Slider)w.FindName("Chance")).Value=71;
                Checks.Require(book.Mode=="train" && book.Rules[0].B.Count==count+1 && book.Rules[0].Chance==71 && saves==0,
                    "trial must not mutate the resident configuration");
                click("ApplyBook");
                Checks.Require(saves==1,"one explicit apply");
                click("TrainTab");click("HideDemo");click("Stop");
                w.Close();
            }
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
                // Exercise the regular startup path before installing any legacy fixtures.
                using(var first=new Studio(pets,new Pet[0],Packs.LoadOptions(),(p,o)=>{},()=>{})){
                    Checks.Require(first.Is3D,"a clean installation opens the 3D workshop");
                    if(render)Capture(first,"studio-home");
                    OpenLibrary(first);
                    if(render)Capture(first,"studio-library");
                    Card(first,0);
                    Checks.Require(first.Is3D && first.DraftName=="黑炭" &&
                        first.Get<TextBlock>("PetType").Text=="完整版","first card is the ordinary full 3D cat");
                    QuietZoneControls(first,render);
                    Companion(first,Packs.FullCatPet(),render);
                    Console.WriteLine("PASS clean install, 3D workshop and first library card");
                }
                LibraryIndexChecks.Run();
                PreviewTrace(pets[0]);
                CompareCatViews(pets[0]);
                Checks.Require(pets.Length==4 && pets[3].Name=="蓝羽","built-ins");
                var folder=Import.Load(Path.GetFullPath("examples/蓝羽"));
                folder.Name="测试鸟";
                Checks.Require(Clips.Check(Import.RenamedZip(folder))=="测试鸟","renamed pack");
                string kit=Import.ExportKit(tmp);
                foreach(string guide in new[]{"STUDIO.md","AI.md","studio-home.png","studio-create.png","studio-learn.png",
                    "studio-library.png","studio-actions.png","quiet-zone.png","studio-frame.png","rig-edit.png"})
                    Checks.Require(File.Exists(Path.Combine(kit,"docs",guide)),"missing editor guide "+guide);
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
                    OpenLibrary(trial);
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
                    Card(trial,1);
                    Click(trial.Get<Button>("RuleTab"));
                    Checks.Require(trial.DraftName=="墨团" && trial.Get<TextBlock>("PetType").Text=="简化版" &&
                        trial.Get<TextBlock>("FollowHint").Text.Contains("动作更少") &&
                        !trial.Get<Button>("TestBoost").IsEnabled && !trial.Get<Button>("TestPortal").IsEnabled &&
                        trial.DraftOptions.CatRig=="" && ActivityPolicy.Weights(trial.DraftOptions).Count(x=>x>0)==4,
                        "the simplified cat starts independently from the full cat");
                    Click(trial.Get<Button>("FullRules"));Click(trial.Get<Button>("Reset"));
                    Checks.Require(trial.DraftOptions.BoostPercent==0 && trial.DraftOptions.PortalClicks==0,
                        "reset on the simple cat returns to the reduced preset");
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
                    var actions=studio.Get<StackPanel>("Actions");
                    Hub(studio,render);
                    Checks.Require(active==null,"exploring the homepage must not change the active pet");
                    Library(studio,render);
                    Card(studio,0);
                    var shell=studio.Get<Grid>("Shell");
                    shell.Measure(new Size(shell.Width,shell.Height));shell.Arrange(new Rect(0,0,shell.Width,shell.Height));shell.UpdateLayout();
                    var idleRow=studio.MotionRow("idle");
                    var walk=studio.MotionRow(Clips.States[1]);
                    var origin=idleRow.TranslatePoint(new Point(),shell);
                    var next=walk.TranslatePoint(new Point(),shell);
                    var canvas=studio.Get<Border>("Backdrop").TranslatePoint(new Point(),shell);
                    Checks.Require(actions.Orientation==Orientation.Vertical && origin.X+idleRow.ActualWidth<canvas.X &&
                        Math.Abs(next.X-origin.X)<1 && next.Y>=origin.Y+idleRow.ActualHeight,"vertical action list left of the stage");
                    Checks.Require(
                        studio.Get<Button>("RigTab").Visibility==Visibility.Collapsed &&
                        studio.Get<Button>("SkinTab").Visibility==Visibility.Visible,"2D controls follow the selected pet");
                    if(render)Capture(studio,"studio");
                    SettingsFromCase(studio,render);
                    Home(studio);
                    studio.OpenWorkspace(true);
                    OpenLibrary(studio);
                    Card(studio,0);
                    Checks.Require(studio.Is3D && !Packs.LoadOptions().Cat3D,"preview leaves desktop unchanged");
                    if(render)Capture(studio,"studio-3d");
                    for(int i=1;i<9;i++){
                        Click(studio.Player(i==6?"turnRight":Clips.States[i>6?i-1:i]));
                        studio.TestFrame();
                        if(i==5 || i==6)Checks.Require(studio.Get<TextBlock>("Tip").Text.Contains(i==5?"向左追尾":"向右追尾"),"directional wheel preview");
                        if(render && i==2)Capture(studio,"studio-3d-run");
                    }
                    var chase=studio.Player("chase");
                    Click(chase);
                    studio.TestFrame();
                    Checks.Require(((TextBlock)studio.MotionRow("chase").Content).Text=="追赶" && chase.Visibility==Visibility.Visible &&
                        studio.Get<TextBlock>("Tip").Text.Contains("变向"),"chase scenario selectable");
                    ChaseTrace(studio,pets[0],render);
                    studio.Apply();
                    Checks.Require(!studio.AtHome && Packs.LoadOptions().Cat3D,"apply 3D cat and remain in detail");
                    using(var reopened=new Studio(pets,new Pet[0],Packs.LoadOptions(),(p,o)=>{},()=>{})){
                        Checks.Require(reopened.AtHome && reopened.Is3D,"restore active 3D library");
                        OpenLibrary(reopened);
                        Card(reopened,0);
                        Checks.Require(reopened.Get<TextBlock>("PageTitle").Text=="黑炭","open restored 3D cat");
                    }
                    studio.OpenWorkspace(false);
                    OpenLibrary(studio);
                    Card(studio,1);
                    Checks.Require(!studio.Is3D && studio.Get<TextBlock>("PetName").Text=="枫糖" &&
                        Packs.LoadOptions().Cat3D,"2D browsing leaves 3D resident alone");
                    Checks.Require(studio.ShowingQuietZone && studio.QuietGuideRadius>0,"2D follow guide");
                    Home(studio);
                    Card(studio,0);
                    studio.Apply();
                    Checks.Require(!Packs.LoadOptions().Cat3D,"switch back to 2D");
                    {
                        const int index=4;
                        const string scene="fish";
                        Home(studio);
                        Card(studio,index);
                        Checks.Require(studio.Get<TextBlock>("PetName").Text=="鱼群追饵" &&
                            actions.Visibility==Visibility.Visible,"chase card preview");
                        Checks.Require(studio.Get<Button>("TemplateTab").Visibility==Visibility.Collapsed &&
                            studio.Get<Button>("RuleTab").Visibility==Visibility.Collapsed,
                            "scene navigation shows only applicable tools");
                        for(int n=0;n<8;n++)studio.TestFrame();
                        Checks.Require(studio.ShowingQuietZone && studio.QuietGuideRadius>0,"fish follow guide");
                        if(render) Capture(studio,"studio-"+scene);
                        Click(studio.Get<Button>("Replay"));
                        studio.Apply();
                        Checks.Require(Packs.LoadOptions().Scene==scene && Packs.LoadOptions().Selected=="墨团","persist scene");
                        using(var reopened=new Studio(pets,new Pet[0],Packs.LoadOptions(),(p,o)=>{},()=>{})) {
                            Checks.Require(reopened.AtHome && !reopened.Is3D,"restore 2D scene library");
                            OpenLibrary(reopened);
                            Card(reopened,index);
                            Checks.Require(reopened.Get<TextBlock>("PetName").Text==studio.Get<TextBlock>("PetName").Text,"restore scene");
                        }
                    }
                }
                // A 3D laser that the user named before upgrading is still editable.
                LocalScenes.Save(new Options{Scene="laser",SceneName="墨团追羽毛",ScenePointer="laser",Cat3D=true});
                using(var studio=new Studio(pets,new Pet[0],Packs.LoadOptions(),(p,o)=>active=p.Name,()=>{},true)){
                    var cards=studio.Get<WrapPanel>("Cards");
                    OpenLibrary(studio);
                    Card(studio,3);
                    if(render) Capture(studio,"studio-3d-laser");
                    Click(studio.Get<Button>("SkinTab"));
                    studio.Get<ComboBox>("ScenePointer").SelectedIndex=2;
                    studio.TestFrame();
                    if(render)Capture(studio,"scene-editor");
                    Click(studio.Get<Button>("SaveCurrentScene"));
                    Checks.Require(!studio.AtHome && studio.DraftOptions.ScenePointer=="wand" && studio.DraftOptions.Cat3D,
                        "save a legacy 3D chase and keep its detail open");
                    studio.Apply();
                    var saved=Packs.LoadOptions();
                    Checks.Require(saved.Scene=="laser" && saved.SceneName=="墨团追羽毛" && saved.ScenePointer=="wand" && saved.Cat3D,"apply custom chase");
                    using(var reopened=new Studio(pets,new Pet[0],saved,(p,o)=>{},()=>{})) {
                        OpenLibrary(reopened);
                        Checks.Require(reopened.AtHome && reopened.Is3D && reopened.Get<WrapPanel>("Cards").Children.Count==4,
                            "restore 3D cards and personal scene");
                        Click(reopened.Get<Button>("Mine"));
                        Checks.Require(reopened.Get<WrapPanel>("Cards").Children.Count==1,"3D personal filter");
                        Card(reopened,0);
                        Checks.Require(reopened.Get<TextBlock>("PetName").Text=="墨团追羽毛","open personal scene");
                    }
                    studio.OpenWorkspace(false);
                    OpenLibrary(studio);
                    Checks.Require(cards.Children.Count==5,"3D scenes absent from 2D library");
                    Click(studio.Get<Button>("Mine"));
                    Checks.Require(cards.Children.Count==0,"3D scenes absent from 2D personal filter");
                    Click(studio.Get<Button>("All"));
                    Card(studio,0);
                    studio.Apply();
                    studio.OpenWorkspace(true);
                    OpenLibrary(studio);
                    Click(studio.Get<Button>("Mine"));
                    Card(studio,0);
                    studio.RemovePersonal();
                    Checks.Require(studio.AtHome && cards.Children.Count==3 && LocalScenes.All().Length==0,"scene removal");
                    studio.OpenWorkspace(false);
                    OpenLibrary(studio);
                    Card(studio,0);
                    for(int i=0;i<9;i++){Click(studio.Player(i==6?"turnRight":Clips.States[i>6?i-1:i]));studio.TestFrame();}
                    Click(studio.Player("idle"));
                    var economy=studio.Get<CheckBox>("Economy");
                    Checks.Require(economy.IsChecked==true,"economy default");
                    economy.IsChecked=false;
                    economy.RaiseEvent(new RoutedEventArgs(CheckBox.ClickEvent));
                    Click(studio.Get<Button>("SkinTab"));
                    ((ComboBox)((DockPanel)studio.Get<StackPanel>("Parts").Children[0]).Children[1]).SelectedIndex=1;
                    Checks.Require(!studio.Is3D && studio.Get<Button>("RigTab").Visibility==Visibility.Collapsed &&
                        ((TextBlock)studio.MotionRow("roll").Content).Text==Clips.Titles[5],
                        "editing the cat into a non-cat restores regular 2D actions");
                    if(render){studio.TestFrame(); Capture(studio,"editor");}
                    studio.Apply();
                    Checks.Require(!Packs.LoadOptions().Economy && !Packs.LoadOptions().Cat3D,"save 2.5D edited skin");
                    Checks.Require(active=="墨团 2" && Packs.Custom()[0].Ears=="round","save edited pet");
                    studio.Open(Path.Combine(kit,"蓝羽.zip"));
                    Checks.Require(Clips.States.All(x=>studio.MotionRow(x)!=null),"frame packs keep their eight slots");
                    for(int i=0;i<8;i++)
                    {
                        Click(studio.Player(Clips.States[i]));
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
                    Checks.Require(studio.AtHome && Packs.Custom().Length==1 && cards.Children.Count==6,"remove local, keep five built-ins");
                    studio.Open(Path.GetFullPath("examples/cat-walk.zip"));
                    for(int i=0;i<8;i++){Click(studio.Player(Clips.States[i]));studio.TestFrame();}
                    studio.StoreCopy(studio.DraftName);
                    Checks.Require(!studio.AtHome && Packs.Custom().Length==2 &&
                        active=="墨团" && Packs.LoadOptions().Selected=="墨团","save locally without applying");
                    studio.Apply();
                    Checks.Require(active==Packs.LoadOptions().Selected && active!="墨团","apply saved cat");
                    Home(studio);
                    Click(studio.Get<Button>("Mine"));
                    Checks.Require(cards.Children.Count==2,"saved assets show up on returning to personal library");
                    studio.OpenWorkspace(true);
                    OpenLibrary(studio);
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
