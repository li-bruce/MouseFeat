using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Web.Script.Serialization;

namespace MouseFeat
{
    // A role has a permanent ID. Changing its title or shelf never
    // renames a source clip or disconnects an existing event.
    internal sealed class ActionIndex
    {
        internal static readonly string[] Groups={"base","rest","random","chase","input","extra"};
        internal static readonly string[] GroupNames={"必备动作","停留动作","随机动作","追赶动作","交互动作","备选库"};
        internal static readonly string[] Core={"idle","walk","click","drag"};
        // Preview commands 15–17 and 21–24 already have transport and gesture roles.
        // Keep one lookup for both directions; rig slot numbers are contiguous, commands aren't.
        internal static readonly string[] FelineSlots={"arch","ball","lick","focus"};
        internal static readonly string[] FelineTitles={"弓背吼叫","玩球","舔毛","注视指针"};
        internal static readonly int[] FelinePreviews={18,19,20,25};
        internal static readonly string[] Slots=Clips.AllStates.Concat(FelineSlots).ToArray();
        internal static readonly string[] Initial={"base","base","chase","base","base","input","input","rest",
            "chase","chase","chase","rest","random","random","random","random","random","random","rest"};
        internal static int PreviewId(int slot)
        {
            int extra=slot-Clips.AllStates.Length;
            return extra<0?slot:FelinePreviews[extra];
        }
        internal sealed class Item
        {
            public string Id, Group, Label;
            internal bool Source {get{return Id.StartsWith("asset:",StringComparison.Ordinal);}}
            internal bool Custom {get{return NamedMotions.IsCustom(Id);}}
            internal bool Required {get{return Core.Contains(Id);}}
            internal int Slot {get{return Array.IndexOf(Slots,Id);}}
            internal int PlayId {get{return PreviewId(Slot);}}
        }
        public int Version=1;
        public List<Item> Actions=new List<Item>();

        internal static ActionIndex Defaults(Pet p,bool model)
        {
            bool cat=!p.IsMesh && String.IsNullOrEmpty(p.Animation) && String.IsNullOrEmpty(p.Image) &&
                (model || (p.Ears=="point" && p.Tail=="curve"));
            var index=new ActionIndex();
            for(int i=0;i<(cat?Slots.Length:Clips.AllStates.Length);i++)
                index.Actions.Add(new Item{Id=Slots[i],Group=Initial[i],Label=""});
            return index;
        }
        internal static ActionIndex Open(Pet p,bool model,IEnumerable<string> sources)
        {
            var result=Defaults(p,model);
            var saved=String.IsNullOrEmpty(p.ActionBook)?null:Parse(p.ActionBook);
            if(model)foreach(var motion in NamedMotions.List(p))
                result.Actions.Add(new Item{Id=motion.Id,Group="extra",Label=motion.Name});
            if(sources!=null)foreach(string name in sources.Distinct(StringComparer.Ordinal)){
                if(!p.IsMesh && Clips.AllStates.Contains(name))continue;
                result.Actions.Add(new Item{Id="asset:"+name,Group="extra",Label=""});
            }
            if(saved!=null)foreach(var item in saved.Actions){
                var row=result.Actions.FirstOrDefault(x=>x.Id==item.Id);
                if(row!=null){
                    row.Group=item.Group;
                    if(!row.Custom || !String.IsNullOrEmpty(item.Label))row.Label=item.Label;
                }
            }
            return result;
        }
        internal static void CheckLabel(string name)
        {
            if(name==null || name.Length>32 || name.Any(char.IsControl))
                throw new InvalidDataException("动作名最多 32 个字符。");
        }
        internal static ActionIndex Parse(string json)
        {
            if(Encoding.UTF8.GetByteCount(json)>65536)throw new InvalidDataException("动作目录超过 64 KiB。");
            Dictionary<string,object> root;
            try {root=new JavaScriptSerializer{RecursionLimit=6}.DeserializeObject(json) as Dictionary<string,object>;}
            catch(ArgumentException ex){throw new InvalidDataException("动作目录 JSON 格式无效。",ex);}
            catch(InvalidOperationException ex){throw new InvalidDataException("动作目录层级或内容无效。",ex);}
            if(root==null || root.Count!=2 || Packs.Field<int>(root,"Version")!=1)
                throw new InvalidDataException("动作目录需要 Version 1 和 Actions。");
            var items=Packs.Field<object[]>(root,"Actions");
            if(items.Length>256)throw new InvalidDataException("动作目录最多 256 项。");
            var ids=new HashSet<string>(StringComparer.Ordinal);
            var result=new ActionIndex();
            foreach(var value in items){
                var row=value as Dictionary<string,object>;
                if(row==null || row.Keys.Except(new[]{"Id","Group","Label"}).Any())throw new InvalidDataException("动作项格式无效。");
                var id=Packs.Field<string>(row,"Id");
                var item=new Item{Id=id,Group=Packs.Field<string>(row,"Group"),
                    Label=row.ContainsKey("Label")?Packs.Field<string>(row,"Label"):""};
                CheckLabel(item.Label);
                if(!ids.Add(id) || (!Slots.Contains(id) && !item.Custom && !(item.Source && id.Length>6 && id.Length<=272 && !id.Any(char.IsControl))))
                    throw new InvalidDataException("重复或未知动作 "+id);
                if(!Groups.Contains(item.Group))throw new InvalidDataException("未知动作分类 "+item.Group);
                result.Actions.Add(item);
            }
            string missing=String.Join("、",Core.Except(ids));
            if(missing.Length!=0)throw new InvalidDataException("缺少必备动作 "+missing);
            return result;
        }
        internal static void ValidateReferences(Pet p,string[] names)
        {
            if(String.IsNullOrEmpty(p.ActionBook))return;
            var motions=NamedMotions.List(p);
            foreach(var row in Parse(p.ActionBook).Actions){
                if(row.Custom && !motions.Any(m=>m.Id==row.Id))
                    throw new InvalidDataException("动作目录引用了不存在的自定义动作 "+row.Id);
                if(row.Source && (names==null || !names.Contains(row.Id.Substring(6))))
                    throw new InvalidDataException("动作目录引用了不存在的片段 "+row.Id.Substring(6));
            }
        }
        internal string Write()
        {
            var text=new JavaScriptSerializer().Serialize(this);
            Parse(text);
            return text;
        }
    }
}
