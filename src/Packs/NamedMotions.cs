using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Web.Script.Serialization;
using Map=System.Collections.Generic.IDictionary<string,object>;

namespace MouseFeat
{
    // A named motion owns a single authored clip, independent of all
    // runtime role slots. Assignment copies keys, never a live reference.
    internal static class NamedMotions
    {
        internal sealed class Entry
        {
            public string Id,Name,Base,Rig;
        }

        const int MaxBytes=64*1024, MaxCount=64;
        static JavaScriptSerializer Json(){return new JavaScriptSerializer{RecursionLimit=8,MaxJsonLength=MaxBytes*2};}
        internal static bool IsCustom(string id)
        {
            Guid key;
            return id!=null && id.StartsWith("custom:",StringComparison.Ordinal) &&
                id.Length==39 && Guid.TryParseExact(id.Substring(7),"N",out key);
        }
        static void CheckSlot(string slot)
        {
            if(!ActionIndex.Slots.Contains(slot))throw new InvalidDataException("请选择已有的猫咪基础动作。");
        }
        static void CheckPet(Pet p)
        {
            if(p.IsMesh || !String.IsNullOrEmpty(p.Animation) || !String.IsNullOrEmpty(p.Image))
                throw new InvalidDataException("自定义关节动作仅适用于 3D 猫。");
        }
        static void CheckName(string name)
        {
            ActionIndex.CheckLabel(name);
            if(String.IsNullOrWhiteSpace(name))throw new InvalidDataException("请给新动作取个名字。");
        }
        static InvalidDataException Invalid()
        {
            return new InvalidDataException("自定义动作库格式无效，请检查版本、编号、名称和关节帧。");
        }
        internal static void Validate(Pet p)
        {
            if(String.IsNullOrEmpty(p.MotionLibrary))return;
            CheckPet(p);
            if(!String.IsNullOrEmpty(p.Profile) && !ProjectProfile.IsModel(p))
                throw new InvalidDataException("自定义动作库需要 3D 猫的动作配置。");
            List(p);
        }

        internal static Entry[] List(Pet p)
        {
            if(String.IsNullOrEmpty(p.MotionLibrary))return new Entry[0];
            CheckPet(p);
            if(Encoding.UTF8.GetByteCount(p.MotionLibrary)>MaxBytes)throw Invalid();
            Map root;
            try{root=Json().DeserializeObject(p.MotionLibrary) as Map;}
            catch(ArgumentException ex){throw new InvalidDataException("无法读取自定义动作库。",ex);}
            catch(InvalidOperationException ex){throw new InvalidDataException("自定义动作库过大或嵌套过深。",ex);}
            if(root==null || root.Count!=2 || Packs.Field<int>(root,"Version")!=1)throw Invalid();
            var rows=Packs.Field<object[]>(root,"Motions");
            if(rows.Length>MaxCount)throw Invalid();
            var ids=new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            var result=new List<Entry>();
            foreach(var row in rows){
                var fields=row as Map;
                if(fields==null || fields.Count!=4)throw Invalid();
                var item=new Entry{Id=Packs.Field<string>(fields,"Id"),Name=Packs.Field<string>(fields,"Name"),
                    Base=Packs.Field<string>(fields,"Base"),Rig=Packs.Field<string>(fields,"Rig")};
                if(!IsCustom(item.Id) || !ids.Add(item.Id) || String.IsNullOrWhiteSpace(item.Rig))throw Invalid();
                CheckName(item.Name);
                // Reject extra clips, scale parameters and invalid numeric
                // values using the same strict reader as the joint editor.
                RigEditor.ReplaceClip("",item.Base,item.Rig);
                result.Add(item);
            }
            if(!String.IsNullOrEmpty(p.ActionBook)){
                foreach(var row in ActionIndex.Parse(p.ActionBook).Actions.Where(a=>a.Custom)){
                    var item=result.FirstOrDefault(m=>m.Id==row.Id);
                    if(item!=null && !String.IsNullOrWhiteSpace(row.Label))item.Name=row.Label;
                }
            }
            return result.ToArray();
        }

        internal static Entry Get(Pet p,string id)
        {
            var result=List(p).FirstOrDefault(x=>x.Id==id);
            if(result==null)throw new InvalidDataException("找不到自定义动作 "+id);
            return result;
        }
        static string Encode(Entry[] motions)
        {
            if(motions.Length==0)return null;
            if(motions.Length>MaxCount)throw new InvalidDataException("最多保存 64 段自定义动作。");
            var json=Json().Serialize(new{Version=1,Motions=motions});
            CheckSize(Encoding.UTF8.GetByteCount(json));
            return json;
        }
        static void CheckSize(int bytes)
        {
            if(bytes>MaxBytes)throw new InvalidDataException("自定义动作库超过 64 KiB，请减少帧或片段。");
        }

        internal static string Clip(string slot,object[] frames)
        {
            CheckSlot(slot);
            string json=Json().Serialize(new{version=1,clips=new Dictionary<string,object>{{slot,frames}}});
            RigEditor.Validate(json);
            return json;
        }
        internal static object[] Frames(string single,string slot)
        {
            if(String.IsNullOrEmpty(single))return new object[0];
            var root=(Map)Json().DeserializeObject(single);
            return Packs.Field<object[]>((Map)root["clips"],slot);
        }
        static string Capture(string slot,string rig)
        {
            CheckSlot(slot);
            var clip=RigEditor.ExportClip(rig,slot);
            if(clip=="")clip=Clip(slot,new object[]{new {},new {}});
            return clip;
        }

        internal static string Add(Pet p,string name,string slot,string rig,string group="extra")
        {
            CheckPet(p);CheckName(name);
            var motions=List(p);
            name=name.Trim();
            string title=name;
            for(int n=2;motions.Any(m=>String.Equals(m.Name,title,StringComparison.OrdinalIgnoreCase));n++){
                string suffix=" ("+n+")";
                int count=Math.Min(name.Length,32-suffix.Length);
                if(Char.IsHighSurrogate(name[count-1]))count--;
                title=name.Substring(0,count)+suffix;
            }
            var entry=new Entry{Id="custom:"+Guid.NewGuid().ToString("N"),Name=title,Base=slot,Rig=Capture(slot,rig)};
            string library=Encode(motions.Concat(new[]{entry}).ToArray());
            var index=ActionIndex.Open(p,true,null);
            index.Actions.Add(new ActionIndex.Item{Id=entry.Id,Label=title,Group=group});
            // Commit only after both independent size and schema checks.
            p.ActionBook=index.Write();
            p.MotionLibrary=library;
            return entry.Id;
        }

        internal static string Use(Pet p,string id,string rig,string slot)
        {
            var entry=Get(p,id);
            var clip=slot==entry.Base?entry.Rig:Clip(slot,Frames(entry.Rig,entry.Base));
            return RigEditor.ReplaceClip(rig??"",slot,clip);
        }

        internal static void Update(Pet p,string id,string rig)
        {
            CheckPet(p);
            if(edit==null || !edit.Matches(p,id))edit=new EditBuffer(p,id);
            edit.Write(p,rig);
        }

        // Joint dragging may publish a draft on every input event. Retain
        // only one validated prefix/suffix pair per editing thread. Immutable
        // string identity invalidates the cache after an undo or label change.
        [ThreadStatic] static EditBuffer edit;
        sealed class EditBuffer
        {
            readonly Entry entry;
            readonly string book,before,after;
            readonly int fixedBytes;
            readonly JavaScriptSerializer json=Json();
            string last;
            internal EditBuffer(Pet p,string id)
            {
                var motions=List(p);
                int index=Array.FindIndex(motions,m=>m.Id==id);
                if(index<0)throw new InvalidDataException("找不到自定义动作 "+id);
                entry=motions[index];
                before="{\"Version\":1,\"Motions\":["+String.Concat(motions.Take(index).Select(m=>json.Serialize(m)+","));
                after=String.Concat(motions.Skip(index+1).Select(m=>","+json.Serialize(m)))+"]}";
                fixedBytes=Encoding.UTF8.GetByteCount(before)+Encoding.UTF8.GetByteCount(after);
                book=p.ActionBook;
                last=p.MotionLibrary;
            }
            internal bool Matches(Pet p,string id)
            {
                return id==entry.Id && Object.ReferenceEquals(book,p.ActionBook) && Object.ReferenceEquals(last,p.MotionLibrary);
            }
            internal void Write(Pet p,string rig)
            {
                string clip=Capture(entry.Base,rig);
                if(clip==entry.Rig)return;
                string value=json.Serialize(new Entry{Id=entry.Id,Name=entry.Name,Base=entry.Base,Rig=clip});
                CheckSize(fixedBytes+Encoding.UTF8.GetByteCount(value));
                p.MotionLibrary=last=before+value+after;
                entry.Rig=clip;
            }
        }
        internal static void Remove(Pet p,string id)
        {
            var motions=List(p);
            if(!motions.Any(m=>m.Id==id))throw new InvalidDataException("找不到自定义动作 "+id);
            string library=Encode(motions.Where(m=>m.Id!=id).ToArray());
            var index=ActionIndex.Open(p,true,null);
            index.Actions.RemoveAll(x=>x.Id==id);
            p.ActionBook=index.Write();
            p.MotionLibrary=library;
        }
    }
}
