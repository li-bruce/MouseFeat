using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Web.Script.Serialization;

namespace MouseFeat
{
    // These scalar fields are shared by the global preferences, named scenes
    // and portable projects. Older files can omit any of them.
    internal static class ActivityPolicy
    {
        // Shared with the action navigator and validated design patches.
        internal static readonly string[] ArrivalKeys={"arrivalPounce","arrivalSpin","arrivalProbe"};

        static int ReadInt(IDictionary<string,object> map,string key,int fallback)
        {
            return map.ContainsKey(key) ? Packs.Field<int>(map,key) : fallback;
        }

        internal static void Read(Options opt,IDictionary<string,object> map)
        {
            opt.FreeMode=ReadInt(map,"FreeMode",opt.FreeMode);
            opt.FreeDelay=ReadInt(map,"FreeDelay",opt.FreeDelay);
            opt.FreeInterval=ReadInt(map,"FreeInterval",opt.FreeInterval);
            opt.LookWeight=ReadInt(map,"LookWeight",opt.LookWeight);
            opt.StretchWeight=ReadInt(map,"StretchWeight",opt.StretchWeight);
            opt.GroomWeight=ReadInt(map,"GroomWeight",opt.GroomWeight);
            opt.PlayWeight=ReadInt(map,"PlayWeight",opt.PlayWeight);
            // An older file with all four sliders at zero opted out of random
            // actions. Adding feline actions must not turn those back on.
            bool disabled=Weights(opt,false).All(weight=>weight==0);
            opt.ArchWeight=ReadInt(map,"ArchWeight",disabled?0:opt.ArchWeight);
            opt.BallWeight=ReadInt(map,"BallWeight",disabled?0:opt.BallWeight);
            opt.LickWeight=ReadInt(map,"LickWeight",disabled?0:opt.LickWeight);
            // Preserve an explicit opt-out in both the four- and seven-action formats.
            bool allOff=disabled && opt.ArchWeight==0 && opt.BallWeight==0 && opt.LickWeight==0;
            opt.FocusWeight=ReadInt(map,"FocusWeight",allOff?0:Options.DefaultFocusWeight);
            // Old profiles used zero weights to opt out. Once saved, each
            // desktop behaviour is independent of the idle action sliders.
            bool explore=!allOff || opt.FocusWeight!=0;
            opt.WanderEnabled=map.ContainsKey("WanderEnabled")?Packs.Field<bool>(map,"WanderEnabled"):explore;
            opt.CuriousEnabled=map.ContainsKey("CuriousEnabled")?Packs.Field<bool>(map,"CuriousEnabled"):explore;
            opt.ArrivalPounceWeight=ReadInt(map,"ArrivalPounceWeight",opt.ArrivalPounceWeight);
            opt.ArrivalSpinWeight=ReadInt(map,"ArrivalSpinWeight",opt.ArrivalSpinWeight);
            opt.ArrivalProbeWeight=ReadInt(map,"ArrivalProbeWeight",opt.ArrivalProbeWeight);
        }

        internal static int[] Weights(Options opt,bool feline=true)
        {
            if(feline)return new[]{opt.LookWeight,opt.StretchWeight,opt.GroomWeight,opt.PlayWeight,
                opt.ArchWeight,opt.BallWeight,opt.LickWeight,opt.FocusWeight};
            return new[]{opt.LookWeight,opt.StretchWeight,opt.GroomWeight,opt.PlayWeight};
        }

        // Pinned companions ignore the live pointer. Keep the preferred weight for later.
        internal static bool CanDrawIdle(Options opt,bool feline)
        {
            return Weights(opt,feline).Sum()>(feline && opt.FreeMode==2?opt.FocusWeight:0);
        }

        internal static int[] ArrivalWeights(Options opt)
        {
            return new[]{opt.ArrivalPounceWeight,opt.ArrivalSpinWeight,opt.ArrivalProbeWeight};
        }

        // The catalog, motion exchange and design assistant all edit the same fields.
        internal static void SetWeight(Options opt,string id,int value)
        {
            if(value<0 || value>10)throw new InvalidDataException("随机权重应在 0–10 之间。");
            switch(id){
                case "look":opt.LookWeight=value;break;
                case "stretch":opt.StretchWeight=value;break;
                case "groom":opt.GroomWeight=value;break;
                case "play":opt.PlayWeight=value;break;
                case "arch":opt.ArchWeight=value;break;
                case "ball":opt.BallWeight=value;break;
                case "lick":opt.LickWeight=value;break;
                case "focus":opt.FocusWeight=value;break;
                case "arrivalPounce":opt.ArrivalPounceWeight=value;break;
                case "arrivalSpin":opt.ArrivalSpinWeight=value;break;
                case "arrivalProbe":opt.ArrivalProbeWeight=value;break;
                default:throw new InvalidDataException("无效随机权重 "+id);
            }
        }

        internal static void CopyArrival(Options target,Options source)
        {
            target.ArrivalPounceWeight=source.ArrivalPounceWeight;
            target.ArrivalSpinWeight=source.ArrivalSpinWeight;
            target.ArrivalProbeWeight=source.ArrivalProbeWeight;
        }

        internal static void Copy(Options target,Options source)
        {
            CopyArrival(target,source);
            CopyIdle(target,source);
        }

        internal static void CopyIdle(Options target,Options source)
        {
            target.FreeMode=source.FreeMode;
            target.FreeDelay=source.FreeDelay;
            target.FreeInterval=source.FreeInterval;
            target.WanderEnabled=source.WanderEnabled;
            target.CuriousEnabled=source.CuriousEnabled;
            target.LookWeight=source.LookWeight;
            target.StretchWeight=source.StretchWeight;
            target.GroomWeight=source.GroomWeight;
            target.PlayWeight=source.PlayWeight;
            target.ArchWeight=source.ArchWeight;
            target.BallWeight=source.BallWeight;
            target.LickWeight=source.LickWeight;
            target.FocusWeight=source.FocusWeight;
        }

        internal static void Validate(Options opt)
        {
            if(opt.FreeMode<0 || opt.FreeMode>2 || opt.FreeDelay<2 || opt.FreeDelay>120 ||
               opt.FreeInterval<3 || opt.FreeInterval>120 || Weights(opt).Concat(ArrivalWeights(opt)).Any(w=>w<0 || w>10))
                throw new InvalidDataException("自由行为设置无效。等待 2–120 秒，间隔 3–120 秒，每项权重 0–10。");
        }
    }

    // A project travels as one .pet.json. Only include model settings, never
    // global hotkeys, system paths, reading preferences or external commands.
    internal static class ProjectProfile
    {
        // The default joints have no authored keys. Keep their rig explicit in
        // portable copies and in the desktop selection for a named 3D cat.
        internal static string RigJson(string value)
        {
            return String.IsNullOrWhiteSpace(value)?"{\"version\":1}":value;
        }

        private sealed class Record
        {
            public int Version, FreeMode, FreeDelay, FreeInterval;
            public bool WanderEnabled, CuriousEnabled;
            public int LookWeight, StretchWeight, GroomWeight, PlayWeight;
            public int ArchWeight, BallWeight, LickWeight, FocusWeight;
            public int ArrivalPounceWeight, ArrivalSpinWeight, ArrivalProbeWeight;
            public int BoostPercent, PortalClicks;
            public bool Cat3D, ChasePlay;
            public string CatRig, Pointer;
            public string Bindings;
            public int Size, Distance, Response, Sleep, QuietRadius;
            public bool Gestures, Economy, Outline;
        }

        internal static Pet Snapshot(Pet original,Options opt,string name)
        {
            Packs.ValidateName(name);
            Packs.ValidateSceneSettings(opt);
            var result=original.Copy();
            result.FullCat=false;
            result.Name=name;
            var names=original.IsMesh?MeshAsset.Sources(original):
                String.IsNullOrEmpty(original.Animation)?null:FrameSlots.Sources(original);
            result.ActionBook=ActionIndex.Open(result,opt.Cat3D,names).Write();
            var profile=new Record {
                Bindings=opt.Bindings,Size=opt.Size,Distance=opt.Distance,Response=opt.Response,Sleep=opt.Sleep,
                QuietRadius=opt.EffectiveQuietRadius,
                Gestures=opt.Gestures,Economy=opt.Economy,Outline=opt.Outline,
                Version=1, Cat3D=opt.Cat3D, CatRig=opt.Cat3D?RigJson(opt.CatRig):"",
                Pointer=opt.ScenePointer, ChasePlay=opt.ChasePlay, BoostPercent=opt.BoostPercent,
                PortalClicks=opt.PortalClicks, FreeMode=opt.FreeMode, FreeDelay=opt.FreeDelay,
                WanderEnabled=opt.WanderEnabled, CuriousEnabled=opt.CuriousEnabled,
                FreeInterval=opt.FreeInterval, LookWeight=opt.LookWeight, StretchWeight=opt.StretchWeight,
                GroomWeight=opt.GroomWeight, PlayWeight=opt.PlayWeight,
                ArchWeight=opt.ArchWeight, BallWeight=opt.BallWeight, LickWeight=opt.LickWeight, FocusWeight=opt.FocusWeight,
                ArrivalPounceWeight=opt.ArrivalPounceWeight, ArrivalSpinWeight=opt.ArrivalSpinWeight,
                ArrivalProbeWeight=opt.ArrivalProbeWeight
            };
            result.Profile=new JavaScriptSerializer().Serialize(profile);
            Read(result,new Options());
            return result;
        }

        internal static void Read(Pet pet,Options opt)
        {
            if(String.IsNullOrEmpty(pet.Profile))return;
            if(Encoding.UTF8.GetByteCount(pet.Profile)>96*1024)
                throw new InvalidDataException("作品的动作配置过大。");
            var fields=Packs.ObjectMap(pet.Profile,typeof(Record));
            if(Packs.Field<int>(fields,"Version")!=1)
                throw new InvalidDataException("不支持的作品配置版本。");
            opt.Cat3D=Packs.Field<bool>(fields,"Cat3D");
            opt.ScenePointer=Packs.Field<string>(fields,"Pointer");
            opt.ChasePlay=Packs.Field<bool>(fields,"ChasePlay");
            if(fields.ContainsKey("QuietRadius"))opt.QuietRadius=Packs.Field<int>(fields,"QuietRadius");
            if(fields.ContainsKey("Size")){
                opt.Size=Packs.Field<int>(fields,"Size");
                opt.Distance=Packs.Field<int>(fields,"Distance");
                opt.Response=Packs.Field<int>(fields,"Response");
                opt.Sleep=Packs.Field<int>(fields,"Sleep");
                opt.Gestures=Packs.Field<bool>(fields,"Gestures");
                opt.Economy=Packs.Field<bool>(fields,"Economy");
                opt.Outline=Packs.Field<bool>(fields,"Outline");
                if(opt.Distance<0 || opt.Distance>80 || opt.Response<0 || opt.Response>100)
                    throw new InvalidDataException("跟随距离或响应超出范围。");
            }
            Packs.ReadChase(opt,fields);
            if(opt.Cat3D && (pet.IsMesh || !String.IsNullOrEmpty(pet.Animation) || !String.IsNullOrEmpty(pet.Image) ||
                String.IsNullOrWhiteSpace(opt.CatRig)))
                throw new InvalidDataException("3D 作品需要独立的关节配置。");
            Packs.ValidateSceneSettings(opt);
        }

        internal static bool IsModel(Pet pet)
        {
            if(pet==null || String.IsNullOrEmpty(pet.Profile) || !String.IsNullOrEmpty(pet.Animation))return false;
            var stored=new Options();
            Read(pet,stored);
            return stored.Cat3D;
        }
    }
}
