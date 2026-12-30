using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using Map=System.Collections.Generic.IDictionary<string,object>;

namespace MouseFeat
{
    // Both the offline parser and the external model produce this same
    // bounded patch. Apply to a draft only, never the live rig.
    internal static class MotionInstructions
    {
        internal static string Create(Pet pet,Map values)
        {
            if(values.Keys.Except(new[]{"Name","Base","Frames","Group"}).Any())
                throw new InvalidDataException("新动作只接受 Name、Base、Frames 和 Group。");
            string name=Packs.Field<string>(values,"Name");
            string slot=values.ContainsKey("Base")?Packs.Field<string>(values,"Base"):"idle";
            string group=values.ContainsKey("Group")?Packs.Field<string>(values,"Group"):"extra";
            var frames=Packs.Field<object[]>(values,"Frames");
            if(frames.Length<2 || frames.Length>16)throw new InvalidDataException("新动作需要 2–16 个关键帧。");
            return NamedMotions.Add(pet,name,slot,NamedMotions.Clip(slot,frames),group);
        }

        internal static Map ReadEdit(object row)
        {
            var edit=row as Map;
            if(edit==null || edit.Keys.Except(new[]{"Action","Frame","Joints","Delta"}).Any() ||
                !(edit.ContainsKey("Delta") || edit.ContainsKey("Joints")))
                throw new InvalidDataException("逐帧调整需要 Action、Frame 和 Joints 或 Delta。");
            return edit;
        }
        static double Angle(object value)
        {
            if(!(value is int || value is long || value is decimal || value is double))
                throw new InvalidDataException("请用数字指定关节角度。");
            double n=Convert.ToDouble(value);
            if(Double.IsNaN(n) || Math.Abs(n)>120)throw new InvalidDataException("调整角度超出允许范围。");
            return n;
        }

        internal static string Adjust(Pet p,Options o,object[] edits,List<string> changes)
        {
            if(edits.Length<1 || edits.Length>80)throw new InvalidDataException("请提供 1–80 项单个动作的逐帧调整。");
            string id=Packs.Field<string>(ReadEdit(edits[0]),"Action");
            var custom=NamedMotions.IsCustom(id)?NamedMotions.Get(p,id):null;
            string slot=custom==null?id:custom.Base;
            if(!ActionIndex.Slots.Contains(slot))throw new InvalidDataException("找不到关节动作 "+id);
            string clip=custom==null?RigEditor.ExportClip(o.CatRig,slot):custom.Rig;
            var frames=NamedMotions.Frames(clip,slot).ToList();
            bool procedural=frames.Count==0;
            var touched=new HashSet<string>();
            var summary=new List<string>();
            foreach(var row in edits){
                var edit=ReadEdit(row);
                if(Packs.Field<string>(edit,"Action")!=id)throw new InvalidDataException("请一次微调一个动作。");
                int frame=Packs.Field<int>(edit,"Frame");
                if(frame<1 || frame>16 || (!procedural && frame>frames.Count))
                    throw new InvalidDataException("帧号应为 1–"+(procedural?16:frames.Count)+"。");
                // Only a procedural slot has no authored timing. Materialize
                // up to the requested frame without stretching existing clips.
                while(frames.Count<frame)frames.Add(new Dictionary<string,object>());
                var current=(Map)frames[frame-1];
                foreach(string field in new[]{"Joints","Delta"}){
                    if(!edit.ContainsKey(field))continue;
                    var patch=Packs.Field<Map>(edit,field);
                    if(patch.Count==0)throw new InvalidDataException("请指定需要调整的关节。");
                    foreach(var pair in patch){
                        if(!touched.Add(frame+":"+pair.Key))throw new InvalidDataException("同一帧的同一关节只能指定一次。");
                        double angle=Angle(pair.Value);
                        if(field=="Delta" && current.ContainsKey(pair.Key))angle+=Angle(current[pair.Key]);
                        current[pair.Key]=angle;
                        var joint=MotionLanguage.Title(pair.Key);
                        summary.Add("第 "+frame+" 帧 "+joint+" "+angle.ToString("0.###")+"°");
                    }
                }
            }
            // One final strict rig parse checks all resulting absolute angles,
            // including relative changes, before publishing any edits.
            string single=NamedMotions.Clip(slot,frames.ToArray());
            if(custom==null)o.CatRig=RigEditor.ReplaceClip(o.CatRig,slot,single);
            else NamedMotions.Update(p,id,single);
            changes.Add((custom==null?slot:custom.Name)+" · "+String.Join("，",summary.Take(5))+
                (summary.Count>5?" 等 "+summary.Count+" 项":""));
            return id;
        }
    }
}
