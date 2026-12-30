using System;
using System.IO;
using System.Linq;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Automation;
using System.Web.Script.Serialization;

namespace MouseFeat
{
    // Real WPF commands and native previews, using an isolated personal library.
    internal static class DesignChecks
    {
        static void Check(bool ok,string why){Checks.Require(ok,why);}
        static void Click(Button b){b.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));}
        static T Find<T>(DependencyObject root,string id) where T:FrameworkElement
        {
            if(root==null)return null;
            if(root is T && AutomationProperties.GetAutomationId(root)==id)return (T)root;
            foreach(object value in LogicalTreeHelper.GetChildren(root)){
                var node=value as DependencyObject;
                if(node==null)continue;
                var found=Find<T>(node,id);
                if(found!=null)return found;
            }
            return null;
        }
        static void Invalid(Action work)
        {
            try {work();}catch(InvalidDataException){return;}
            throw new Exception("Invalid design accepted");
        }
        static void ArrivalPatch()
        {
            var pets=Packs.BuiltIns();
            var current=new Options{ArrivalSpinWeight=8};
            var sources=new string[0];
            const string patch="{\"Weights\":{\"arrivalPounce\":0,\"arrivalSpin\":1,\"arrivalProbe\":9}}";
            var result=DesignPatch.Parse(pets[0],current,sources,patch);
            Check(result.Preview=="arrivalProbe" && current.ArrivalSpinWeight==8 &&
                ActivityPolicy.ArrivalWeights(result.Options).SequenceEqual(new[]{0,1,9}) &&
                ActivityPolicy.Weights(result.Options).SequenceEqual(ActivityPolicy.Weights(current)),
                "arrival design previews only change the proposed arrival weights");
            Invalid(()=>DesignPatch.Parse(pets[1],current,sources,patch));
            Invalid(()=>DesignPatch.Parse(pets[0],current,sources,"{\"Weights\":{\"arrivalSpin\":11}}"));
            Invalid(()=>DesignPatch.Parse(pets[0],current,sources,"{\"Weights\":{\"arrivalOther\":1}}"));
            const string focus="{\"Weights\":{\"focus\":8}}";
            var focused=DesignPatch.Parse(pets[0],current,sources,focus);
            Check(focused.Preview=="focus" && focused.Options.FocusWeight==8 && current.FocusWeight==2 &&
                DesignPatch.Prompt(pets[0],current,sources,"注视指针","focus").Contains("focus"),
                "preview an independent focus change before saving");
            const string binding="{\"Bindings\":{\"Double\":\"focus\"}}";
            Check(PetBindings.Get(DesignPatch.Parse(pets[0],current,sources,binding).Options,"Double")=="focus",
                "cat events accept focus");
            Invalid(()=>DesignPatch.Parse(pets[1],current,sources,focus));
            Invalid(()=>DesignPatch.Parse(pets[1],current,sources,binding));
        }
        static void Connection()
        {
            var blank=new DesignService();
            Check(!blank.HasToken && blank.Endpoint=="" && blank.Model=="" && blank.Effort=="","blank cloud defaults");
            Invalid(()=>blank.Save(true));
            Invalid(()=>DesignService.Address("http://example.invalid"));
            Invalid(()=>DesignService.Address("https://example.invalid/?query"));
            string service="https://example.invalid",expected=service+"/v1/chat/completions";
            Check(DesignService.Address(service)==expected && DesignService.Address(expected)==expected,"endpoint normalization");
            var api=new DesignService{Endpoint=service,Model="test-"+Guid.NewGuid().ToString("N"),Token=Guid.NewGuid().ToString()};
            var serializer=new JavaScriptSerializer();
            string query=api.Payload("test");
            Check(!query.Contains("reasoning_effort") && !query.Contains(api.Token) && !query.Contains(api.Endpoint),"no implicit effort or connection data in payload");
            api.Effort="test-"+Guid.NewGuid().ToString("N");
            Check(api.Payload("test").Contains(api.Effort),"explicit optional effort");
            api.Save(false);
            string path=Path.Combine(Packs.Root,"studio-api.json");
            var session=DesignService.Load();
            Check(session.Token=="" && session.Effort==api.Effort && session.Model==api.Model && session.Endpoint==api.Endpoint,"session token omitted");
            api.Save(true);
            string stored=File.ReadAllText(path);
            Check(DesignService.Load().Token==api.Token && !new[]{api.Token,api.Endpoint,api.Model,api.Effort}.Any(x=>stored.Contains(x)),"encrypted local profile round trip");
            Invalid(()=>api.CheckedReply(serializer.Serialize(new {choices=new[]{new {message=new {content=api.Token}}}})));
            Invalid(()=>api.CheckedReply("malformed response"));
            // Local profiles written with the previous schema contain the
            // endpoint and model plus an endpoint-bound DPAPI protected key.
            string previous=serializer.Serialize(new {api.Endpoint,api.Model,api.ProtectedKey});
            File.WriteAllText(path,previous);
            var legacy=DesignService.Load();
            Check(legacy.Token==api.Token && legacy.Effort=="","legacy profile import");
            File.WriteAllText(path,previous.Replace("example.invalid","changed.invalid"));
            Check(DesignService.Load().Token=="","changed endpoint cannot reuse the key");
            legacy.Save(true);
            Check(DesignService.Load().Token==api.Token && !File.ReadAllText(path).Contains(legacy.Model),"legacy profile upgrade");
            DesignService.Clear();
            Check(!File.Exists(path) && !DesignService.Load().HasToken,"clear also removes encrypted profile");
            var content=Studio.ExamplePatch(true,true);
            var json=new JavaScriptSerializer().Serialize(new {choices=new[]{new {message=new {content}}}});
            Check(DesignService.Response(json)==content,"compatible chat response");
        }
        static void AssetPages(Pet[] pets,string dir)
        {
            var sprite=Import.Bird();
            FrameSlots.Add(sprite,FrameSlots.Export(sprite,"idle"),"wink");
            string path=Path.Combine(dir,"wink.pet.json");
            Packs.Export(ProjectProfile.Snapshot(sprite,new Options(),"眨眼演示"),path);
            using(var s=new Studio(pets,new Pet[0],new Options(),(p,o)=>{},()=>{},true)){
                Action<string> press=id=>{
                    var b=Find<Button>(s.DesignView,id)??Find<Button>(s.Get<StackPanel>("Actions"),id);Check(b!=null,"action command "+id);Click(b);s.TestFrame();
                };
                Click(s.Get<Button>("LibraryPageNav"));
                Click((Button)s.Get<WrapPanel>("Cards").Children[1]);
                Click(s.Get<Button>("ActionTab"));press("Group_extra");
                s.Get<TextBox>("ClipFilter").Text="Run";
                string glb=s.DraftPet.Mapping;
                var extra=ActionIndex.Parse(s.DraftPet.ActionBook).Actions.First(a=>a.Source && a.Id.Contains("Run"));
                var noIdle=s.DraftPet.Copy();
                Studio.BindSource(noIdle,"idle","");
                Invalid(()=>MeshAsset.Validate(noIdle));
                press("Play_"+extra.Id);
                Check(glb==s.DraftPet.Mapping,"preview GLB does not remap a live slot");
                press("Open_"+extra.Id);Find<ComboBox>(s.DesignView,"Destination").SelectedIndex=3;
                press("BindSource");
                Check(MeshAsset.Bindings.Read(s.DraftPet.Mapping).Clips[3]==extra.Id.Substring(6),"assign custom GLB clip to click");
                s.StoreCopy("另一个麦芽");
                s.Open(path);
                Check(!s.Is3D,"frame package enters 2D");
                press("Open_chase");press("NextStrip");
                Check(s.Get<TextBlock>("DemoLabel").Text.Contains(" / "),"direct stepping of chase frames");
                press("Group_extra");press("Open_asset:wink");
                Find<ComboBox>(s.DesignView,"Destination").SelectedIndex=3;press("BindSource");
                Check(FrameSlots.Resolved(s.DraftPet,"click")=="wink","assign custom frame strip");
                press("LinkEvent");s.StoreCopy("新的蓝羽");
                var saved=Packs.Read(Path.Combine(Packs.Folder,"pet-新的蓝羽.pet.json"));
                Check(FrameSlots.Resolved(saved,"click")=="wink","frame mapping round trip");
                var broken=saved.Copy();
                broken.ActionBook=broken.ActionBook.Replace("asset:wink","asset:nonexistent");
                Invalid(()=>Packs.Export(broken,path));
                Check(Packs.Read(path).Name=="眨眼演示","invalid source references cannot overwrite an asset");
            }
        }
        internal static void Run()
        {
            string old=Environment.GetEnvironmentVariable("MOUSEFEAT_DATA");
            string dir=Directory.CreateDirectory(Path.GetFullPath("build/design-"+Guid.NewGuid().ToString("N"))).FullName;
            Environment.SetEnvironmentVariable("MOUSEFEAT_DATA",dir);
            try{
                ArrivalPatch();
                Connection();
                var pets=Program.Originals();
                var invalid=ActionIndex.Defaults(pets[0],true);
                invalid.Actions.RemoveAll(x=>x.Id=="drag");
                Invalid(()=>invalid.Write());
                var labels=new LibraryLabels();
                labels.Set("3D:0:builtin:墨团","原型， 收藏 #原型");
                Check(new LibraryLabels().All("3D").Length==2,"local labels persist");
                using(var s=new Studio(pets,new Pet[0],new Options(),(p,o)=>{},()=>{},true)){
                    var cards=s.Get<WrapPanel>("Cards");
                    Action<string> capture=n=>{s.TestFrame();StudioChecks.Snapshot(s.Window,"ui16-"+n,1064,732);};
                    Action<string> nav=id=>Click(s.Get<Button>(id));
                    Action<string> press=id=>{
                        var b=Find<Button>(s.DesignView,id)??Find<Button>(s.Get<StackPanel>("Actions"),id);
                        Check(b!=null && b.IsEnabled,"missing command "+id);
                        Click(b);
                    };
                    nav("LibraryPageNav");nav("BuiltIn");capture("library");
                    s.Get<TextBox>("Search").Text="原型";
                    Check(cards.Children.Count==1,"label search");
                    Click((Button)cards.Children[0]);
                    capture("case");
                    nav("ActionTab");capture("catalog");
                    press("Open_focus");s.TestFrame();
                    var focusWeight=Find<ComboBox>(s.DesignView,"ActionWeight");
                    Check(focusWeight.SelectedIndex==2 && s.Get<TextBlock>("NowPlaying").Text=="注视指针",
                        "focus is available in rest actions");
                    focusWeight.SelectedIndex=6;
                    Check(s.DraftOptions.FocusWeight==6,"focus weight updates the draft");
                    press("ToJoints");
                    Check(s.Rig.SelectedSlot=="focus","focus opens the right keyframe track");
                    nav("ActionTab");
                    press("Open_click");capture("detail");
                    press("ToJoints");
                    Click((Button)s.Rig.Root.FindName("Example"));
                    Click(s.MotionRow("click"));
                    s.Rig.SelectFrame(1);
                    s.Rig.Orbit(-16,13);
                    nav("ZoomIn");capture("rig");nav("ZoomLevel");
                    Check(s.Rig.SelectedSlot=="click" && s.Rig.SelectedFrame==1,"vertical navigation and frame selection");
                    Click((Button)s.Rig.Root.FindName("ResetRig"));
                    Check(s.Rig!=null,"open rig from role");
                    nav("ActionTab");press("Open_click");
                    Find<TextBox>(s.DesignView,"ActionLabel").Text="悄悄试探";
                    Find<ComboBox>(s.DesignView,"ActionGroup").SelectedIndex=4;
                    press("LinkEvent");
                    Check(PetBindings.Get(s.DraftOptions,"Single")=="click","bind from role detail");
                    nav("BindingsTab");
                    var binding=Find<ComboBox>(s.DesignView,"Bind_Double");
                    binding.SelectedIndex=Array.IndexOf(PetBindings.Codes,"focus")+1;
                    Check(PetBindings.Get(s.DraftOptions,"Double")=="focus","event picker includes the focus action");
                    Find<ComboBox>(s.DesignView,"Bind_Double").SelectedIndex=Array.IndexOf(PetBindings.Codes,"groom")+1;
                    capture("bindings");
                    nav("AssistantTab");
                    string oldBody=s.DraftPet.Body;
                    press("TryMotion0");
                    Check(Find<Button>(s.DesignView,"SaveProposal").IsEnabled && NamedMotions.List(s.DraftPet).Length==0,
                        "one-click local gesture only previews");
                    press("TryMotion1");
                    Check(Find<Button>(s.DesignView,"SaveProposal").IsEnabled,"second local gesture is playable");
                    Invalid(()=>DesignPatch.Parse(s.DraftPet,s.DraftOptions,new string[0],"{\"Body\":\"#222222\",\"Token\":\"fake-invalid\"}"));
                    Invalid(()=>DesignPatch.Parse(s.DraftPet,s.DraftOptions,new string[0],"{\"Weights\":{\"stretch\":99}}"));
                    press("SamplePatch");capture("assistant");
                    Check(s.DraftPet.Body==oldBody,"preview must not mutate the draft");
                    nav("ActionTab");Check(s.DraftPet.Body==oldBody,"discard when leaving preview");
                    nav("AssistantTab");press("SamplePatch");press("AcceptProposal");
                    Check(s.DraftPet.Body=="#D88A43" && s.DraftOptions.CatRig.Contains("stretch"),"apply proposed rig and body");
                    string unchangedRig=s.DraftOptions.CatRig;
                    nav("NewMotion");press("NewAI");press("LocalMotion");capture("local");
                    Check(NamedMotions.List(s.DraftPet).Length==0,"named preview does not touch draft");
                    press("AcceptProposal");
                    var nod=NamedMotions.List(s.DraftPet).Single();
                    Check(nod.Name=="点头" && unchangedRig==s.DraftOptions.CatRig,"add to motion library without replacing event");
                    capture("named");
                    press("ToJoints");Check(s.Rig.SelectedSlot==nod.Base,"named motion uses native slot");
                    s.Rig.SelectFrame(1);s.Rig.Orbit(-19,9);capture("named-rig");
                    Click((Button)s.Rig.Root.FindName("EditSelectedFrame"));
                    var text=Find<TextBox>(s.DesignView,"Goal");
                    Check(text.Text.StartsWith("第2帧"),"frame button carries selection");
                    press("TryMotion0");capture("frame");
                    Check(s.Get<Button>("PauseDemo").Content.ToString()=="播放","pause on the edited pose");
                    press("ComparePose");Check(s.Get<TextBlock>("DemoLabel").Text.Contains("修改前"),"inspect previous pose");
                    nav("PauseDemo");Check(s.Get<Button>("PauseDemo").Content.ToString()=="暂停","play revised clip");
                    press("AcceptProposal");
                    var updated=NamedMotions.Get(s.DraftPet,nod.Id);
                    Check(updated.Rig!=nod.Rig && s.DraftOptions.CatRig==unchangedRig,"adjust only the selected named key");
                    s.StoreCopy("试验作品");
                    var restored=Import.Load(Path.Combine(Packs.Folder,"pet-试验作品.pet.json"));
                    var opt=new Options();
                    ProjectProfile.Read(restored,opt);
                    Check(NamedMotions.Get(restored,nod.Id).Rig==updated.Rig && opt.CatRig==unchangedRig,"named clip persists but audition does not");
                    var row=ActionIndex.Parse(restored.ActionBook).Actions.Single(x=>x.Id=="click");
                    Check(row.Group=="input" && row.Label=="悄悄试探" && PetBindings.Get(opt,"Double")=="groom" &&
                        PetBindings.Get(opt,"Single")=="stretch" && opt.CatRig.Contains("stretch") &&
                        restored.Body=="#D88A43" && restored.Coat.Contains("bow") && pets[0].Body==oldBody,
                        "full project round trip without editing the built-in");
                    nav("NewMotion");capture("new");
                    Find<TextBox>(s.DesignView,"NewMotionName").Text="问好";
                    press("EmptyKeys");
                    Check(s.Rig!=null && NamedMotions.List(s.DraftPet).Length==2,"manual movement created in draft");
                    Click((Button)s.Rig.Root.FindName("AddFrame"));
                    Click((Button)s.Rig.Root.FindName("ApplyRig"));
                    var manual=NamedMotions.List(s.DraftPet).Single(m=>m.Name=="问好");
                    Check(s.Rig==null && NamedMotions.Frames(manual.Rig,manual.Base).Length==3,"manual key saved in named clip");
                    var dest=Find<ComboBox>(s.DesignView,"Destination");
                    dest.SelectedIndex=Array.IndexOf(ActionIndex.Slots,"click");press("UseNamed");
                    Check(RigEditor.ExportClip(s.DraftOptions.CatRig,"click")!="" && NamedMotions.List(s.DraftPet).Length==2,"named motion applied to an event slot");
                    s.StoreCopy("手工测试");
                    nav("PetsTab");nav("Mine");Check(cards.Children.Count==2,"personal filter");
                    nav("Interactions");capture("settings");
                }
                AssetPages(pets,dir);
                Console.WriteLine("PASS studio taxonomy, tags, event overrides, AI offline proposal, DPAPI and project round trip");
            }finally{
                Environment.SetEnvironmentVariable("MOUSEFEAT_DATA",old);
                Directory.Delete(dir,true);
            }
        }
    }
}
