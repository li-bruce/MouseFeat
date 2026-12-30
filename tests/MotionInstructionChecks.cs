using System;
using System.IO;
using System.Linq;
using Map=System.Collections.Generic.IDictionary<string,object>;

namespace MouseFeat
{
    internal static class MotionInstructionChecks
    {
        static readonly string[] None=new string[0];
        static void Reject(Action change)
        {
            try{change();}
            catch(InvalidDataException){return;}
            throw new Exception("invalid motion command accepted");
        }
        static DesignPatch.Result Local(Pet p,Options o,string text,string slot)
        {
            return DesignPatch.Parse(p,o,None,DesignPatch.Offline(p,o,text,slot),slot,text);
        }
        static Map Frame(string rig,string slot,int index)
        {
            return (Map)NamedMotions.Frames(RigEditor.ExportClip(rig,slot),slot)[index-1];
        }
        static void Check(bool ok,string why){Checks.Require(ok,why);}

        internal static void Run()
        {
            const string raw="{\"version\":1,\"body\":1.12,\"clips\":{\"walk\":[{\"front\":1},"+
                "{\"head\":3,\"back\":7.25,\"sway\":8},{\"head\":-8}],\"sleep\":[{\"spine\":-2}]}}";
            var pet=Packs.BuiltIns()[0];
            var opt=new Options{Cat3D=true,CatRig=raw};
            const string first="第2帧抬头5度，尾巴向左15度";
            var proposal=Local(pet,opt,first,"run");
            string rig=proposal.Options.CatRig;
            var frame=Frame(rig,"run",2);
            Check(Convert.ToDouble(frame["head"])==5 && Convert.ToDouble(frame["sway"])==-15 &&
                Convert.ToDouble(frame["back"])==7.25 && Convert.ToDouble(Frame(rig,"run",1)["front"])==1 &&
                Convert.ToDouble(Frame(rig,"run",3)["head"])==-8,"frame-local joint edits retain other joints and keys");
            Check(proposal.Preview=="run" && raw==opt.CatRig && rig.Contains("1.12") &&
                RigEditor.ExportClip(rig,"walk")==RigEditor.ExportClip(raw,"walk") &&
                RigEditor.ExportClip(rig,"sleep")==RigEditor.ExportClip(raw,"sleep"),"materialize inherited frames only on target");
            var relative=Local(pet,proposal.Options,"第二帧再抬头3度，尾巴再向右摆5度；第三帧前腿+4度","run");
            frame=Frame(relative.Options.CatRig,"run",2);
            Check(Convert.ToDouble(frame["head"])==8 && Convert.ToDouble(frame["sway"])==-10 &&
                Convert.ToDouble(Frame(relative.Options.CatRig,"run",3)["front"])==4,"relative commands and multiple frame numbers");
            var empty=Local(pet,opt,"第2帧低头7度，躯干设为-3度","");
            Check(RigEditor.FrameCounts(empty.Options.CatRig)[0]==2 &&
                Convert.ToDouble(Frame(empty.Options.CatRig,"idle",2)["head"])==-7,"materialize procedural control frames");
            Reject(()=>Local(pet,opt,"第4帧抬头1度","walk"));
            Reject(()=>Local(pet,opt,"第2帧再抬头30度","walk"));
            Reject(()=>Local(pet,opt,"第2帧抬头5度，唱歌","walk"));
            Reject(()=>Local(pet,new Options(),"新动作 摇尾巴",""));
            Reject(()=>DesignPatch.Parse(pet,opt,None,"{\"Clips\":{\"walk\":[{}]}}","walk",first));
            Reject(()=>DesignPatch.Parse(pet,opt,None,DesignPatch.Offline(pet,opt,first,"run"),"walk",first));
            Reject(()=>DesignPatch.Parse(pet,opt,None,DesignPatch.Offline(pet,opt,"第1帧抬头5度","walk"),"walk",first));
            Reject(()=>DesignPatch.Parse(pet,opt,None,DesignPatch.Offline(pet,opt,"第2帧前腿5度","walk"),"walk",first));
            Reject(()=>DesignPatch.Parse(pet,opt,None,"{\"FrameEdits\":[{\"Action\":\"walk\",\"Frame\":1,\"Joints\":{\"head\":2},\"Delta\":{\"head\":1}}]}"));
            Reject(()=>DesignPatch.Parse(pet,opt,None,"{\"NewAction\":{\"Name\":\"坏样本\",\"Frames\":[{},{\"head\":31}]}}"));
            Reject(()=>DesignPatch.Parse(pet,opt,None,"{\"NewAction\":{\"Name\":\"坏样本\",\"Frames\":[{},{}],\"Path\":\"ignored\"}}"));

            var nod=Local(pet,opt,"生成一个点头动作","idle");
            foreach(string preset in new[]{"摇尾巴","挥爪","探爪","鞠躬","伸懒腰"}){
                var created=Local(pet,opt,"新动作 "+preset,"");
                Check(NamedMotions.Get(created.Pet,created.Preview).Name==preset,"offline preset "+preset);
            }
            Reject(()=>DesignPatch.Parse(pet,opt,None,"{\"Clips\":{\"walk\":[{}]}}","walk","生成一个点头动作"));
            var id=nod.Preview;
            var named=NamedMotions.Get(nod.Pet,id);
            Check(named.Name=="点头" && named.Base=="idle" && NamedMotions.IsCustom(id) &&
                String.IsNullOrEmpty(pet.MotionLibrary) && nod.Options.CatRig==raw,"new motion is autonomous");
            var list=ActionIndex.Open(nod.Pet,true,None);
            var row=list.Actions.Single(x=>x.Id==id);
            Check(row.Custom && !row.Source && row.Group=="extra" && row.Label=="点头","custom entry appears in list");
            row.Label="轻轻点头";row.Group="rest";nod.Pet.ActionBook=list.Write();
            var next=Local(nod.Pet,opt,"第2帧再抬头2度",id);
            var item=NamedMotions.Get(next.Pet,id);
            Check(item.Name=="轻轻点头" && next.Preview==id && item.Rig!=named.Rig &&
                NamedMotions.Get(nod.Pet,id).Rig==named.Rig && opt.CatRig==next.Options.CatRig,
                "renamed custom motion edits by ID without touching earlier draft");
            var reused=NamedMotions.Use(next.Pet,id,raw,"click");
            Check(Convert.ToDouble(Frame(reused,"click",2)["head"])==8 && reused.Contains("1.12") &&
                RigEditor.ExportClip(reused,"walk")==RigEditor.ExportClip(raw,"walk"),"copy keys to another role");
            using(var preview=new NativePreview(pet,0))preview.Rig(reused);
            var motion=ActionIndex.Open(next.Pet,true,None).Actions.Single(x=>x.Id==id);
            string packet=MotionExchange.Export(next.Pet,opt,motion);
            var target=pet.Copy();
            var settings=new Options{Cat3D=true,CatRig=reused};
            string imported=MotionExchange.Import(target,settings,packet);
            var entry=NamedMotions.Get(target,imported);
            Check(imported!=id && entry.Name==motion.Label && entry.Rig==item.Rig &&
                ActionIndex.Open(target,true,None).Actions.Single(m=>m.Id==imported).Group=="rest" &&
                settings.CatRig==reused,"named motion export and import retain name, grouping and keys without binding");
            string second=MotionExchange.Import(target,settings,packet);
            Check(imported!=second && NamedMotions.Get(target,second).Name=="轻轻点头 (2)" &&
                NamedMotions.Get(target,imported).Rig==item.Rig,"repeat imports never overwrite named motions");
            string library=target.MotionLibrary,book=target.ActionBook;
            Reject(()=>MotionExchange.Import(target,new Options(),packet));
            Reject(()=>MotionExchange.Import(target,settings,packet.Replace("\"Source\":\"idle\"","\"Source\":\"run\"")));
            Reject(()=>MotionExchange.Import(target,settings,packet.Replace("\"Events\":\"\"","\"Events\":\"Single\"")));
            Reject(()=>MotionExchange.Import(target,settings,packet.Replace("\\\"head\\\":8","\\\"head\\\":65")));
            Check(target.MotionLibrary==library && target.ActionBook==book && settings.CatRig==reused,
                "rejected packets preserve the complete draft");

            var tail=Local(next.Pet,opt,"新动作 摇尾巴","");
            var duplicate=Local(tail.Pet,opt,"新动作 摇尾巴","");
            Check(tail.Preview!=duplicate.Preview && NamedMotions.List(duplicate.Pet).Length==3 &&
                NamedMotions.Get(duplicate.Pet,duplicate.Preview).Name=="摇尾巴 (2)","repeated names append independent entries");
            string blank=NamedMotions.Add(duplicate.Pet,"空白动作","idle","");
            Check(NamedMotions.Frames(NamedMotions.Get(duplicate.Pet,blank).Rig,"idle").Length==2,"empty motion starts with two frames");
            NamedMotions.Remove(duplicate.Pet,blank);
            Check(NamedMotions.List(duplicate.Pet).Length==3,"remove one named entry");
            var dragging=duplicate.Pet.Copy();
            string other=NamedMotions.Get(dragging,duplicate.Preview).Rig;
            foreach(int degrees in new[]{6,12,19}){
                NamedMotions.Update(dragging,tail.Preview,"{\"version\":1,\"clips\":{\"idle\":[{\"sway\":"+degrees+"},{}]}}");
                Check(Convert.ToInt32(Frame(NamedMotions.Get(dragging,tail.Preview).Rig,"idle",1)["sway"])==degrees,
                    "dragging publishes a new independent key");
            }
            Check(NamedMotions.Get(dragging,id).Rig==item.Rig && NamedMotions.Get(dragging,duplicate.Preview).Rig==other,
                "other named motion data survives continuous editing");
            var changed=dragging.MotionLibrary;
            Reject(()=>NamedMotions.Update(dragging,tail.Preview,"{\"version\":1,\"clips\":{\"idle\":[{\"head\":64}]}}"));
            Check(dragging.MotionLibrary==changed,"invalid drag does not mutate a saved clip");
            var rename=ActionIndex.Open(dragging,true,None);
            rename.Actions.Single(m=>m.Id==tail.Preview).Label="短尾";
            dragging.ActionBook=rename.Write();
            NamedMotions.Update(dragging,tail.Preview,"");
            Check(NamedMotions.Get(dragging,tail.Preview).Name=="短尾","renaming invalidates the edit cache");
            string prompt=DesignPatch.Prompt(duplicate.Pet,opt,None,first,id);
            Check(prompt.Contains("FrameEdits") && prompt.Contains("Delta") && prompt.Contains("NewAction") &&
                prompt.Contains(id) && prompt.Contains("轻轻点头"),"prompt includes current named motion context");

            string file=Path.Combine(Path.GetTempPath(),Guid.NewGuid().ToString("N")+".pet.json");
            try{
                var portable=ProjectProfile.Snapshot(duplicate.Pet,opt,"测试作品");
                Packs.Export(portable,file);
                var loaded=Packs.Read(file);
                var index=ActionIndex.Open(loaded,true,None);
                Check(index.Actions.Single(x=>x.Id==id).Group=="rest" && NamedMotions.Get(loaded,id).Rig==item.Rig,
                    "portable motion library, rename and group round trip");
                loaded.MotionLibrary=null;
                Reject(()=>Packs.Export(loaded,file));
                loaded.MotionLibrary=portable.MotionLibrary.Replace("custom:","forged:");
                Reject(()=>Packs.Export(loaded,file));
                Check(Packs.Read(file).MotionLibrary==portable.MotionLibrary,"failed save never replaces valid library");
            }finally{if(File.Exists(file))File.Delete(file);}
            Console.WriteLine("PASS offline Chinese motion instructions, scoped frame edits, independent named clips and portability");
        }
    }
}
