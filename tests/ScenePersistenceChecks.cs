using System;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;

namespace MouseFeat
{
    // Exercise the same controls as the editor, but never open a window or
    // notify the real resident. Recreate Studio to rule out in-memory state.
    internal static class ScenePersistenceChecks
    {
        static Studio Reopen()
        {
            return new Studio(Program.Originals(),new Pet[0],Packs.LoadOptions(),(p,o)=>{},()=>{});
        }
        static void Click(Button button)
        {
            Checks.Require(button!=null && button.IsEnabled && button.Visibility==Visibility.Visible,
                "missing or disabled scene command "+(button==null?"?":button.Name));
            button.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        }
        static void Tap(Studio s,string name) {Click(s.Get<Button>(name));}

        static void Global(Studio s,int pointer,string button)
        {
            Tap(s,"Interactions");
            s.Settings.Get<RadioButton>("PointerNav").IsChecked=true;
            s.Settings.Get<ComboBox>("Pointer").SelectedIndex=pointer;
            Click(s.Settings.Get<Button>(button));
            Checks.Require(!s.Settings.HasChanges,"global settings committed");
            Tap(s,"PetsTab");
        }
        static void Card(Studio s,string id)
        {
            var cards=s.Get<WrapPanel>("Cards").Children.Cast<Button>();
            Click(cards.Single(b=>AutomationProperties.GetAutomationId(b)==id || AutomationProperties.GetName(b)==id));
        }
        static void SaveScene(Studio s,int pointer,int distance,int weight,int radius)
        {
            var before=s.DraftOptions.Copy();
            Tap(s,"FollowTab");
            s.Get<StackPanel>("Sliders").Children.OfType<Slider>()
                .Single(x=>AutomationProperties.GetName(x)=="额外间距").Value=distance;
            s.Get<Slider>("QuietRadiusSlider").Value=radius;
            Tap(s,"ActivityTab");
            var row=s.Get<StackPanel>("ActivityRows").Children.OfType<DockPanel>().First();
            row.Children.OfType<Slider>().Single().Value=weight;
            if(before.Scene=="laser" || before.FullCat){
                Tap(s,"ArrivalGroup");
                var arrivals=s.Get<StackPanel>("ArrivalRows").Children.Cast<DockPanel>().ToArray();
                arrivals[1].Children.OfType<Slider>().Single().Value=weight;
                Click(arrivals[1].Children.OfType<Button>().Single());
                s.TestFrame();
                Checks.Require(s.Get<TextBlock>("NowPlaying").Text=="快速转圈","laser scene can preview arrivals");
            }else Checks.Require(s.Get<FrameworkElement>("ActivityGroups").Visibility==Visibility.Collapsed,
                "fish have no cat-specific arrival controls");
            if(before.FullCat){
                Tap(s,"FollowTab");
                s.Get<ComboBox>("PetPointer").SelectedIndex=pointer+1;
                Tap(s,"Apply");
            }else{
                Tap(s,"SkinTab");
                s.Get<ComboBox>("ScenePointer").SelectedIndex=pointer;
                Tap(s,"SaveCurrentScene");
            }
            var after=s.DraftOptions;
            Checks.Require(!s.AtHome && after.Scene==before.Scene && after.Cat3D==before.Cat3D &&
                after.EffectiveQuietRadius==radius && (before.FullCat || after.QuietRadius==before.QuietRadius) &&
                after.SceneName==before.SceneName && (before.FullCat?after.Distance:after.SceneDistance)==distance && after.LookWeight==weight,
                "saving current scene stays in the same project");
            // Leaving the just-saved project must not prompt to discard it.
            Tap(s,"PetsTab");
            Checks.Require(s.AtHome,"saved scene returns without an unsaved edit");
        }
        static void CheckScene(Studio s,string pointer,int prop,int distance,int weight,int arrivalSpin=2,int radius=18)
        {
            var opt=s.DraftOptions;
            Checks.Require(opt.ScenePointer==pointer && (opt.FullCat?opt.Distance:opt.SceneDistance)==distance && opt.LookWeight==weight &&
                opt.ArrivalSpinWeight==arrivalSpin && opt.EffectiveQuietRadius==radius &&
                s.Get<Slider>("QuietRadiusSlider").Value==radius &&
                s.PreviewPointer==prop && s.Get<ComboBox>(opt.FullCat?"PetPointer":"ScenePointer").SelectedIndex==(opt.FullCat?prop:prop-1),
                "restore saved controls and preview for "+opt.Scene+" "+opt.SceneName);
            s.TestFrame();
        }

        static void CheckFirstLaunch(string root)
        {
            using(var s=Reopen()){
                Checks.Require(s.AtHome && s.Is3D && s.Get<TextBlock>("DesktopPet").Text.Contains("黑炭"),
                    "first launch opens the 3D workshop with the full cat on the desktop");
                Tap(s,"BrowsePets");
                var cards=s.Get<WrapPanel>("Cards").Children.Cast<Button>().ToArray();
                Checks.Require(cards.Select(b=>AutomationProperties.GetName(b)).SequenceEqual(new[]{"黑炭","墨团","麦芽"}) &&
                    !cards.Any(b=>AutomationProperties.GetAutomationId(b)=="LaserCard"),
                    "the retired laser card is now the first ordinary pet");
                Click(cards[0]);
                var opt=s.DraftOptions;
                Checks.Require(opt.Cat3D && opt.Scene=="" && opt.Selected=="黑炭" && opt.FullCat && opt.ChasePlay &&
                    s.Get<ComboBox>("PetPointer").SelectedIndex==1 &&
                    opt.FreeMode==1 && ActivityPolicy.ArrivalWeights(opt).SequenceEqual(new[]{4,2,4}),
                    "the default card includes arrival and idle actions");
                Tap(s,"PetsTab");Tap(s,"SwitchStudio");Card(s,"PetCard0");
                Checks.Require(!s.Is3D && !s.DraftOptions.Cat3D && !File.Exists(Path.Combine(root,"options.json")),
                    "browsing the 2D ink cat cannot replace the initial 3D selection");
                Tap(s,"FollowTab");
                s.Get<ComboBox>("PetPointer").SelectedIndex=1;
                s.Get<Slider>("QuietRadiusSlider").Value=32;
                Tap(s,"Apply");
            }
            using(var s=Reopen()){
                Tap(s,"ManageDesktop");
                Checks.Require(!s.Is3D && s.DraftOptions.Scene=="" && s.DraftOptions.QuietRadius==32 &&
                    s.Get<Slider>("QuietRadiusSlider").Value==32 && s.DraftOptions.ChasePlay &&
                    s.DraftOptions.ScenePointer=="laser" && s.PreviewPointer==1,
                    "the 2D cat restores laser interaction and its applied radius on restart");
                Tap(s,"PetsTab");Tap(s,"BrowsePets");Tap(s,"SwitchStudio");Card(s,"墨团");
                var pointer=s.Get<ComboBox>("PetPointer");
                pointer.SelectedIndex=4;
                Checks.Require(!s.DraftOptions.ChasePlay,"hiding props leaves simple following disabled");
                pointer.SelectedIndex=1;
                Checks.Require(s.DraftOptions.ChasePlay && s.PreviewPointer==1 && s.DraftOptions.BoostPercent==0 &&
                    s.DraftOptions.PortalClicks==0,"picking a laser enables interaction without enabling chase tricks");
                pointer.SelectedIndex=4;
                Tap(s,"Apply");
                var simple=Packs.LoadOptions();
                Checks.Require(simple.Selected=="墨团" && simple.Cat3D && simple.ChasePlay && simple.ScenePointer=="none" &&
                    simple.PortalClicks==0 && simple.BoostPercent==0,"system pointer keeps the selected chase mode");
            }
        }
        static void CheckLegacyAndGlobal(string root)
        {
            // v0.13.1 could hide global props but would still render a laser.
            // Keep the two files independent and omit all newer schema fields.
            File.WriteAllText(Path.Combine(root,"options.json"),
                "{\"Scene\":\"laser\",\"Cat3D\":true,\"ScenePointer\":\"laser\"}");
            File.WriteAllText(Path.Combine(root,"play.json"),"{\"Pointer\":\"none\"}");
            using(var s=Reopen()){
                Checks.Require(s.Is3D && s.Settings.HideProps,"legacy global hide on 3D startup");
                Tap(s,"ManageDesktop");
                Checks.Require(s.DraftOptions.ScenePointer=="laser" && s.PreviewPointer==4,
                    "global hide masks the scene prop without overwriting it");
                Global(s,0,"KeepMode");
                Checks.Require(!s.Settings.HideProps && s.PreviewPointer==1,
                    "saving a visible global default restores the scene's own laser");
                Global(s,3,"KeepMode");
                Checks.Require(s.Settings.HideProps && s.PreviewPointer==4 &&
                    Packs.LoadOptions().ScenePointer=="laser","global hide updates the open preview");
            }
            using(var s=Reopen()){
                Tap(s,"StartPlay");
                Checks.Require(s.Settings.HideProps && s.PreviewPointer==4,"home preview obeys saved global hide");
                Global(s,0,"KeepMode");
                SaveScene(s,3,37,9,43);
                var active=Packs.LoadOptions();
                Checks.Require(active.FullCat && active.ChasePlay && active.Scene=="" && active.SceneName=="" && active.Cat3D &&
                    active.ScenePointer=="none" && active.Distance==37 && active.LookWeight==9 && active.ArrivalSpinWeight==9 &&
                    active.QuietRadius==43 && LocalScenes.All().Length==0,"update the full cat without creating a scene");
                // Read the independent case record even though the same project
                // is still the active desktop. The live selection must not mask it.
                var stored=CasePreferences.Open(Packs.FullCatPet(),false,"",null,true,new Options());
                Checks.Require(stored.ScenePointer=="none" && stored.Distance==37 && stored.LookWeight==9 && stored.ArrivalSpinWeight==9 &&
                    stored.EffectiveQuietRadius==43,
                    "active scene also has a durable case record");
            }
        }
        static void CheckSeparateScenes(string root)
        {
            LocalScenes.Save(new Options{Scene="laser",SceneName="追羽毛",ScenePointer="wand",Cat3D=true});
            LocalScenes.Save(new Options{Scene="laser",SceneName="追羽毛平面版",ScenePointer="laser"});
            string file=Path.Combine(root,"options.json");
            string original=File.ReadAllText(file);
            using(var s=Reopen()){
                bool reloaded=false;
                s.Notify=code=>{if(code==4)reloaded=true;};
                Checks.Require(!s.Settings.HideProps,"global pointer visible after restart");
                Tap(s,"BrowsePets");Card(s,"黑炭");
                CheckScene(s,"none",4,37,9,9,43);
                Tap(s,"PetsTab");Tap(s,"SwitchStudio");Card(s,"追羽毛平面版");
                CheckScene(s,"laser",1,15,4);
                SaveScene(s,2,48,6,16);
                Card(s,"FishCard");CheckScene(s,"bait",2,6,4);
                SaveScene(s,3,14,7,6);
                Tap(s,"SwitchStudio");Tap(s,"Mine");
                Click(s.Get<WrapPanel>("Cards").Children.Cast<Button>().Single());
                Checks.Require(s.DraftOptions.SceneName=="追羽毛" && s.PreviewPointer==3,"personal prop independent");
                SaveScene(s,3,24,5,21);
                Checks.Require(!reloaded && File.ReadAllText(file)==original && LocalScenes.All().Length==2,
                    "saving inactive 2D, fish and named projects never replaces the desktop or duplicates a card");
            }
            using(var s=Reopen()){
                Tap(s,"BrowsePets");Tap(s,"Mine");
                Click(s.Get<WrapPanel>("Cards").Children.Cast<Button>().Single());
                CheckScene(s,"none",4,24,5,5,21);
                Tap(s,"PetsTab");Tap(s,"SwitchStudio");Card(s,"FishCard");
                CheckScene(s,"none",4,14,7,radius:6);
                Tap(s,"PetsTab");Card(s,"追羽毛平面版");CheckScene(s,"wand",3,48,6,6,16);
                Tap(s,"PetsTab");Tap(s,"SwitchStudio");Card(s,"黑炭");
                CheckScene(s,"none",4,37,9,9,43);
            }
        }
        static void CheckStartup()
        {
            using(var s=Reopen()){
                Tap(s,"BrowsePets");Card(s,"追羽毛");Tap(s,"Apply");Tap(s,"PetsTab");
                Global(s,0,"Save");
                Checks.Require(Packs.LoadOptions().StartupMode=="off","explicit close survives restart");
            }
            using(var s=Reopen()){
                Global(s,3,"KeepMode");
                Checks.Require(Packs.LoadOptions().StartupMode=="off","keep mode preserves explicit off");
                Tap(s,"ManageDesktop");
                SaveScene(s,3,39,8,27);
                Checks.Require(Packs.LoadOptions().StartupMode=="off","save in place preserves explicit off");
                Global(s,0,"Enable");
                Checks.Require(Packs.LoadOptions().StartupMode=="on","explicit enable survives restart");
            }
            using(var s=Reopen()){
                Global(s,1,"KeepMode");
                Checks.Require(Packs.LoadOptions().StartupMode=="on","keep mode preserves explicit on");
                Tap(s,"ManageDesktop");CheckScene(s,"none",4,39,8,8,27);
                Tap(s,"Apply");
                var active=Packs.LoadOptions();
                Checks.Require(active.StartupMode=="" && active.ScenePointer=="none" && active.Cat3D,
                    "applying a scene restores project startup rules without resetting its pointer");
            }
        }
        internal static void Run()
        {
            string previous=Environment.GetEnvironmentVariable("MOUSEFEAT_DATA");
            string root=Directory.CreateDirectory(Path.Combine(Path.GetTempPath(),
                "MouseFeat-scene-"+Guid.NewGuid().ToString("N"))).FullName;
            try{
                Environment.SetEnvironmentVariable("MOUSEFEAT_DATA",root);
                Checks.Require(Packs.Root==root,"isolated scene settings directory");
                CheckFirstLaunch(root);
                CheckLegacyAndGlobal(root);
                CheckSeparateScenes(root);
                CheckStartup();
            }
            finally{
                Environment.SetEnvironmentVariable("MOUSEFEAT_DATA",previous);
                Directory.Delete(root,true);
            }
            Console.WriteLine("PASS scene persistence, global hide, active and inactive cases, startup and reapply");
        }
    }
}
