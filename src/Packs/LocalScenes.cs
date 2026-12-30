using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;

namespace MouseFeat
{
    internal static class LocalScenes
    {
        // A scene never carries the user's pet selection or global input settings.
        private sealed class SceneRecord
        {
            public string Scene, SceneName, ScenePointer, Bindings, Grouping;
            public int SceneResponse, SceneDistance, SceneQuietRadius, Size, Sleep;
            public bool Outline, Economy, Cat3D;
            public int BoostPercent, PortalClicks;
            public string CatRig;
            public int FreeMode,FreeDelay,FreeInterval,LookWeight,StretchWeight,GroomWeight,PlayWeight;
            public bool WanderEnabled, CuriousEnabled;
            public int ArchWeight,BallWeight,LickWeight,FocusWeight;
            public int ArrivalPounceWeight,ArrivalSpinWeight,ArrivalProbeWeight;
        }

        private static string Folder { get { return Path.Combine(Packs.Root, "Scenes"); } }

        private static string ManagedFile(string name)
        {
            Packs.ValidateName(name);
            if (name == "黑猫追激光" || name == "鱼群追饵")
                throw new InvalidDataException("这个名字属于内置场景，请换个名字。");
            return Path.Combine(Folder, "scene-" + name + ".json");
        }

        private static string Validate(Options opt)
        {
            if (opt == null || (opt.Scene != "laser" && opt.Scene != "fish"))
                throw new InvalidDataException("请先选择黑猫或鱼群追逐场景。");
            Packs.ValidateSceneSettings(opt);
            return ManagedFile(opt.SceneName);
        }

        public static Options[] All()
        {
            if (!Directory.Exists(Folder)) return new Options[0];
            var scenes = new SortedDictionary<string, Options>(StringComparer.OrdinalIgnoreCase);
            foreach (string file in Directory.GetFiles(Folder, "scene-*.json"))
            {
                try
                {
                    var map = Packs.ObjectMap(Packs.ReadText(file, 128*1024), typeof(SceneRecord));
                    var opt = new Options {
                        Scene = Packs.Field<string>(map, "Scene"),
                        SceneName = Packs.Field<string>(map, "SceneName"),
                        ScenePointer = Packs.Field<string>(map, "ScenePointer"),
                        SceneResponse = Packs.Field<int>(map, "SceneResponse"),
                        SceneDistance = Packs.Field<int>(map, "SceneDistance"),
                        Size = Packs.Field<int>(map, "Size"),
                        Sleep = Packs.Field<int>(map, "Sleep"),
                        Outline = Packs.Field<bool>(map, "Outline"),
                        Economy = Packs.Field<bool>(map, "Economy"),
                        Cat3D = map.ContainsKey("Cat3D") && Packs.Field<bool>(map, "Cat3D")
                    };
                    if (map.ContainsKey("SceneQuietRadius"))
                        opt.SceneQuietRadius = Packs.Field<int>(map, "SceneQuietRadius");
                    Packs.ReadChase(opt,map);
                    if (opt.Scene != "laser") {opt.Cat3D = false;opt.CatRig="";}
                    if (string.Equals(file, Validate(opt), StringComparison.OrdinalIgnoreCase))
                        scenes[opt.SceneName] = opt;
                }
                catch (InvalidDataException) { }
                catch (IOException) { }
                catch (UnauthorizedAccessException) { }
            }
            return scenes.Values.ToArray();
        }

        public static void Save(Options opt)
        {
            string file = Validate(opt);
            if (Directory.Exists(Folder) && Directory.GetFiles(Folder, "scene-*.json")
                .Contains(file, StringComparer.OrdinalIgnoreCase))
                throw new InvalidDataException("已有同名追逐场景，请换个名字。");
            // Create-only move also protects an entry created after the duplicate check.
            Packs.WriteJson(file, new SceneRecord {
                Scene = opt.Scene, SceneName = opt.SceneName, ScenePointer = opt.ScenePointer,
                Bindings=opt.Bindings,Grouping=opt.Grouping,
                SceneResponse = opt.SceneResponse, SceneDistance = opt.SceneDistance,
                SceneQuietRadius = opt.SceneQuietRadius,
                Size = opt.Size, Sleep = opt.Sleep, Outline = opt.Outline, Economy = opt.Economy,
                Cat3D = opt.Scene == "laser" && opt.Cat3D,
                FreeMode=opt.FreeMode, FreeDelay=opt.FreeDelay, FreeInterval=opt.FreeInterval,
                WanderEnabled=opt.WanderEnabled, CuriousEnabled=opt.CuriousEnabled,
                LookWeight=opt.LookWeight, StretchWeight=opt.StretchWeight, GroomWeight=opt.GroomWeight, PlayWeight=opt.PlayWeight,
                ArchWeight=opt.ArchWeight, BallWeight=opt.BallWeight, LickWeight=opt.LickWeight, FocusWeight=opt.FocusWeight,
                ArrivalPounceWeight=opt.ArrivalPounceWeight, ArrivalSpinWeight=opt.ArrivalSpinWeight,
                ArrivalProbeWeight=opt.ArrivalProbeWeight,
                CatRig = opt.Scene=="laser"?opt.CatRig:"",
                PortalClicks=opt.PortalClicks,BoostPercent=opt.BoostPercent
            }, false);
        }

        public static void Remove(string name)
        {
            string file = ManagedFile(name);
            if (File.Exists(file)) File.Delete(file);
        }
    }
}
