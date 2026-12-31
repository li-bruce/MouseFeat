using System;
using System.IO;
using System.Linq;
using System.Collections.Generic;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Media.Imaging;

namespace MouseFeat
{
    internal static class WorkshopChecks
    {
        static void Press(Button button)
        {
            Checks.Require(button.IsEnabled,"disabled controller "+button.Name);
            button.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        }
        static void Tap(Studio s,string id)
        {
            Press(s.Get<Button>(id)); s.TestFrame();
        }
        static Slider Weight(Studio s,int i)
        {
            return (Slider)((DockPanel)s.Get<StackPanel>("ActivityRows").Children[i]).Children[2];
        }
        static Slider Arrival(Studio s,int i)
        {
            return ((DockPanel)s.Get<StackPanel>("ArrivalRows").Children[i]).Children.OfType<Slider>().Single();
        }
        static void ArrivalControls(Studio s)
        {
            var idle=ActivityPolicy.Weights(s.DraftOptions);
            Tap(s,"ArrivalGroup");
            Checks.Require(s.Get<StackPanel>("ArrivalActivities").Visibility==Visibility.Visible &&
                s.Get<StackPanel>("IdleActivities").Visibility==Visibility.Collapsed &&
                ActivityPolicy.ArrivalWeights(s.DraftOptions).SequenceEqual(new[]{4,2,4}),"cat arrival tab with default distribution");
            var rows=s.Get<StackPanel>("ArrivalRows").Children.Cast<DockPanel>().ToArray();
            Checks.Require(rows.Length==3,"three distinct arrival gestures");
            var titles=new[]{"扑击","快速转圈","探爪"};
            for(int i=0;i<rows.Length;i++){
                Press(rows[i].Children.OfType<Button>().Single());
                s.TestFrame();
                Checks.Require(s.Get<TextBlock>("NowPlaying").Text==titles[i] && Pixels(s).Any(p=>p!=0),
                    "visible arrival preview "+i);
            }
            Tap(s,"DisableArrival");
            Checks.Require(!s.Get<Button>("PreviewRandom").IsEnabled &&
                ActivityPolicy.ArrivalWeights(s.DraftOptions).Sum()==0,"zero arrival pool does not fall back to idle");
            Tap(s,"ResetActivity");
            Checks.Require(ActivityPolicy.Weights(s.DraftOptions).SequenceEqual(idle) &&
                s.DraftOptions.FreeMode==2 && s.DraftOptions.FreeInterval==17,"arrival reset leaves idle policy intact");
            Arrival(s,0).Value=0;Arrival(s,1).Value=8;Arrival(s,2).Value=0;
            Tap(s,"PreviewRandom");
            Checks.Require(s.Get<TextBlock>("NowPlaying").Text=="快速转圈","preview uses arrival weights");
            Tap(s,"IdleGroup");
            Checks.Require(s.Get<Button>("PreviewRandom").IsEnabled && Weight(s,2).Value==7,"independent idle preview");
            Tap(s,"RuleTab");Tap(s,"ArrivalLink");
            Checks.Require(Arrival(s,1).Value==8 && s.Get<TextBlock>("NowPlaying").Text=="快速转圈",
                "chase rules return to the same draft");
        }
        static int[] Pixels(Studio s)
        {
            var b=(WriteableBitmap)s.Get<Image>("Preview").Source;
            int[] buffer=new int[b.PixelWidth*b.PixelHeight];
            b.CopyPixels(buffer,b.PixelWidth*4,0);
            return buffer;
        }
        // With the original seven weights at zero, only v9's trailing argument
        // can produce movement beyond the usual breathing and blink animation.
        static int[] RandomPreview(int weight,int mode)
        {
            var canvas=new WriteableBitmap(420,310,96,96,System.Windows.Media.PixelFormats.Pbgra32,null);
            using(var view=new NativePreview(Packs.BuiltIns()[0],0)){
                foreach(double t in new[]{0.0,0.4,1.48})
                    view.Draw(canvas,new NativePreview.Frame{Size=70,Cat3D=1,Action=15,Time=t,Delta=1.0/60,
                        FreeDelay=2,FreeMode=mode},18,weight);
            }
            var pixels=new int[canvas.PixelWidth*canvas.PixelHeight];
            canvas.CopyPixels(pixels,canvas.PixelWidth*4,0);
            return pixels;
        }
        static void CheckClips(Studio s)
        {
            var buttons=Clips.AllStates.Select(id=>s.MotionRow(id)).ToArray();
            Checks.Require(buttons.Length==15,"15 authoring controls");
            foreach(var b in buttons){
                Press(b);
                s.TestFrame();
                Checks.Require(Pixels(s).Count(p=>p!=0)>120,"empty preview "+b.Content);
            }
            foreach(string key in new[]{"TestSequence","TestRandom","TestRun","TestPointer","RestartDemo"})Tap(s,key);
            s.Get<ComboBox>("DemoSpeed").SelectedIndex=0;
            Tap(s,"PauseDemo");
            var still=Pixels(s);
            s.TestFrame();
            Checks.Require(Pixels(s).SequenceEqual(still),"transport should pause a chase");
            Tap(s,"PauseDemo");
        }
        // Treat the creator guide as a contract. Fail the build if it drifts
        // from the shipped PNG timings or the 3D keyframe counts.
        static void CheckGuide(string kit)
        {
            var manifest=new JavaScriptSerializer().DeserializeObject(
                File.ReadAllText(Path.Combine(kit,"templates/model-spec.json"))) as IDictionary<string,object>;
            var list=(object[])manifest["sequences"];
            var feline=(IDictionary<string,object>)manifest["proceduralCat"];
            var arrival=(IDictionary<string,object>)feline["arrival"];
            var choices=((object[])arrival["choices"]).Cast<IDictionary<string,object>>().ToArray();
            Checks.Require(choices.Select(x=>(string)x["id"]).SequenceEqual(ActivityPolicy.ArrivalKeys) &&
                choices.Select(x=>(int)x["weight"]).SequenceEqual(ActivityPolicy.ArrivalWeights(new Options())),
                "the three arrival choices and their defaults match the creator template");
            var catalog=ActionIndex.Parse(File.ReadAllText(Path.Combine(kit,"templates/action-book.json")));
            var standard=ActionIndex.Defaults(Packs.BuiltIns()[0],true);
            Checks.Require(catalog.Actions.Count==standard.Actions.Count &&
                standard.Actions.All(a=>catalog.Actions.Any(b=>a.Id==b.Id && a.Group==b.Group)),
                "action book example and studio classify every track consistently");
            var rig=RigEditor.FrameCounts(File.ReadAllText(Path.Combine(kit,"examples/ink-cat.rig.json")));
            var frames=Import.Load(Path.Combine(kit,"examples/ink-cat-2d.zip"));
            using(var player=new Artwork(frames)){
                Checks.Require(list.Length==Clips.AllStates.Length,"template clip count");
                for(int i=0;i<list.Length;i++){
                    var item=(IDictionary<string,object>)list[i];
                    Checks.Require((string)item["id"]==Clips.AllStates[i] &&
                        (string)item["group"]==ActionIndex.Initial[i] &&
                        (int)item["frames"]==player.Player.Frames(i) &&
                        (int)item["fps"]==player.Player.Rate(i) && (int)item["keys"]==rig[i],
                        "template mismatch "+Clips.AllStates[i]);
                }
            }
        }

        internal static void Run(string kit,Pet[] pets,Action<Studio,string> capture)
        {
            string previous=Environment.GetEnvironmentVariable("MOUSEFEAT_DATA");
            string root=Path.Combine(previous,"isolated-workshop");
            Environment.SetEnvironmentVariable("MOUSEFEAT_DATA",root);
            try{
                Checks.Require(System.Runtime.InteropServices.Marshal.SizeOf(typeof(NativePreview.Frame))==152 &&
                    System.Runtime.InteropServices.Marshal.OffsetOf(typeof(NativePreview.Frame),"ArchWeight").ToInt32()==124 &&
                    System.Runtime.InteropServices.Marshal.OffsetOf(typeof(NativePreview.Frame),"ArrivalPounceWeight").ToInt32()==136 &&
                    System.Runtime.InteropServices.Marshal.OffsetOf(typeof(NativePreview.Frame),"ArrivalProbeWeight").ToInt32()==144,
                    "native preview v7 layout");
                var baseline=RandomPreview(0,1);
                Checks.Require(!baseline.SequenceEqual(RandomPreview(10,1)) && baseline.SequenceEqual(RandomPreview(10,2)),
                    "v9 focus weight changes the idle preview only while unpinned");
                CheckGuide(kit);
                double scheduled=0;
                int draws=0;
                for(int tick=1;tick<=144;tick++)
                    if(Stage.Due(tick/144.0,.0062*1.14,ref scheduled)) draws++;
                Checks.Require(draws>=140 && draws<=142,"preserve fractional WPF presentation budget");
                var previousInk=new NativePreview.Ink{Left=8,Top=4,Right=40,Bottom=25};
                var currentInk=new NativePreview.Ink{Left=28,Top=1,Right=92,Bottom=51};
                var emptyInk=new NativePreview.Ink{Left=100,Top=70};
                Checks.Require(currentInk.Union(previousInk)==new Int32Rect(8,1,84,50) &&
                    emptyInk.Union(previousInk)==new Int32Rect(8,4,32,21) && emptyInk.Union(emptyInk).IsEmpty,
                    "preview upload includes old ink after an actor moves or vanishes");
                var flat=Import.ExportKit(root,false);
                var model=Import.ExportKit(root,true);
                foreach(bool three in new[]{false,true}){
                    string folder=three?model:flat;
                    var sample=Import.Load(Path.Combine(folder,three?"examples/cat-3d.pet.json":"examples/cat-2d.pet.json"));
                    var profile=new Options();
                    ProjectProfile.Read(sample,profile);
                    Checks.Require(profile.Cat3D==three && profile.BallWeight==2 && profile.ArchWeight==1 &&
                        profile.LickWeight==3 && profile.FocusWeight==2 && File.Exists(Path.Combine(folder,"docs/FELINE.md")) &&
                        !File.Exists(Path.Combine(folder,three?"examples/cat-2d.pet.json":"examples/cat-3d.pet.json")),
                        "feline examples import into their own workshop with shared poses");
                }
                Checks.Require(File.Exists(Path.Combine(flat,"templates/creator.html")) && !Directory.Exists(Path.Combine(flat,"examples/dog")) &&
                    File.Exists(Path.Combine(flat,"docs/EDITORS.md")) && File.Exists(Path.Combine(model,"docs/EDITORS.md")) &&
                    File.Exists(Path.Combine(model,"templates/action-book.json")) && File.Exists(Path.Combine(flat,"templates/action-book.json")) &&
                    File.Exists(Path.Combine(model,"examples/dog/dog.glb")) && !File.Exists(Path.Combine(model,"templates/creator.html")),"separate export kits");
                foreach(var asset in new[]{"templates/blender/mousefeat_rig.py","examples/ink-cat-2d.zip",
                    "examples/ink-cat-2d-template.zip","examples/ink-cat.rig.json","docs/EDITORS.md"})
                    Checks.Require(File.Exists(Path.Combine(kit,asset)),"missing "+asset);
                using(var s=new Studio(pets,new Pet[0],new Options(),(p,o)=>{},()=>{})){
                    Tap(s,"LibraryPageNav");
                    Press((Button)s.Get<WrapPanel>("Cards").Children[0]);
                    Tap(s,"ActivityTab");
                    capture(s,"activity");
                    var wander=s.Get<CheckBox>("WanderEnabled");
                    var curious=s.Get<CheckBox>("CuriousEnabled");
                    Checks.Require(wander.IsEnabled && curious.IsEnabled && wander.IsChecked==true && curious.IsChecked==true,
                        "exploration starts enabled in automatic mode");
                    curious.IsChecked=false;
                    Tap(s,"ModeFree");s.Get<Slider>("Delay").Value=3;s.Get<Slider>("Interval").Value=17;
                    Checks.Require(!wander.IsEnabled && !curious.IsEnabled,"pinned pets cannot roam");
                    var rows=s.Get<StackPanel>("ActivityRows").Children.Cast<DockPanel>().ToArray();
                    Checks.Require(rows.Length==8 && rows.All(r=>r.Visibility==Visibility.Visible) && Weight(s,7).Value==2,"eight feline actions");
                    var shell=s.Get<Grid>("Shell");
                    shell.Measure(new Size(shell.Width,shell.Height));shell.Arrange(new Rect(0,0,shell.Width,shell.Height));shell.UpdateLayout();
                    var hint=s.Get<TextBlock>("ActivityHint");
                    Checks.Require(hint.TranslatePoint(new Point(0,hint.ActualHeight),s.Get<Button>("PreviewRandom")).Y<=0,
                        "full feline activities fit above playback buttons");
                    for(int i=0;i<rows.Length;i++){
                        Press((Button)rows[i].Children[0]);
                        s.TestFrame();
                        Checks.Require(Pixels(s).Any(p=>p!=0),"visible feline action "+i);
                        Weight(s,i).Value=0;
                    }
                    Checks.Require(!s.Get<Button>("PreviewRandom").IsEnabled,"empty random list");
                    Checks.Require(s.Get<TextBlock>("NowPlaying").Text=="注视指针","focus has its own idle preview");
                    Tap(s,"PreviewSequence");
                    Checks.Require(s.Get<TextBlock>("NowPlaying").Text=="八项连播","sequence works even at zero weight");
                    Weight(s,7).Value=9;
                    Checks.Require(!s.Get<Button>("PreviewRandom").IsEnabled,"pin excludes focus without changing the slider");
                    Tap(s,"ModeAuto");
                    Checks.Require(s.Get<Button>("PreviewRandom").IsEnabled && Weight(s,7).Value==9,"resume enables focus");
                    Tap(s,"ModeFree");
                    Weight(s,2).Value=7;
                    Weight(s,4).Value=6;Weight(s,5).Value=5;Weight(s,6).Value=4;
                    Tap(s,"PreviewRandom");
                    ArrivalControls(s);
                    Tap(s,"ApplyActivity");
                    var settings=Packs.LoadOptions();
                    Checks.Require(settings.FreeMode==2 && settings.WanderEnabled && !settings.CuriousEnabled &&
                        settings.FreeInterval==17 && settings.FreeDelay==3 &&
                        settings.GroomWeight==7 && settings.LookWeight==0 &&
                        settings.ArchWeight==6 && settings.BallWeight==5 && settings.LickWeight==4 && settings.FocusWeight==9 &&
                        ActivityPolicy.ArrivalWeights(settings).SequenceEqual(new[]{0,8,0}),"activity policy persistence");
                    Tap(s,"PetsTab");Tap(s,"CreateNav");Tap(s,"ExampleCard");
                    Checks.Require(s.Get<TextBlock>("CoverageLabel").Text.Contains("15 / 15"),"2D coverage");
                    capture(s,"templates-2d");
                    CheckClips(s);
                    s.Get<TextBox>("ProjectName").Text="帧图习作";
                    Tap(s,"ActivityTab");
                    Checks.Require(rows.Count(r=>r.Visibility==Visibility.Visible)==4,"frame packs retain four free actions");
                    Checks.Require(s.Get<FrameworkElement>("ActivityGroups").Visibility==Visibility.Collapsed,
                        "frame packs do not advertise procedural cat arrival actions");
                    Tap(s,"TemplateTab");
                    Checks.Require(s.Get<TextBox>("ProjectName").Text=="帧图习作","frame project name survives navigation");
                    Tap(s,"StoreProject");
                    Checks.Require(Packs.Custom().Length==1,"personal frame pack");
                    s.OpenWorkspace(true);Tap(s,"CreateNav");Tap(s,"ExampleCard");
                    Tap(s,"SkinTab");
                    Tap(s,"GoldCoat");
                    capture(s,"cat-coat");
                    Tap(s,"ActivityTab");
                    Checks.Require(rows.Count(r=>r.Visibility==Visibility.Visible)==8,"3D procedural cats share all actions");
                    Weight(s,5).Value=8;
                    Weight(s,7).Value=6;
                    Press(s.MotionRow("arrivalPounce"));s.TestFrame();
                    Checks.Require(s.Get<StackPanel>("ArrivalActivities").Visibility==Visibility.Visible &&
                        s.Get<TextBlock>("NowPlaying").Text=="扑击","arrival rail opens the selected gesture");
                    Arrival(s,0).Value=7;
                    Press(s.Player("arrivalProbe"));s.TestFrame();
                    Checks.Require(s.Get<TextBlock>("NowPlaying").Text=="探爪" && Arrival(s,0).Value==7,
                        "rail previews preserve draft weights");
                    s.Get<Grid>("Shell").UpdateLayout();
                    s.MotionRow("arrivalProbe").BringIntoView();
                    capture(s,"arrival-actions");
                    Tap(s,"TemplateTab");
                    s.Get<ComboBox>("TemplatePointer").SelectedIndex=3;
                    Tap(s,"TestSequence");
                    capture(s,"templates-3d");
                    CheckClips(s);
                    s.Get<TextBox>("ProjectName").Text="立体习作";
                    var test=Path.Combine(root,"portable.pet.json");
                    Packs.Export(s.CurrentProject(),test);
                    var exported=Packs.Read(test);
                    var profile=new Options();
                    ProjectProfile.Read(exported,profile);
                    Checks.Require(exported.Body=="#D88A43" && exported.Inner=="#F5B29A" && exported.Iris=="#6FCFB0" &&
                        profile.Cat3D && profile.BallWeight==8 && profile.FocusWeight==6 && profile.ArrivalPounceWeight==7,
                        "portable feline colors and activities");
                    Tap(s,"UseProject");
                    Tap(s,"PetsTab");Tap(s,"LibraryPageNav");Tap(s,"Mine");capture(s,"personal-library");
                    var copies=Packs.Custom();
                    Checks.Require(copies.Length==2 && ProjectProfile.IsModel(copies.Single(p=>p.Name=="立体习作")),"named models");
                    var active=Packs.LoadOptions();
                    Checks.Require(active.Cat3D && active.Selected=="立体习作" && active.ScenePointer=="wand" &&
                        active.BallWeight==8 && active.FocusWeight==6 && copies.Single(p=>p.Name=="立体习作").Body==exported.Body &&
                        RigEditor.FrameCounts(active.CatRig).All(n=>n>0),"apply 3D with pointer");
                    s.Open(test);
                    Tap(s,"SkinTab");
                    Checks.Require(s.Get<StackPanel>("Coat").Visibility==Visibility.Visible,"imported rig keeps coat editor");
                    Tap(s,"TemplateTab");
                    Checks.Require(s.CurrentProject().Body==exported.Body,"imported coat is unchanged");
                    Checks.Require(s.Get<TextBlock>("CoverageLabel").Text.Contains("15 / 15"),"imported profile");
                    Tap(s,"EditRig");
                    Checks.Require(s.Rig!=null,"template to 3D editing");
                    using(var restored=new Studio(pets,null,active,(p,o)=>{},()=>{})){
                        restored.TestFrame();
                        Checks.Require(restored.Is3D && restored.AtHome,"restore named 3D");
                        Tap(restored,"LibraryPageNav");Tap(restored,"Mine");
                        Checks.Require(restored.Get<WrapPanel>("Cards").Children.Count==1,"persistent 3D library");
                    }
                    var bad=copies.First().Copy();
                    bad.Profile="{\"Version\":1,\"Cat3D\":true,\"Pointer\":\"wand\",\"ChasePlay\":false,\"LookWeight\":80}";
                    bool rejected=false;
                    try{Packs.Export(bad,test);}catch(InvalidDataException){rejected=true;}
                    Checks.Require(rejected,"malformed project rejected");
                }
                using(var fresh=new Studio(pets,null,Packs.LoadOptions(),(p,o)=>{},()=>{})){
                    Tap(fresh,"LibraryPageNav");
                    Press((Button)fresh.Get<WrapPanel>("Cards").Children[0]);
                    Tap(fresh,"SkinTab");Tap(fresh,"SnowCoat");
                    fresh.Get<TextBox>("NameBox").Text="白猫直接启用";
                    Tap(fresh,"Apply");
                    var selected=Packs.LoadOptions();
                    var coat=Packs.Custom().Single(p=>p.Name=="白猫直接启用");
                    var embedded=new Options();
                    ProjectProfile.Read(coat,embedded);
                    Checks.Require(selected.Cat3D && selected.Selected==coat.Name && coat.Body=="#EFEDE3" &&
                        selected.CatRig=="{\"version\":1}" && selected.CatRig==embedded.CatRig,
                        "direct coat apply preserves the default 3D rig in both options and project");
                }
            }finally{Environment.SetEnvironmentVariable("MOUSEFEAT_DATA",previous);}
            Console.WriteLine("PASS activity settings, paused playback, 15 clips x 2 demos, project roundtrip, named 3D, personal library");
        }
    }
}
