using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using System.Web.Script.Serialization;
using Map=System.Collections.Generic.IDictionary<string,object>;

namespace MouseFeat
{
    // A deliberately small, offline command language. Do not guess at
    // unsupported clauses or silently apply only half of a request.
    internal static class MotionLanguage
    {
        static readonly Regex Frame=new Regex(@"第(?<n>[0-9]{1,3}|[一二三四五六七八九十]{1,3})帧");
        static readonly Regex Create=new Regex(@"^(?:请)?(?:帮我)?(?:新动作|(?:生成|新建|创建|新增|添加)(?:一个|一段|个|段)?(?:新的?|自定义)?(?:动作)?)[：:]?(?:名为|叫做|叫)?(?<name>.+?)(?:的?动作)?$");
        static readonly Regex Joint=new Regex(
            @"^(?:把|将)?(?<rel>再|继续|额外|相对)?"+
            @"(?<bone>抬头|低头|头部|头|前腿|前爪|后腿|后爪|尾巴|尾部|摆尾|仰身|躯干|脊柱|脊背|身体|head|sway|front|back|spine)"+
            @"(?<rel>再|继续|额外|相对)?(?<dir>[向往]?[左右前后上下](?:摆动|摆|移|伸|抬|压)?|上抬|下压|抬高|抬起|放低|降低|前伸|后收)?"+
            @"(?<rel>再|继续|额外|相对)?(?<op>增加|减少|加|减|调整到|改为|设为|设置为|调到|到|为|=)?"+
            @"(?<amount>[+-]?[0-9]{1,3}(?:\.[0-9]{1,4})?)(?:度|°)?$",RegexOptions.IgnoreCase|RegexOptions.CultureInvariant);
        static string Clean(string text)
        {
            if(String.IsNullOrWhiteSpace(text) || text.Length>3000)throw Hint();
            return Regex.Replace(text,@"\s+","").TrimEnd('。','！','!','.').Replace('＋','+').Replace('－','-');
        }
        static InvalidDataException Hint()
        {
            return new InvalidDataException("试试「第2帧抬头5度，尾巴向左15度」或「新动作 点头」。");
        }
        static int Number(Match match)
        {
            string value=match.Groups["n"].Value;
            int frame;
            if(!Int32.TryParse(value,out frame))
                frame=Array.IndexOf(new[]{"","一","二","三","四","五","六","七","八","九","十","十一","十二","十三","十四","十五","十六"},value);
            if(frame<1 || frame>16)throw new InvalidDataException("帧号应为 1–16。");
            return frame;
        }
        internal static string Title(string key)
        {
            switch(key){
                case "head":return "抬头";
                case "spine":return "仰身";
                case "front":return "前腿";
                case "back":return "后腿";
                case "sway":return "摆尾";
                default:throw new InvalidDataException("未知关节 "+key);
            }
        }
        static string Key(string name)
        {
            switch(name){
                case "抬头":case "低头":case "头部":case "头":return "head";
                case "仰身":case "躯干":case "脊柱":case "脊背":case "身体":return "spine";
                case "尾巴":case "尾部":case "摆尾":return "sway";
                case "前腿":case "前爪":return "front";
                case "后腿":case "后爪":return "back";
                default:return name.ToLowerInvariant();
            }
        }

        static void ReadJoint(string clause,Map set,Map delta)
        {
            var match=Joint.Match(clause);
            if(!match.Success)throw Hint();
            string bone=match.Groups["bone"].Value,key=Key(bone);
            string op=match.Groups["op"].Value,dir=match.Groups["dir"].Value;
            string value=match.Groups["amount"].Value;
            bool signed=value[0]=='+' || value[0]=='-';
            bool subtract=op=="减少" || op=="减";
            bool relative=match.Groups["rel"].Success || op=="增加" || op=="加" || subtract || (signed && op=="");
            if(set.ContainsKey(key) || delta.ContainsKey(key))throw new InvalidDataException("请只指定一次"+Title(key)+"。");
            if((key!="sway" && Regex.IsMatch(dir,"[左右]")) || (key=="sway" && Regex.IsMatch(dir,"[上下前后]")))throw Hint();
            decimal n=Decimal.Parse(value,CultureInfo.InvariantCulture);
            if(subtract || bone=="低头" || Regex.IsMatch(dir,"[左下后低]"))n=-Math.Abs(n);
            (relative?delta:set)[key]=n;
        }
        static Map[] FrameRows(string text,string slot)
        {
            var matches=Frame.Matches(text);
            if(matches.Count==0 || matches.Count>16 ||
                !Regex.IsMatch(text.Substring(0,matches[0].Index),@"^(?:请)?(?:帮我)?(?:只)?(?:修改|调整|微调|把|将)?$"))throw Hint();
            var rows=new List<Map>();
            for(int i=0;i<matches.Count;i++){
                int start=matches[i].Index+matches[i].Length;
                int end=i+1<matches.Count?matches[i+1].Index:text.Length;
                var part=text.Substring(start,end-start).Trim('，',',','、','；',';','。','：',':','的');
                var set=new Dictionary<string,object>();
                var delta=new Dictionary<string,object>();
                foreach(string clause in Regex.Split(part,@"[，,、；;。]|以及|同时|并且|然后|和"))ReadJoint(clause,set,delta);
                var edit=new Dictionary<string,object>{{"Action",String.IsNullOrEmpty(slot)?"idle":slot},{"Frame",Number(matches[i])}};
                if(set.Count>0)edit["Joints"]=set;
                if(delta.Count>0)edit["Delta"]=delta;
                rows.Add(edit);
            }
            return rows.ToArray();
        }

        // Authored offsets loop with the engine's smooth interpolation. Leave
        // the end sample distinct from the first to avoid a duplicated pause.
        static object[] Template(string name)
        {
            switch(name){
                case "点头":case "点点头":
                    return new object[]{new{head=3},new{head=6},new{head=-4,spine=-2},new{head=-13,spine=-4},
                        new{head=-8,spine=-3},new{head=1,spine=-1},new{head=5},new{head=4}};
                case "摇尾巴":case "摇尾":case "摆尾巴":case "摆尾":
                    return new object[]{new{sway=0},new{sway=23},new{sway=35,spine=1},new{sway=25},
                        new{sway=2},new{sway=-21},new{sway=-34,spine=1},new{sway=-24}};
                case "挥爪":case "挥手":case "招手":case "打招呼":
                    return new object[]{new{front=0},new{front=14,spine=3},new{front=29,spine=6,head=5},
                        new{front=18,spine=5},new{front=32,spine=6,head=3},new{front=14,spine=2},new{front=3}};
                case "探爪":case "伸爪":
                    return new object[]{new{front=0},new{front=-3,back=-5,head=-3},new{front=8,back=-8,head=-5},
                        new{front=24,back=-9,spine=-4},new{front=27,back=-8,spine=-4},new{front=6,head=4},new{front=1}};
                case "鞠躬":case "行礼":
                    return new object[]{new{head=1},new{head=-5,spine=-3},new{head=-14,spine=-8,front=10},
                        new{head=-19,spine=-12,front=16},new{head=-17,spine=-10,front=14},new{head=-6,spine=-4,front=6},new{head=2}};
                case "伸懒腰":case "伸展":
                    return new object[]{new{spine=0},new{spine=-4,front=12},new{spine=-10,front=25,back=-7},
                        new{head=9,spine=-13,front=32,back=-10},new{head=12,spine=-12,front=31,back=-11},
                        new{head=5,spine=-8,front=19,back=-8},new{spine=-3,front=6}};
                default:throw new InvalidDataException("本地可生成点头、摇尾巴、挥爪、探爪、鞠躬或伸懒腰。");
            }
        }
        internal static string Offline(Pet p,string goal,string slot)
        {
            var json=new JavaScriptSerializer();
            string text=Clean(goal);
            var create=Create.Match(text);
            if(create.Success){
                string name=create.Groups["name"].Value.Trim('“','”','「','」','"','《','》');
                string basis=NamedMotions.IsCustom(slot)?NamedMotions.Get(p,slot).Base:String.IsNullOrEmpty(slot)?"idle":slot;
                if(!ActionIndex.Slots.Contains(basis))throw Hint();
                return json.Serialize(new {NewAction=new{Name=name,Base=basis,Group="extra",Frames=Template(name)}});
            }
            return json.Serialize(new {FrameEdits=FrameRows(text,slot)});
        }

        static IEnumerable<string> Keys(Map edit)
        {
            foreach(string field in new[]{"Joints","Delta"})
                if(edit.ContainsKey(field))foreach(var key in Packs.Field<Map>(edit,field).Keys)yield return key;
        }

        // A model may answer a frame-only request with a complete replacement.
        // Reject that before preview. For simple commands we also know exactly
        // which joints are in scope, even if the remote answer adds others.
        internal static void Guard(Map fields,string goal,string slot)
        {
            if(NamedMotions.IsCustom(slot) && fields.ContainsKey("Clips"))
                throw new InvalidDataException("正在编辑独立动作，请用 FrameEdits 指定自定义动作编号。");
            if(!String.IsNullOrEmpty(slot) && fields.ContainsKey("FrameEdits")){
                foreach(var row in Packs.Field<object[]>(fields,"FrameEdits"))
                    if(Packs.Field<string>(MotionInstructions.ReadEdit(row),"Action")!=slot)
                        throw new InvalidDataException("请只修改当前选中的动作。");
            }
            if(String.IsNullOrWhiteSpace(goal))return;
            string text=Clean(goal);
            if(text.Contains("动作") && Create.IsMatch(text)){
                if(fields.ContainsKey("Clips") || fields.ContainsKey("FrameEdits"))
                    throw new InvalidDataException("新建动作请使用 NewAction，避免覆盖已有动作。");
                if(fields.ContainsKey("NewAction"))return;
            }
            var frames=Frame.Matches(text);
            if(frames.Count==0)return;
            if(fields.Count!=1 || !fields.ContainsKey("FrameEdits"))
                throw new InvalidDataException("已指定帧号，请使用 FrameEdits 微调，保留原动作。");
            Map[] requested=null;
            try{requested=FrameRows(text,slot);}
            catch(InvalidDataException){/* Free-form wording still pins the frame numbers. */}
            var allowed=frames.Cast<Match>().Select(Number).ToArray();
            foreach(var row in Packs.Field<object[]>(fields,"FrameEdits")){
                var edit=MotionInstructions.ReadEdit(row);
                int frame=Packs.Field<int>(edit,"Frame");
                string action=Packs.Field<string>(edit,"Action");
                if(!allowed.Contains(frame) || action!=(String.IsNullOrEmpty(slot)?"idle":slot))
                    throw new InvalidDataException("方案涉及未指定的动作或帧，请检查后再试。");
                if(requested!=null && Keys(edit).Except(requested.Where(r=>(int)r["Frame"]==frame).SelectMany(Keys)).Any())
                    throw new InvalidDataException("方案修改了指令以外的关节。");
            }
        }
    }
}
