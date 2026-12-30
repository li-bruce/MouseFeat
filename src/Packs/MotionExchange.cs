using System;
using System.IO;
using System.Linq;
using System.Text;
using System.Web.Script.Serialization;

namespace MouseFeat
{
    // A .motion.json carries one playable role or an unbound source. It
    // contains no model, global gesture preferences, paths or executable code.
    internal static class MotionExchange
    {
        internal const int Limit=17*1024*1024;
        const int FirstWeight=11;
        sealed class Record
        {
            public int Version=1,Weight=-1;
            public string Id,Group,Label,Kind,Source,Events="",Data="";
        }

        static InvalidDataException Invalid()
        {
            return new InvalidDataException("动作文件的类型、片段、权重或事件与当前作品不匹配。");
        }
        static void Check(Record r)
        {
            int slot=Array.IndexOf(ActionIndex.Slots,r.Id);
            if(r.Version!=1 || !ActionIndex.Groups.Contains(r.Group) ||
                String.IsNullOrEmpty(r.Source) || r.Source.Length>256 || r.Source.Any(char.IsControl) ||
                (slot<0 && r.Id!="asset:"+r.Source && !(r.Kind=="named-rig" && NamedMotions.IsCustom(r.Id))) ||
                (slot<FirstWeight?r.Weight!=-1:r.Weight<0 || r.Weight>10))throw Invalid();
            ActionIndex.CheckLabel(r.Label);
            if(r.Events.Length>0){
                if(r.Events.Length>128 || !PetBindings.Codes.Contains(r.Id))throw Invalid();
                var events=r.Events.Split(',');
                if(events.Distinct().Count()!=events.Length || events.Except(PetBindings.Keys).Any())throw Invalid();
            }
            switch(r.Kind){
                case "named-rig":
                    if(!NamedMotions.IsCustom(r.Id) || String.IsNullOrWhiteSpace(r.Label) || r.Data.Length==0)
                        throw Invalid();
                    // Named clips are unbound assets. Only one authored slot
                    // is allowed, without global rig proportions or bindings.
                    RigEditor.ReplaceClip("",r.Source,r.Data);
                    break;
                case "rig":
                    if(slot<0 || r.Id!=r.Source || r.Data.Length==0)throw Invalid();
                    break;
                case "builtin":
                    if(slot<0 || r.Id!=r.Source || r.Data!="")throw Invalid();
                    break;
                case "frames":
                    if(slot>=Clips.AllStates.Length || !FrameSlots.Valid(r.Source) ||
                        (slot<0 && Clips.AllStates.Contains(r.Source)) || r.Data.Length==0 ||
                        r.Data.Length>16*1024*1024)throw Invalid();
                    break;
                case "glb-reference":
                    if(slot>=Clips.AllStates.Length || r.Data!="")throw Invalid();
                    break;
                default:throw Invalid();
            }
        }

        // Keep this order in sync with native/src/glb/animation.rs::resolve.
        // An implicit fallback must be frozen by name to survive a remapping.
        static string ResolveMesh(string[] clips,int slot)
        {
            int[] order;
            switch(slot){
                case 1:case 4:order=new[]{1,2,8,9,4};break;
                case 2:case 8:order=new[]{2,8,1,9,4};break;
                case 9:order=new[]{8,2,1,4};break;
                default:order=new int[0];break;
            }
            var name=clips[slot];
            foreach(int i in order)if(String.IsNullOrEmpty(name))name=clips[i];
            if(String.IsNullOrEmpty(name))name=clips[0];
            if(String.IsNullOrEmpty(name))throw new InvalidDataException("请先为这个场景绑定 GLB 动画。");
            return name;
        }

        internal static string MeshSource(Pet pet,ActionIndex.Item item)
        {
            return item.Source?item.Id.Substring(6):ResolveMesh(MeshAsset.Bindings.Read(pet.Mapping).Clips,item.Slot);
        }
        internal static string Export(Pet pet,Options opt,ActionIndex.Item item)
        {
            int slot=item.Slot;
            var r=new Record{Id=item.Id,Label=item.Label??"",Group=item.Group,Kind="builtin",
                Source=item.Source?item.Id.Substring(6):item.Id};
            if(slot>=FirstWeight)r.Weight=ActivityPolicy.Weights(opt)[slot-FirstWeight];
            r.Events=String.Join(",",PetBindings.Read(opt.Bindings).Where(p=>p.Value==item.Id).Select(p=>p.Key));
            if(item.Custom){
                if(!opt.Cat3D)throw Invalid();
                var motion=NamedMotions.Get(pet,item.Id);
                r.Kind="named-rig";r.Source=motion.Base;r.Data=motion.Rig;
                if(String.IsNullOrWhiteSpace(r.Label))r.Label=motion.Name;
            }else if(pet.IsMesh){
                r.Kind="glb-reference";
                r.Source=MeshSource(pet,item);
            }else if(!String.IsNullOrEmpty(pet.Animation)){
                r.Kind="frames";
                if(!item.Source)r.Source=FrameSlots.Resolved(pet,item.Id);
                r.Data=Convert.ToBase64String(FrameSlots.Export(pet,r.Source));
            }else if(opt.Cat3D && slot>=0){
                r.Data=RigEditor.ExportClip(opt.CatRig,r.Id);
                if(r.Data!="")r.Kind="rig";
            }
            Check(r);
            var json=new JavaScriptSerializer{MaxJsonLength=Limit}.Serialize(r);
            if(Encoding.UTF8.GetByteCount(json)>Limit)throw Invalid();
            return json;
        }

        static Record Read(string json)
        {
            if(String.IsNullOrEmpty(json) || Encoding.UTF8.GetByteCount(json)>Limit)throw Invalid();
            var map=Packs.ObjectMap(json,typeof(Record));
            var r=new Record{Version=Packs.Field<int>(map,"Version"),Weight=Packs.Field<int>(map,"Weight"),
                Id=Packs.Field<string>(map,"Id"),Group=Packs.Field<string>(map,"Group"),
                Label=Packs.Field<string>(map,"Label"),Kind=Packs.Field<string>(map,"Kind"),
                Source=Packs.Field<string>(map,"Source"),Events=Packs.Field<string>(map,"Events"),
                Data=Packs.Field<string>(map,"Data")};
            Check(r);
            return r;
        }

        // Keep the physical strip independent of every other role, including
        // slots which currently inherit a different fallback.
        static string AddStrip(Pet pet,Record r)
        {
            var used=FrameSlots.Sources(pet).Concat(Clips.AllStates);
            var name=r.Source;
            for(int n=2;used.Contains(name,StringComparer.OrdinalIgnoreCase);n++){
                var suffix="_"+n;
                name=r.Source.Substring(0,Math.Min(48-suffix.Length,r.Source.Length))+suffix;
            }
            byte[] data;
            try{data=Convert.FromBase64String(r.Data);}
            catch(FormatException ex){throw new InvalidDataException("帧条编码无效。",ex);}
            FrameSlots.Add(pet,data,name);
            return name;
        }

        static void SetWeight(Options opt,string id,int weight)
        {
            switch(id){
                case "look":opt.LookWeight=weight;break;
                case "stretch":opt.StretchWeight=weight;break;
                case "groom":opt.GroomWeight=weight;break;
                case "play":opt.PlayWeight=weight;break;
                case "arch":opt.ArchWeight=weight;break;
                case "ball":opt.BallWeight=weight;break;
                case "lick":opt.LickWeight=weight;break;
            }
        }

        internal static string Import(Pet pet,Options opt,string json)
        {
            // Work on copies until the payload, target catalog, and event
            // overrides have all passed validation, including size limits.
            var r=Read(json);
            var next=pet.Copy();
            var settings=opt.Copy();
            int slot=Array.IndexOf(ActionIndex.Slots,r.Id);
            string id=r.Id;
            string[] sources=null;
            if(r.Kind=="named-rig"){
                if(!settings.Cat3D)throw Invalid();
                // A fresh ID and display suffix keep an imported duplicate
                // independent from the original and its existing role copies.
                id=NamedMotions.Add(next,r.Label,r.Source,r.Data,r.Group);
            }else if(next.IsMesh){
                if(r.Kind!="glb-reference")throw Invalid();
                using(var view=new NativePreview(next,0)){
                    sources=view.Catalog.Names;
                    if(!sources.Contains(r.Source))throw new InvalidDataException("目标 GLB 缺少同名动画 "+r.Source+"。");
                    if(slot>=0){
                        var map=MeshAsset.Bindings.Read(next.Mapping);
                        map.Clips[slot]=r.Source;
                        next.Mapping=map.Write();
                        view.BindMesh(next.Mapping);
                    }
                }
            }else if(!String.IsNullOrEmpty(next.Animation)){
                if(r.Kind!="frames")throw Invalid();
                string strip=AddStrip(next,r);
                if(slot<0)id="asset:"+strip;
                else FrameSlots.Bind(next,id,strip);
                sources=FrameSlots.Sources(next);
            }else{
                if(r.Kind!="builtin" && !(r.Kind=="rig" && settings.Cat3D))throw Invalid();
                if(settings.Cat3D && slot>=0)
                    settings.CatRig=RigEditor.ReplaceClip(settings.CatRig,id,r.Data);
            }
            var index=ActionIndex.Open(next,settings.Cat3D,sources);
            var item=index.Actions.FirstOrDefault(a=>a.Id==id);
            if(item==null)throw Invalid();
            item.Group=r.Group;
            if(!item.Custom)item.Label=r.Label;
            next.ActionBook=index.Write();
            if(r.Events.Length>0)foreach(var key in r.Events.Split(','))PetBindings.Set(settings,key,id);
            SetWeight(settings,id,r.Weight);
            Packs.ValidateSceneSettings(settings);
            pet.ActionBook=next.ActionBook;
            pet.MotionLibrary=next.MotionLibrary;
            pet.Mapping=next.Mapping;
            pet.Animation=next.Animation;
            opt.CatRig=settings.CatRig;
            opt.Bindings=settings.Bindings;
            ActivityPolicy.Copy(opt,settings);
            return id;
        }
    }
}
