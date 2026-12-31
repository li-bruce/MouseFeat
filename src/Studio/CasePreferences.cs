using System;
using System.IO;
using System.Linq;

namespace MouseFeat
{
    internal sealed partial class Studio
    {
        Options CaseOptions(Pet value,bool fresh,int mode,Options preset,bool is3D,bool reset=false)
        {
            return CasePreferences.Open(value,fresh,SceneKeys[mode],preset,is3D,committed,reset);
        }

        void SaveCaseOptions()
        {
            CasePreferences.Apply(committed,options);
        }
    }

    // options.json is authoritative for the desktop. Each scene also keeps a
    // local record so an inactive card can be saved without changing selection.
    // Archive the previous selection when switching to migrate older versions.
    // Neither the resident nor the library scan has to open these files.
    internal static class CasePreferences
    {
        // Only editable scalar settings belong here. The card supplies its own
        // identity and dimension. Media, GLB mappings and global keys stay put.
        sealed class Record
        {
            public string Source, ScenePointer, CatRig, Bindings, Grouping;
            public int Version, Size, Sleep, Distance, Response, QuietRadius, BoostPercent, PortalClicks;
            public bool Outline, Gestures, Economy, ChasePlay;
            public int FreeMode, FreeDelay, FreeInterval, LookWeight, StretchWeight, GroomWeight, PlayWeight;
            public bool WanderEnabled, CuriousEnabled;
            public int ArchWeight, BallWeight, LickWeight, FocusWeight;
            public int ArrivalPounceWeight, ArrivalSpinWeight, ArrivalProbeWeight;
        }

        static bool Same(Options a,Options b)
        {
            if(a.Scene!=b.Scene || a.Cat3D!=b.Cat3D || a.FullCat!=b.FullCat)return false;
            return String.Equals(a.Scene==""?a.Selected:a.SceneName,
                b.Scene==""?b.Selected:b.SceneName,StringComparison.OrdinalIgnoreCase);
        }

        internal static Options Open(Pet pet,bool fresh,string scene,Options preset,bool is3D,Options active,bool reset=false)
        {
            Options opt;
            if(scene==""){
                opt=pet.FullCat?Packs.FullCatDefaults():new Options{Selected=pet.Name};
                ProjectProfile.Read(pet,opt);
                // Cat3D selects the procedural ink-cat renderer only. A GLB
                // has its own mesh renderer even inside the 3D workspace.
                if(!fresh && pet.Name=="墨团"){
                    opt.Cat3D=is3D;
                    if(is3D){
                        // Keep the complete editable rig. Only the bundled
                        // choreography is smaller; a saved case wins below.
                        opt.ArchWeight=opt.BallWeight=opt.LickWeight=opt.FocusWeight=0;
                        opt.ArrivalPounceWeight=opt.ArrivalSpinWeight=opt.ArrivalProbeWeight=0;
                        opt.WanderEnabled=opt.CuriousEnabled=false;
                        opt.BoostPercent=opt.PortalClicks=0;
                    }
                }
            }else{
                bool named=preset!=null && preset.Scene==scene && !String.IsNullOrEmpty(preset.SceneName);
                opt=named?preset.Copy():new Options{Scene=scene};
                opt.Cat3D=scene=="laser" && (named?opt.Cat3D:is3D);
            }
            if(!fresh && !reset){
                if(opt.FullCat)active=Packs.UpgradeLaser(active);
                if(Same(opt,active))opt=active.Copy();
                else{
                    var restored=Restore(opt);
                    if(opt.FullCat && ReferenceEquals(restored,opt)){
                        // Inactive pre-upgrade settings live under 3d-laser-.
                        // Never overwrite a saved 黑炭 case with an older one.
                        var legacy=new Options{Scene="laser",Cat3D=true};
                        var previous=Restore(legacy);
                        if(!ReferenceEquals(previous,legacy))restored=Packs.UpgradeLaser(previous);
                    }
                    opt=restored;
                }
            }
            opt.StartupMode=""; // A desktop preference must not leak into a draft.
            if(!opt.Cat3D)opt.CatRig="";
            if(scene!=""){
                // Keep the ordinary pet's follow settings for its shortcut.
                opt.Selected=active.Selected;
                opt.Distance=active.Distance;
                opt.Response=active.Response;
                opt.QuietRadius=active.QuietRadius;
                opt.ChasePlay=false;
                opt.Gestures=true;
                bool laser=scene=="laser";
                if(String.IsNullOrEmpty(opt.ScenePointer))opt.ScenePointer=laser?"laser":"bait";
                if(opt.SceneDistance<0)opt.SceneDistance=laser?15:6;
                if(opt.SceneResponse<0)opt.SceneResponse=laser?18:12;
            }
            return opt;
        }

        static string Storage(Options opt,out string stamp)
        {
            bool scene=opt.Scene!="";
            string name=scene?opt.SceneName:opt.Selected;
            bool builtin=scene?name=="":opt.FullCat || name=="蓝羽" || Packs.BuiltIns().Any(p=>p.Name==name);
            if(!scene || !builtin)Packs.ValidateName(name);
            if(scene && opt.Scene!="laser" && opt.Scene!="fish")throw new InvalidDataException("无法识别场景。");

            stamp="";
            if(!builtin){
                // A renamed or re-imported personal project must start from
                // its own profile, not an older project with the same name.
                var source=new FileInfo(Path.Combine(Packs.Root,scene?"Scenes":"Pets",
                    scene?"scene-"+name+".json":"pet-"+name+".pet.json"));
                if(!source.Exists || (source.Attributes&FileAttributes.ReparsePoint)!=0)return null;
                stamp=source.LastWriteTimeUtc.Ticks+"-"+source.Length;
            }
            // A personal GLB or sprite has exactly one source file per name.
            // Built-in ink cats and lasers have two independent variants.
            string group=builtin?(opt.Cat3D?"3d-":"2d-"):"personal-";
            string slug=group+(scene?opt.Scene+"-":"pet-")+name;
            var folder=new DirectoryInfo(Path.Combine(Packs.Root,"Cases"));
            if(folder.Exists && (folder.Attributes&FileAttributes.ReparsePoint)!=0)
                throw new InvalidDataException("作品设置目录不能是链接。");
            var file=new FileInfo(Path.Combine(folder.FullName,"case-"+slug+".json"));
            if(file.Exists && (file.Attributes&FileAttributes.ReparsePoint)!=0)
                throw new InvalidDataException("作品设置文件不能是链接。");
            return file.FullName;
        }

        static Options Restore(Options basis)
        {
            try{
                string stamp;
                string file=Storage(basis,out stamp);
                if(file==null || !File.Exists(file))return basis;
                var map=Packs.ObjectMap(Packs.ReadText(file,128*1024),typeof(Record));
                if(Packs.Field<int>(map,"Version")!=1 || Packs.Field<string>(map,"Source")!=stamp)return basis;
                var value=basis.Copy();
                value.Size=Packs.Field<int>(map,"Size");
                value.Sleep=Packs.Field<int>(map,"Sleep");
                value.Outline=Packs.Field<bool>(map,"Outline");
                value.Gestures=Packs.Field<bool>(map,"Gestures");
                value.Economy=Packs.Field<bool>(map,"Economy");
                value.ChasePlay=Packs.Field<bool>(map,"ChasePlay");
                value.ScenePointer=Packs.Field<string>(map,"ScenePointer");
                if(map.ContainsKey("QuietRadius"))value.EffectiveQuietRadius=Packs.Field<int>(map,"QuietRadius");
                int distance=Packs.Field<int>(map,"Distance"),response=Packs.Field<int>(map,"Response");
                if(value.Scene==""){
                    if(distance<0 || distance>80 || response<0 || response>100)return basis;
                    value.Distance=distance;value.Response=response;
                }else{
                    value.SceneDistance=distance;value.SceneResponse=response;
                }
                Packs.ReadChase(value,map);
                Packs.ValidateSceneSettings(value);
                return value;
            }
            catch(InvalidDataException){}
            catch(IOException){}
            catch(UnauthorizedAccessException){}
            // A damaged preference must never hide the underlying work.
            return basis;
        }

        static void Archive(Options value,bool requireSource=false)
        {
            string stamp;
            string file=Storage(value,out stamp);
            if(file==null){
                if(requireSource)throw new InvalidDataException("原场景文件已移除，请另存为个人场景。");
                return;
            }
            Packs.WriteJson(file,new Record{
                Version=1,Source=stamp,Size=value.Size,Sleep=value.Sleep,
                Distance=value.Scene==""?value.Distance:value.SceneDistance,
                Response=value.Scene==""?value.Response:value.SceneResponse,
                QuietRadius=value.EffectiveQuietRadius,
                Outline=value.Outline,Gestures=value.Gestures,Economy=value.Economy,
                ChasePlay=value.ChasePlay,ScenePointer=value.ScenePointer,
                Bindings=value.Bindings,Grouping=value.Grouping,
                BoostPercent=value.BoostPercent,PortalClicks=value.PortalClicks,
                CatRig=value.Cat3D?value.CatRig:"",
                FreeMode=value.FreeMode,FreeDelay=value.FreeDelay,FreeInterval=value.FreeInterval,
                WanderEnabled=value.WanderEnabled,CuriousEnabled=value.CuriousEnabled,
                LookWeight=value.LookWeight,StretchWeight=value.StretchWeight,
                GroomWeight=value.GroomWeight,PlayWeight=value.PlayWeight,
                ArchWeight=value.ArchWeight,BallWeight=value.BallWeight,LickWeight=value.LickWeight,FocusWeight=value.FocusWeight,
                ArrivalPounceWeight=value.ArrivalPounceWeight,ArrivalSpinWeight=value.ArrivalSpinWeight,
                ArrivalProbeWeight=value.ArrivalProbeWeight
            });
        }

        // Save a scene in place. Personal scene sources are kept intact so
        // Reset can still restore the original artwork and behavior.
        internal static bool SaveScene(Options active,Options draft)
        {
            if(draft.Scene=="")throw new InvalidDataException("请先打开一个场景。");
            Packs.ValidateSceneSettings(draft);
            Archive(draft,true);
            if(!Same(active,draft))return false;
            var desktop=draft.Copy();
            desktop.StartupMode=active.StartupMode;
            Packs.SaveOptions(desktop);
            return true;
        }

        internal static void Apply(Options previous,Options next)
        {
            next.StartupMode="";
            if(next.Scene!="" || next.FullCat){
                Packs.ValidateSceneSettings(next);
                Archive(next,true);
            }
            if(!Same(previous,next) && File.Exists(Path.Combine(Packs.Root,"options.json")))Archive(previous);
            // The resident recognizes personal procedural models by the rig
            // in options.json, even when the only change was the coat.
            if(next.Cat3D && next.Scene=="" && !next.FullCat && next.Selected!="墨团")
                next.CatRig=ProjectProfile.RigJson(next.CatRig);
            Packs.SaveOptions(next);
        }
    }
}
