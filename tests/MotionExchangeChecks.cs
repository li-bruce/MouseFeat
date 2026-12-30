using System;
using System.IO;
using System.Linq;

namespace MouseFeat
{
    internal static class MotionExchangeChecks
    {
        static void Reject(Pet p,Options o,string file)
        {
            var pet=p.Copy();
            var opt=o.Copy();
            try{MotionExchange.Import(p,o,file);}
            catch(InvalidDataException){
                Checks.Require(p.ActionBook==pet.ActionBook && p.Animation==pet.Animation && p.Mapping==pet.Mapping &&
                    o.CatRig==opt.CatRig && o.Bindings==opt.Bindings && ActivityPolicy.Weights(opt).SequenceEqual(ActivityPolicy.Weights(o)),
                    "invalid motion changed the draft");
                return;
            }
            throw new Exception("invalid motion accepted");
        }

        internal static void Run()
        {
            var cat=Packs.BuiltIns()[0];
            var opt=new Options{Cat3D=true,GroomWeight=8,
                CatRig="{\"version\":1,\"body\":1.2,\"clips\":{\"walk\":[{\"head\":9}],\"groom\":[{\"sway\":-5.5},{}]}}"};
            PetBindings.Set(opt,"Single","groom");
            PetBindings.Set(opt,"Double","groom");
            PetBindings.Set(opt,"Right","idle");
            var item=ActionIndex.Open(cat,true,null).Actions.Single(a=>a.Id=="groom");
            item.Group="rest";item.Label="收爪";
            string file=MotionExchange.Export(cat,opt,item);
            var target=new Options{Cat3D=true,CatRig="{\"version\":1,\"legs\":1.1,\"clips\":{\"idle\":[{}]}}"};
            PetBindings.Set(target,"Right","jump");
            Checks.Require(MotionExchange.Import(cat,target,file)=="groom","selected motion imported");
            var result=ActionIndex.Open(cat,true,null).Actions.Single(a=>a.Id=="groom");
            Checks.Require(result.Group=="rest" && result.Label=="收爪" && target.GroomWeight==8 &&
                PetBindings.Get(target,"Single")=="groom" && PetBindings.Get(target,"Double")=="groom" &&
                PetBindings.Get(target,"Right")=="jump" && target.CatRig.Contains("\"legs\":1.1") &&
                target.CatRig.Contains("-5.5") && !target.CatRig.Contains("walk") &&
                RigEditor.FrameCounts(target.CatRig).Sum()==3,"isolated rig, category, weight and gesture transfer");
            Reject(cat,target,file.Replace("-5.5","61"));
            Reject(cat,target,file.Replace("Single","Right,Right"));
            Reject(cat,target,file.Replace("\"Weight\":8","\"Weight\":11"));
            Reject(cat,target,file.Replace("\"Version\":1","\"Version\":1,\"Version\":1"));
            Reject(cat,new Options(),file);

            var run=ActionIndex.Defaults(cat,true).Actions.Single(a=>a.Id=="run");
            MotionExchange.Import(cat,target,MotionExchange.Export(cat,opt,run));
            Checks.Require(target.CatRig.Contains("\"run\":[{\"head\":9}]") && !target.CatRig.Contains("walk"),
                "inherited rig resolved to selected slot");
            MotionExchange.Import(cat,target,MotionExchange.Export(cat,new Options(),run));
            Checks.Require(!target.CatRig.Contains("run") && target.CatRig.Contains("groom"),"procedural motion restored");
            opt.FocusWeight=7;
            PetBindings.Set(opt,"Right","focus");
            foreach(string keyName in new[]{"arch","ball","lick","focus"}){
                var extraCat=ActionIndex.Defaults(cat,true).Actions.Single(a=>a.Id==keyName);
                opt.CatRig="{\"version\":1,\"clips\":{\""+keyName+"\":[{\"front\":7},{}]}}";
                string transfer=MotionExchange.Export(cat,opt,extraCat);
                Checks.Require(MotionExchange.Import(cat,target,transfer)==keyName &&
                    RigEditor.ExportClip(target.CatRig,keyName)==RigEditor.ExportClip(opt.CatRig,keyName) &&
                    target.CatRig.Contains("groom"),"extra feline motion roundtrip "+keyName);
                Reject(cat,new Options(),transfer);
            }
            Checks.Require(target.FocusWeight==7 && PetBindings.Get(target,"Right")=="focus" &&
                ActionIndex.Open(cat,true,null).Actions.Single(a=>a.Id=="focus").Group=="rest",
                "focus roundtrip keeps the independent weight, event and rest group");

            var sprite=Packs.BuiltIns()[0];
            sprite.Animation=Convert.ToBase64String(Import.Resource("kit/examples/ink-cat-2d.zip"));
            opt=new Options();
            var frame=MotionExchange.Export(sprite,opt,run);
            int before=FrameSlots.Sources(sprite).Length;
            string walk=FrameSlots.Resolved(sprite,"walk");
            Checks.Require(MotionExchange.Import(sprite,opt,frame)=="run" &&
                FrameSlots.Sources(sprite).Length==before+1 && FrameSlots.Resolved(sprite,"walk")==walk,
                "single-strip collision preserves existing strips");
            string key="asset:"+FrameSlots.Resolved(sprite,"run");
            var strip=ActionIndex.Open(sprite,false,FrameSlots.Sources(sprite)).Actions.Single(a=>a.Id==key);
            string extra=MotionExchange.Import(sprite,opt,MotionExchange.Export(sprite,opt,strip));
            Checks.Require(extra.StartsWith("asset:") && extra!=key && key=="asset:"+FrameSlots.Resolved(sprite,"run"),
                "unbound strips remain unbound");
            Reject(sprite,opt,file);

            var dog=MeshAsset.Import(Import.Resource("kit/examples/dog/dog.glb"),"Pup");
            var reference=MotionExchange.Export(dog,opt,run);
            var map=MeshAsset.Bindings.Read(dog.Mapping);
            var name=map.Clips[2];
            map.Clips[2]=map.Clips[0];dog.Mapping=map.Write();
            Reject(dog,opt,reference.Replace(name,"MissingClip"));
            Checks.Require(reference.Length<1024 && MotionExchange.Import(dog,opt,reference)=="run" &&
                MeshAsset.Bindings.Read(dog.Mapping).Clips[2]==name,"GLB imports only a named reference");
            Reject(dog,opt,frame);
            Console.WriteLine("PASS individual rig, procedural, sprite and GLB motion exchange");
        }
    }
}
