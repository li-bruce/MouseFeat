using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Web.Script.Serialization;

namespace MouseFeat
{
    // A sequence describes the performance, never a set of OS commands.
    // Keep these DTOs independent of the workshop UI.
    internal sealed class BehaviorStep
    {
        public string Action = "idle";
        public int Ms = 1000;
        public BehaviorStep() {}
        internal BehaviorStep(string action,int ms) { Action=action; Ms=ms; }
    }

    internal sealed class BehaviorRule
    {
        public string Trigger;
        public bool Enabled=true;
        public int Chance=35;
        public List<BehaviorStep> A=new List<BehaviorStep>(), B=new List<BehaviorStep>();
    }

    internal sealed class BehaviorBook
    {
        public int Version=1;
        public string Mode="companion", Pointer="global";
        public bool IconPlay;
        public Dictionary<string,string> Notes=new Dictionary<string,string>();
        public List<BehaviorRule> Rules=new List<BehaviorRule>();

        internal static readonly string[] Triggers={"headTap","bodyTap","headStroke","bodyStroke","hello"};
        // Additional procedural gestures have a native pose sampler, but
        // no editable rig track. Keep the 15-slot GLB and rig formats stable.
        internal sealed class Gesture
        {
            internal readonly string Key,Title,Note;
            internal readonly int Pose,Ms;
            internal Gesture(string key,string title,int pose,int ms,string note){
                Key=key;Title=title;Pose=pose;Ms=ms;Note=note;
            }
        }
        internal static readonly Gesture[] Gestures={
            new Gesture("sniff","低头轻嗅",26,1800,"往前探一探鼻子，轻嗅两次再抬头。"),
            new Gesture("slowBlink","慢眨眼",27,2100,"轻轻闭眼，稍作停留，再慢慢睁眼。"),
            new Gesture("knead","踩奶",28,3200,"交替按下前爪，肩膀随重心左右摆动。"),
            new Gesture("listen","侧耳倾听",29,1900,"先转耳朵，再侧头听一听。"),
            new Gesture("stalk","伏低蓄势",30,1700,"压低前身，尾尖小幅摆动，准备扑出。"),
            new Gesture("pounce","轻扑",22,900,"前爪先伸，落地后收回身体。"),
            new Gesture("spin","快速旋转",23,1100,"快速转身一圈，尾巴随身体转动。")
        };
        internal static readonly string[] Playable=new[]{"idle","wait","look","focus","click","stretch",
            "groom","play","lick","arch","ball","roll","sleep"}.Concat(Gestures.Select(g=>g.Key)).ToArray();
        static BehaviorRule Rule(string trigger,string first,int length,string then,int second,int chance)
        {
            return new BehaviorRule { Trigger=trigger, Chance=chance,
                A=new List<BehaviorStep>{new BehaviorStep(first,length)},
                B=new List<BehaviorStep>{new BehaviorStep(first,length),new BehaviorStep("wait",200),new BehaviorStep(then,second)} };
        }
        internal static BehaviorBook Defaults()
        {
            var b=new BehaviorBook();
            b.Rules.Add(Rule("headTap","look",1800,"click",800,40));
            b.Rules.Add(Rule("bodyTap","focus",1500,"roll",1100,25));
            b.Rules.Add(Rule("headStroke","lick",2800,"groom",2400,35));
            b.Rules.Add(Rule("bodyStroke","stretch",2000,"sleep",3200,45));
            b.Rules.Add(Rule("hello","look",2400,"click",800,25));
            return b;
        }

        // A simplified pet still has every interaction, but uses a smaller
        // starter collection. Owners can expand it without losing old rules.
        internal static BehaviorBook SimpleDefaults()
        {
            var b=new BehaviorBook();
            b.Rules.Add(Rule("headTap","look",1800,"click",800,40));
            b.Rules.Add(Rule("bodyTap","look",1500,"stretch",2000,25));
            b.Rules.Add(Rule("headStroke","groom",2400,"click",800,35));
            b.Rules.Add(Rule("bodyStroke","stretch",2000,"groom",2400,45));
            b.Rules.Add(Rule("hello","look",1200,"click",800,25));
            return b;
        }

        internal static void CheckSteps(List<BehaviorStep> steps)
        {
            if(steps==null || steps.Count<1 || steps.Count>8)
                throw new InvalidDataException("每条分支需要 1–8 步。");
            int ms=0;
            foreach(var step in steps){
                if(step==null || !Playable.Contains(step.Action) || step.Ms<100 || step.Ms>5000)
                    throw new InvalidDataException("请使用已注册的动作，每步为 0.1–5 秒。");
                ms+=step.Ms;
            }
            if(ms>15000)throw new InvalidDataException("每条分支合计不能超过 15 秒。");
        }
        internal void Validate()
        {
            if(Version!=1 || (Mode!="companion" && Mode!="interact" && Mode!="train")
               || (Pointer!="none" && Pointer!="wand" && Pointer!="laser" && Pointer!="global"))
                throw new InvalidDataException("无法识别互动模式或道具。");
            if(Notes==null || Notes.Count>32 || Notes.Any(kv=>String.IsNullOrWhiteSpace(kv.Key) || kv.Key.Length>128 || kv.Value==null || kv.Value.Length>400))
                throw new InvalidDataException("动作说明最多 400 个字符。");
            var missing=new HashSet<string>(Triggers);
            if(Rules==null || Rules.Count!=Triggers.Length)throw new InvalidDataException("行为表不完整。");
            foreach(var rule in Rules){
                if(rule==null || !missing.Remove(rule.Trigger) || rule.Chance<0 || rule.Chance>100)
                    throw new InvalidDataException("重复或无效的行为触发条件。");
                CheckSteps(rule.A);CheckSteps(rule.B);
            }
        }

        internal static string FileName(string name)
        {
            Packs.ValidateName(name);
            return Path.Combine(Packs.Root,"Behaviors","cat-"+name+".json");
        }
        internal static BehaviorBook Load(string name)
        {
            var file=FileName(name);
            if(!File.Exists(file))return Defaults();
            return ParseFile(file);
        }
        internal static BehaviorBook ReadFile(string file)
        {
            var b=ParseFile(file);
            // Handing a friend a choreography must never grant control of their desktop.
            b.Mode="companion";
            b.IconPlay=false;
            return b;
        }
        static BehaviorBook ParseFile(string file)
        {
            BehaviorBook b;
            try { b=new JavaScriptSerializer{RecursionLimit=12,MaxJsonLength=65536}.Deserialize<BehaviorBook>(Packs.ReadText(file,65536)); }
            catch(ArgumentException){throw new InvalidDataException("互动预设无法解析。请检查本机行为配置。");}
            if(b==null)throw new InvalidDataException("互动预设为空。");
            b.Validate();
            return b;
        }
        internal void Save(string name)
        {
            ExportFile(FileName(name));
        }
        internal void ExportFile(string file)
        {
            Validate();
            var serializer=new JavaScriptSerializer{RecursionLimit=12};
            var preset=this;
            if(System.Text.Encoding.UTF8.GetByteCount(serializer.Serialize(preset))>65000)
                throw new InvalidDataException("行为配置过大，请缩短动作说明。");
            Packs.WriteJson(file,preset,true,serializer);
        }
    }
}
