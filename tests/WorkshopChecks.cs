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
        static int[] Pixels(Studio s)
        {
            var b=(WriteableBitmap)s.Get<Image>("Preview").Source;
            int[] buffer=new int[b.PixelWidth*b.PixelHeight];
            b.CopyPixels(buffer,b.PixelWidth*4,0);
            return buffer;
        }
        static void CheckClips(Studio s)
        {
            var rows=s.Get<StackPanel>("ClipRows").Children.Cast<DockPanel>();
            var buttons=rows.SelectMany(r=>((UniformGrid)r.Children[1]).Children.Cast<Button>()).ToArray();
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
            var rig=RigEditor.FrameCounts(File.ReadAllText(Path.Combine(kit,"examples/ink-cat.rig.json")));
            var frames=Import.Load(Path.Combine(kit,"examples/ink-cat-2d.zip"));
            using(var player=new Artwork(frames)){
                Checks.Require(list.Length==Clips.AllStates.Length,"template clip count");
                for(int i=0;i<list.Length;i++){
                    var item=(IDictionary<string,object>)list[i];
                    Checks.Require((string)item["id"]==Clips.AllStates[i] &&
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
                CheckGuide(kit);
                var flat=Import.ExportKit(root,false);
                var model=Import.ExportKit(root,true);
                Checks.Require(File.Exists(Path.Combine(flat,"templates/creator.html")) && !Directory.Exists(Path.Combine(flat,"examples/dog")) &&
                    File.Exists(Path.Combine(flat,"docs/EDITORS.md")) && !File.Exists(Path.Combine(model,"docs/EDITORS.md")) &&
                    File.Exists(Path.Combine(model,"examples/dog/dog.glb")) && !File.Exists(Path.Combine(model,"templates/creator.html")),"separate export kits");
                foreach(var asset in new[]{"templates/blender/mousefeat_rig.py","examples/ink-cat-2d.zip",
                    "examples/ink-cat-2d-template.zip","examples/ink-cat.rig.json","docs/EDITORS.md"})
                    Checks.Require(File.Exists(Path.Combine(kit,asset)),"missing "+asset);
                using(var s=new Studio(pets,new Pet[0],new Options(),(p,o)=>{},()=>{})){
                    Press((Button)s.Get<WrapPanel>("Cards").Children[0]);
                    Tap(s,"ActivityTab");
                    capture(s,"activity");
                    Tap(s,"ModeFree");s.Get<Slider>("Delay").Value=3;s.Get<Slider>("Interval").Value=17;
                    for(int i=0;i<4;i++)Weight(s,i).Value=0;
                    Checks.Require(!s.Get<Button>("PreviewRandom").IsEnabled,"empty random list");
                    Weight(s,2).Value=7;
                    Tap(s,"PreviewRandom");
                    Tap(s,"ApplyActivity");
                    var settings=Packs.LoadOptions();
                    Checks.Require(settings.FreeMode==2 && settings.FreeInterval==17 && settings.FreeDelay==3 &&
                        settings.GroomWeight==7 && settings.LookWeight==0,"activity policy persistence");
                    Tap(s,"PetsTab");Tap(s,"ExampleCard");
                    Checks.Require(s.Get<TextBlock>("CoverageLabel").Text.Contains("15 / 15"),"2D coverage");
                    capture(s,"templates-2d");
                    CheckClips(s);
                    s.Get<TextBox>("ProjectName").Text="帧图习作";
                    Tap(s,"ActivityTab");Tap(s,"TemplateTab");
                    Checks.Require(s.Get<TextBox>("ProjectName").Text=="帧图习作","frame project name survives navigation");
                    Tap(s,"StoreProject");
                    Checks.Require(Packs.Custom().Length==1,"personal frame pack");
                    s.OpenWorkspace(true);Tap(s,"ExampleCard");
                    s.Get<ComboBox>("TemplatePointer").SelectedIndex=3;
                    Tap(s,"TestSequence");
                    capture(s,"templates-3d");
                    CheckClips(s);
                    s.Get<TextBox>("ProjectName").Text="立体习作";
                    var test=Path.Combine(root,"portable.pet.json");
                    Packs.Export(s.CurrentProject(),test);
                    Tap(s,"UseProject");
                    Tap(s,"PetsTab");Tap(s,"Mine");capture(s,"personal-library");
                    var copies=Packs.Custom();
                    Checks.Require(copies.Length==2 && ProjectProfile.IsModel(copies.Single(p=>p.Name=="立体习作")),"named models");
                    var active=Packs.LoadOptions();
                    Checks.Require(active.Cat3D && active.Selected=="立体习作" && active.ScenePointer=="wand" &&
                        RigEditor.FrameCounts(active.CatRig).All(n=>n>0),"apply 3D with pointer");
                    s.Open(test);
                    Tap(s,"TemplateTab");
                    Checks.Require(s.Get<TextBlock>("CoverageLabel").Text.Contains("15 / 15"),"imported profile");
                    Tap(s,"EditRig");
                    Checks.Require(s.Rig!=null,"template to 3D editing");
                    using(var restored=new Studio(pets,null,active,(p,o)=>{},()=>{})){
                        restored.TestFrame();
                        Checks.Require(restored.Is3D && restored.AtHome,"restore named 3D");
                        Tap(restored,"Mine");
                        Checks.Require(restored.Get<WrapPanel>("Cards").Children.Count==1,"persistent 3D library");
                    }
                    var bad=copies.First().Copy();
                    bad.Profile="{\"Version\":1,\"Cat3D\":true,\"Pointer\":\"wand\",\"ChasePlay\":false,\"LookWeight\":80}";
                    bool rejected=false;
                    try{Packs.Export(bad,test);}catch(InvalidDataException){rejected=true;}
                    Checks.Require(rejected,"malformed project rejected");
                }
            }finally{Environment.SetEnvironmentVariable("MOUSEFEAT_DATA",previous);}
            Console.WriteLine("PASS activity settings, paused playback, 15 clips x 2 demos, project roundtrip, named 3D, personal library");
        }
    }
}
