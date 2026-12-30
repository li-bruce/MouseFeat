using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Linq;

namespace MouseFeat
{
    internal static class BindingChecks
    {
        static void Reject(Action test)
        {
            try {test();}
            catch(InvalidDataException){return;}
            throw new Exception("Invalid event binding or strip accepted.");
        }

        // Keep the ordinary pet, 3D cat and named scene independent on disk.
        static void PersistenceAndFolder(Options opt)
        {
            string before=Environment.GetEnvironmentVariable("MOUSEFEAT_DATA");
            string dir=Directory.CreateDirectory(Path.Combine(Path.GetTempPath(),"MouseFeat-bind-"+Guid.NewGuid().ToString("N"))).FullName;
            try {
                Environment.SetEnvironmentVariable("MOUSEFEAT_DATA",dir);
                var cat=Packs.BuiltIns()[0];
                Packs.SaveOptions(opt);
                var active=Packs.LoadOptions();
                var other=CasePreferences.Open(cat,false,"",null,true,active);
                Checks.Require(active.Bindings==opt.Bindings && other.Bindings=="","no event leakage across dimensions");
                PetBindings.Set(other,"Single","ball");
                CasePreferences.Apply(active,other);
                Checks.Require(CasePreferences.Open(cat,false,"",null,false,Packs.LoadOptions()).Bindings==opt.Bindings,
                    "case preferences preserve overrides");
                var demo=CasePreferences.Open(cat,false,"laser",null,true,other);
                demo.SceneName="绑定演示";
                PetBindings.Set(demo,"WheelUp","play");
                LocalScenes.Save(demo);
                Checks.Require(LocalScenes.All().Single().Bindings==demo.Bindings,"saved chase bindings");

                File.WriteAllText(Path.Combine(dir,"pet.json"),"{\"version\":1,\"name\":\"例子\",\"cell\":32,"+
                    "\"actions\":{\"blink\":{\"fps\":23}},\"slots\":{\"groom\":\"blink\"}}");
                using(var cell=new Bitmap(32,32)){
                    using(var graphics=Graphics.FromImage(cell))
                        graphics.FillRectangle(Brushes.Turquoise,8,8,16,16);
                    cell.Save(Path.Combine(dir,"idle.png"),ImageFormat.Png);
                    cell.Save(Path.Combine(dir,"blink.png"),ImageFormat.Png);
                }
                var sprite=Import.Load(dir);
                Checks.Require(FrameSlots.Resolved(sprite,"groom")=="blink" && FrameSlots.Resolved(sprite,"run")=="idle",
                    "folder registers custom and fallback slots");
                var bird=Import.Bird();
                FrameSlots.Add(bird,FrameSlots.Export(sprite,"blink"),"small");
                FrameSlots.Bind(bird,"play","small");
                using(var clips=new Clips(Convert.FromBase64String(bird.Animation)))
                    Checks.Require(clips.Frames(14)==1 && clips.Rate(14)==23,"resized strip keeps authored rate");
            }
            finally {
                Environment.SetEnvironmentVariable("MOUSEFEAT_DATA",before);
                Directory.Delete(dir,true);
            }
        }

        internal static void Run()
        {
            var opt=new Options{ChasePlay=true};
            PetBindings.Set(opt,"Press","play");
            PetBindings.Set(opt,"WheelDown","none");
            PetBindings.Set(opt,"Single","stretch");
            PetBindings.Set(opt,"Press","");
            Checks.Require(PetBindings.Get(opt,"Press")=="" && PetBindings.Get(opt,"WheelDown")=="none","inherit vs disabled");
            Checks.Require(PetBindings.Keys.Length==PetBindings.Events.Length && PetBindings.Codes.Length==PetBindings.Titles.Length,
                "event and command labels");
            var snapshot=ProjectProfile.Snapshot(Packs.BuiltIns()[0],opt,"鼠标绑定测试");
            var restored=new Options();
            ProjectProfile.Read(snapshot,restored);
            Checks.Require(restored.Bindings==opt.Bindings && restored.ChasePlay,"portable bindings");
            PersistenceAndFolder(opt);
            foreach(var bad in new[]{"{\"unknown\":\"idle\"}","{\"Single\":\"bad\"}","{\"Single\":{}}",
                "{\"Single\":\"idle\",\"Single\":\"play\"}","{\"Single\":1}"})
                Reject(()=>PetBindings.Validate(bad));

            var original=Import.Bird();
            var pet=original.Copy();
            var strip=FrameSlots.Export(original,"idle");
            FrameSlots.Add(pet,strip,"wink_02");
            Checks.Require(FrameSlots.Sources(pet).Contains("wink_02") && !FrameSlots.Sources(original).Contains("wink_02"),
                "custom source and independent copy");
            FrameSlots.Bind(pet,"click","wink_02");
            FrameSlots.Bind(pet,"groom","wink_02");
            Checks.Require(FrameSlots.Resolved(pet,"click")=="wink_02","resolved strip");
            using(var source=new Clips(strip))
            using(var mapped=new Clips(Import.RenamedZip(pet))){
                foreach(int slot in new[]{3,13})
                    Checks.Require(mapped.Frames(slot)==source.Frames(0) && mapped.Rate(slot)==source.Rate(0),"remap timing");
            }
            FrameSlots.Bind(pet,"click","");
            Checks.Require(FrameSlots.Source(pet,"click")=="" && FrameSlots.Source(pet,"groom")=="wink_02","remove only one mapping");
            string before=pet.Animation;
            Reject(()=>FrameSlots.Add(pet,strip,"WINK_02"));
            Reject(()=>FrameSlots.Add(pet,strip,"../escape"));
            Reject(()=>FrameSlots.Add(pet,strip,"cOn"));
            Reject(()=>FrameSlots.Add(pet,Convert.FromBase64String(original.Animation),"whole"));
            Reject(()=>FrameSlots.Bind(pet,"click","missing"));
            Reject(()=>FrameSlots.Bind(pet,"custom","wink_02"));
            Checks.Require(pet.Animation==before,"failed import leaves project intact");

            // Verify the managed layout and native event entry points together.
            using(var preview=new NativePreview(pet,0)){
                preview.BindEvents(opt.Bindings);
                preview.Input(new[]{new NativePreview.Edge{Flags=1,Time=30},new NativePreview.Edge{Flags=2,Time=50}},2,50,0,0,0);
                preview.Input(null,0,400,0,0,0);
                preview.BindEvents(null);
            }
            Console.WriteLine("PASS project events, local preview, custom strips and portable one-action ZIP");
        }
    }
}
