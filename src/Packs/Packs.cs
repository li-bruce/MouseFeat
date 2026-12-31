using System;
using System.Collections.Generic;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Text;
using System.Text.RegularExpressions;
using System.Web.Script.Serialization;

namespace MouseFeat
{
    internal sealed class Pet
    {
        public int Version = 1;
        public string Name, Body, Belly, Inner, Iris, Ears, Tail, Mark, Image, Animation;
        public float Bulk = 1f, TailLength = 1f;
        // Optional portable profile. Only the selected policy reaches the desktop.
        public string Profile, Mesh, Mapping;
        public string ActionBook;
        // Unbound custom motions travel with the pet. The desktop only
        // reads the selected slot copies in CatRig, never this library.
        public string MotionLibrary;
        // Immutable wire data keeps Pet.Copy() independent during a paint edit.
        public string Coat;
        // Library identity is local. A .pet.json can never claim a built-in slot.
        internal bool FullCat;
        internal bool IsMesh { get { return !String.IsNullOrEmpty(Mesh); } }

        public Pet Copy() { return (Pet)MemberwiseClone(); }
    }

    internal sealed class Options
    {
        public string Selected = "墨团", Scene = "", SceneName = "", ScenePointer = "";
        // Explicit global mode chosen in the settings dialog. An empty value
        // follows the applied project, including for pre-0.13.2 installations.
        public string StartupMode = "";
        // Sparse per-project overrides. An omitted key inherits play.json.
        public string Bindings = "";
        public string Grouping = "";
        public int SceneResponse = -1, SceneDistance = -1;
        internal const int MinQuietRadius = 4, DefaultQuietRadius = 18, MaxQuietRadius = 48;
        // Keep the ordinary pet's radius when a laser or fish scene is active.
        // Persist the requested DIP value; the renderer applies its own scale and gap limit.
        public int QuietRadius = DefaultQuietRadius, SceneQuietRadius = DefaultQuietRadius;
        internal int EffectiveQuietRadius
        {
            get { return Scene == "" ? QuietRadius : SceneQuietRadius; }
            set { if (Scene == "") QuietRadius = value; else SceneQuietRadius = value; }
        }
        public int Size = 100, Distance = 12, Response = 70, Sleep = 12;
        public bool Outline = true, Gestures = true, Economy = true, Cat3D = false;
        public bool FullCat;
        public bool ChasePlay = false;
        public int BoostPercent = 35, PortalClicks = 4;
        public string CatRig = "";
        public int FreeMode=1, FreeDelay=5, FreeInterval=9;
        public bool WanderEnabled=true, CuriousEnabled=true;
        public int LookWeight=4, StretchWeight=3, GroomWeight=2, PlayWeight=1;
        internal const int DefaultFocusWeight=2;
        public int ArchWeight=1, BallWeight=2, LickWeight=3, FocusWeight=DefaultFocusWeight;
        // Draw once at the end of a chase, independently of timed idle actions.
        public int ArrivalPounceWeight=4, ArrivalSpinWeight=2, ArrivalProbeWeight=4;

        public Options Copy() { return (Options)MemberwiseClone(); }
    }

    // The file format contains plain values only. No external paths or scripts.
    internal static class Packs
    {
        private const int MaxJson = 17 * 1024 * 1024;
        private const int MaxZip = 12 * 1024 * 1024;
        private static readonly UTF8Encoding Utf8 = new UTF8Encoding(false, true);
        private static readonly string[] Resources = { "cat.pet.json", "fox.pet.json", "rabbit.pet.json" };
        private static readonly Pet[] Originals = Resources.Select(ReadBuiltIn).ToArray();

        internal static string Root
        {
            get
            {
                string custom = Environment.GetEnvironmentVariable("MOUSEFEAT_DATA");
                return string.IsNullOrWhiteSpace(custom)
                    ? Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "MouseFeat")
                    : Path.GetFullPath(custom);
            }
        }

        public static string Folder
        {
            get { return Directory.CreateDirectory(Path.Combine(Root, "Pets")).FullName; }
        }

        private static string OptionsPath { get { return Path.Combine(Root, "options.json"); } }

        public static Pet[] BuiltIns() { return Originals.Select(p => p.Copy()).ToArray(); }

        // The classic 2D palette and imported frame packs still use Originals[0].
        internal static Pet FullCatPet()
        {
            var cat=Originals[0].Copy();
            cat.Name="黑炭";
            cat.FullCat=true;
            return cat;
        }

        internal static Options FullCatDefaults()
        {
            return new Options{Selected="黑炭",Cat3D=true,FullCat=true,ScenePointer="laser",
                ChasePlay=true,Distance=15,Response=18};
        }

        // Upgrade the unnamed 3D preset in memory only. Named scenes and
        // existing personal projects named 黑炭 retain their own identities.
        internal static Options UpgradeLaser(Options source)
        {
            if(!source.Cat3D || source.Scene!="laser" || !String.IsNullOrEmpty(source.SceneName))return source;
            var value=source.Copy();
            value.Selected="黑炭";
            value.FullCat=true;
            value.Scene="";
            if(String.IsNullOrEmpty(value.ScenePointer))value.ScenePointer="laser";
            value.Distance=source.SceneDistance<0?15:source.SceneDistance;
            value.Response=source.SceneResponse<0?18:source.SceneResponse;
            value.QuietRadius=source.SceneQuietRadius;
            value.ChasePlay=true;
            return value;
        }

        private static Pet ReadBuiltIn(string file)
        {
            using (Stream stream = Assembly.GetExecutingAssembly().GetManifestResourceStream(file))
            {
                if (stream == null) throw new InvalidDataException("找不到内置宠物文件 " + file);
                using (StreamReader reader = new StreamReader(stream, Utf8))
                    return ParsePet(reader.ReadToEnd());
            }
        }

        private static bool IsBuiltIn(string name)
        {
            return name=="蓝羽" || Originals.Any(p => string.Equals(p.Name, name, StringComparison.OrdinalIgnoreCase));
        }

        internal static void ValidateName(string name)
        {
            if (string.IsNullOrWhiteSpace(name) || name.Length > 32 || name != name.Trim() ||
                name.EndsWith(".", StringComparison.Ordinal) || name.IndexOfAny(Path.GetInvalidFileNameChars()) >= 0 ||
                name.Any(char.IsControl) || Regex.IsMatch(name, @"[\u202A-\u202E\u2066-\u2069]"))
                throw new InvalidDataException("名字限 1 到 32 个字符。请去掉首尾空格、末尾的点和文件名特殊符号。");
        }

        private static string ManagedFile(string name)
        {
            ValidateName(name);
            if (IsBuiltIn(name)) throw new InvalidDataException("这个名字属于内置宠物，请换个名字。");
            // Prefix keeps reserved Windows device names such as CON out of the path.
            return Path.Combine(Folder, "pet-" + name + ".pet.json");
        }

        public static Pet[] Custom()
        {
            var all = new SortedDictionary<string, Pet>(StringComparer.OrdinalIgnoreCase);
            foreach (string file in Directory.GetFiles(Folder, "pet-*.pet.json"))
            {
                try
                {
                    Pet p = Read(file);
                    if (!IsBuiltIn(p.Name) && string.Equals(file, ManagedFile(p.Name), StringComparison.OrdinalIgnoreCase))
                        all[p.Name] = p;
                }
                catch (InvalidDataException) { } // One damaged file should not block the rest.
                catch (IOException) { }
                catch (UnauthorizedAccessException) { }
            }
            return all.Values.ToArray();
        }

        public static Pet Read(string path) { return ParsePet(ReadText(path, MaxJson)); }

        public static Pet FromPng(string path)
        {
            string name = Path.GetFileNameWithoutExtension(path).Trim().TrimEnd('.');
            Pet p = Originals[0].Copy();
            p.Name = string.IsNullOrWhiteSpace(name) || name.Length > 32 ? "新贴纸" : name;
            p.Image = Sticker.Import(ReadBytes(path, Sticker.MaxBytes));
            return p;
        }

        public static Pet FromZip(string path)
        {
            byte[] zip = ReadBytes(path, MaxZip);
            Pet p = Originals[0].Copy();
            p.Name = Clips.Check(zip);
            ValidateName(p.Name);
            p.Animation = Convert.ToBase64String(zip);
            return p;
        }

        // The caller owns the returned bitmap. Cache once when switching skins.
        public static Bitmap Decode(Pet p)
        {
            return string.IsNullOrEmpty(p.Image) ? null : Sticker.Decode(p.Image);
        }

        public static void Export(Pet p, string path)
        {
            Validate(p);
            Pet copy = p.Copy();
            ValidateMedia(copy);
            WriteJson(path, copy);
        }

        public static void Save(Pet p) { Export(p, ManagedFile(p.Name)); }
        public static void Remove(Pet p) { File.Delete(ManagedFile(p.Name)); }

        public static Options LoadOptions()
        {
            try
            {
                // Match the resident's first launch. Keep the plain Options
                // defaults for old 2D files and drafts that omit Cat3D.
                if (!File.Exists(OptionsPath)) return FullCatDefaults();
                var map = ObjectMap(ReadText(OptionsPath, 128*1024), typeof(Options));
                var value = new Options();
                if (map.ContainsKey("Selected")) value.Selected = Field<string>(map, "Selected");
                if (map.ContainsKey("Scene")) {
                    string scene = Field<string>(map, "Scene");
                    if(scene=="laser" || scene=="fish") value.Scene = scene;
                }
                if (map.ContainsKey("SceneName")) value.SceneName = Field<string>(map, "SceneName");
                if (map.ContainsKey("ScenePointer")) value.ScenePointer = Field<string>(map, "ScenePointer");
                if (map.ContainsKey("StartupMode")) {
                    var mode=Field<string>(map,"StartupMode");
                    if(mode=="on" || mode=="off")value.StartupMode=mode;
                }
                if (map.ContainsKey("SceneResponse")) value.SceneResponse = Field<int>(map, "SceneResponse");
                if (map.ContainsKey("SceneDistance")) value.SceneDistance = Field<int>(map, "SceneDistance");
                value.SceneQuietRadius = ReadSavedRadius(map, "SceneQuietRadius");
                value.QuietRadius = ReadSavedRadius(map, "QuietRadius");
                if (map.ContainsKey("Size")) value.Size = Field<int>(map, "Size");
                if (map.ContainsKey("Distance")) value.Distance = Field<int>(map, "Distance");
                if (map.ContainsKey("Response")) value.Response = Field<int>(map, "Response");
                if (map.ContainsKey("Sleep")) value.Sleep = Field<int>(map, "Sleep");
                if (map.ContainsKey("Outline")) value.Outline = Field<bool>(map, "Outline");
                if (map.ContainsKey("Gestures")) value.Gestures = Field<bool>(map, "Gestures");
                if (map.ContainsKey("Economy")) value.Economy = Field<bool>(map, "Economy");
                if (map.ContainsKey("Cat3D")) value.Cat3D = Field<bool>(map, "Cat3D");
                value.FullCat=value.Cat3D && value.Scene=="" && value.Selected=="黑炭" &&
                    map.ContainsKey("FullCat") && Field<bool>(map,"FullCat");
                if (map.ContainsKey("ChasePlay")) value.ChasePlay = Field<bool>(map, "ChasePlay");
                ReadChase(value,map);
                Validate(value);
                return UpgradeLaser(value);
            }
            catch (InvalidDataException) { }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
            return new Options();
        }

        // Match the resident when opening an edited options.json. An old or
        // damaged radius should not reset an otherwise valid desktop selection.
        private static int ReadSavedRadius(IDictionary<string,object> map, string key)
        {
            object raw;
            if (!map.TryGetValue(key, out raw) || !(raw is int)) return Options.DefaultQuietRadius;
            return Math.Max(Options.MinQuietRadius, Math.Min(Options.MaxQuietRadius, (int)raw));
        }

        public static void SaveOptions(Options value)
        {
            Validate(value);
            WriteJson(OptionsPath, value);
        }

        private static void Validate(Options value)
        {
            ValidateName(value.Selected);
            if(value.StartupMode!="" && value.StartupMode!="on" && value.StartupMode!="off")
                throw new InvalidDataException("未知的启动互动模式。");
            ValidateSceneSettings(value);
            if (value.Distance < 0 || value.Distance > 80 || value.Response < 0 || value.Response > 100)
                throw new InvalidDataException("桌宠设置超出了可选范围，请检查距离和速度。");
        }

        internal static void ReadChase(Options value, IDictionary<string,object> map)
        {
            ActivityPolicy.Read(value,map);
            if(map.ContainsKey("Bindings"))value.Bindings=Field<string>(map,"Bindings");
            if(map.ContainsKey("Grouping"))value.Grouping=Field<string>(map,"Grouping");
            if(map.ContainsKey("CatRig"))value.CatRig=Field<string>(map,"CatRig");
            if(map.ContainsKey("BoostPercent"))value.BoostPercent=Field<int>(map,"BoostPercent");
            if(map.ContainsKey("PortalClicks"))value.PortalClicks=Field<int>(map,"PortalClicks");
        }
        internal static void ValidateSceneSettings(Options value)
        {
            PetBindings.Validate(value.Bindings);
            if(!String.IsNullOrEmpty(value.Grouping))ActionIndex.Parse(value.Grouping);
            ActivityPolicy.Validate(value);
            RigEditor.Validate(value.CatRig);
            if (value.BoostPercent<0 || value.BoostPercent>70 ||
                (value.PortalClicks!=0 && (value.PortalClicks<3 || value.PortalClicks>6)))
                throw new InvalidDataException("提速幅度为 0–70%，传送需 3–6 次点击。填 0 关闭对应指令。");
            if (value.SceneName != "") ValidateName(value.SceneName);
            if (value.Scene != "" && value.Scene != "laser" && value.Scene != "fish")
                throw new InvalidDataException("未知追逐场景。");
            if (value.ScenePointer != "" && value.ScenePointer != "laser" &&
                value.ScenePointer != "bait" && value.ScenePointer != "wand" && value.ScenePointer != "none")
                throw new InvalidDataException("未知场景道具。");
            if (value.QuietRadius < Options.MinQuietRadius || value.QuietRadius > Options.MaxQuietRadius ||
                value.SceneQuietRadius < Options.MinQuietRadius || value.SceneQuietRadius > Options.MaxQuietRadius)
                throw new InvalidDataException("识别区半径应为 " + Options.MinQuietRadius + "–" + Options.MaxQuietRadius + " 个逻辑像素。");
            if (value.Size < 60 || value.Size > 200 || value.Sleep < 3 || value.Sleep > 120 ||
                value.SceneDistance < -1 || value.SceneDistance > 80 || value.SceneResponse < -1 || value.SceneResponse > 100)
                throw new InvalidDataException("桌宠设置超出了可选范围，请检查尺寸、距离、速度和休眠时间。");
        }

        private static void Validate(Pet p)
        {
            if(!String.IsNullOrEmpty(p.ActionBook)) ActionIndex.Parse(p.ActionBook);
            if(!String.IsNullOrEmpty(p.MotionLibrary)) NamedMotions.Validate(p);
            if (!String.IsNullOrEmpty(p.Coat)) {
                if(p.IsMesh || !String.IsNullOrEmpty(p.Image) || !String.IsNullOrEmpty(p.Animation))
                    throw new InvalidDataException("手绘外观需要程序化猫模型。");
                p.Coat = CoatStyle.Write(CoatStyle.Read(p.Coat));
            }
            if(!String.IsNullOrEmpty(p.Profile)) ProjectProfile.Read(p,new Options());
            if (p.Version != 1) throw new InvalidDataException("这个宠物包的版本不受支持，目前支持版本 1。");
            ValidateName(p.Name);
            foreach (string color in new[] { p.Body, p.Belly, p.Inner, p.Iris })
                if (color == null || !Regex.IsMatch(color, @"\A#[0-9A-Fa-f]{6}\z"))
                    throw new InvalidDataException("颜色请使用六位十六进制格式，例如 #242431。");
            if (!new[] { "point", "round", "long", "fold", "none" }.Contains(p.Ears))
                throw new InvalidDataException("不认识这个耳朵样式，请检查 Ears。");
            if (!new[] { "curve", "brush", "puff", "none" }.Contains(p.Tail))
                throw new InvalidDataException("不认识这个尾巴样式，请检查 Tail。");
            if (!new[] { "solid", "socks", "blaze", "spots" }.Contains(p.Mark))
                throw new InvalidDataException("不认识这个花纹，请检查 Mark。");
            if (!(p.Bulk >= 0.75f && p.Bulk <= 1.3f && p.TailLength >= 0.6f && p.TailLength <= 1.4f))
                throw new InvalidDataException("体型 Bulk 应在 0.75 到 1.3 之间，尾长 TailLength 应在 0.6 到 1.4 之间。");
        }

        private static void ValidateMedia(Pet p)
        {
            if (p.IsMesh) {
                MeshAsset.Validate(p);
                return;
            }
            if (!String.IsNullOrEmpty(p.Mapping)) throw new InvalidDataException("动作映射需要同时提供 GLB 模型。");
            bool sticker = !string.IsNullOrEmpty(p.Image);
            if (string.IsNullOrEmpty(p.Animation))
            {
                ActionIndex.ValidateReferences(p,null);
                if (sticker) p.Image = Sticker.Clean(p.Image);
                return;
            }
            if (sticker) throw new InvalidDataException("贴纸 Image 与动画 Animation 只能选一种。");
            if (p.Animation.Length > 4 * (MaxZip / 3))
                throw new InvalidDataException("动画包过大，请使用不超过 12 MiB 的 ZIP。");
            byte[] zip;
            try { zip = Convert.FromBase64String(p.Animation); }
            catch (FormatException ex) { throw new InvalidDataException("Animation 需要 ZIP 的 Base64 文本。", ex); }
            Clips.Check(zip);
            if(!String.IsNullOrEmpty(p.ActionBook))ActionIndex.ValidateReferences(p,FrameSlots.Sources(p));
        }

        private static Pet ParsePet(string json)
        {
            var map = ObjectMap(json, typeof(Pet));
            var p = new Pet {
                Version = Field<int>(map, "Version"), Name = Field<string>(map, "Name"),
                Body = Field<string>(map, "Body"), Belly = Field<string>(map, "Belly"),
                Inner = Field<string>(map, "Inner"), Iris = Field<string>(map, "Iris"),
                Ears = Field<string>(map, "Ears"), Tail = Field<string>(map, "Tail"),
                Mark = Field<string>(map, "Mark")
            };
            if(map.ContainsKey("Profile") && map["Profile"]!=null) p.Profile=Field<string>(map,"Profile");
            if(map.ContainsKey("ActionBook") && map["ActionBook"]!=null) p.ActionBook=Field<string>(map,"ActionBook");
            if(map.ContainsKey("MotionLibrary") && map["MotionLibrary"]!=null) p.MotionLibrary=Field<string>(map,"MotionLibrary");
            if(map.ContainsKey("Coat") && map["Coat"]!=null) p.Coat=Field<string>(map,"Coat");
            if (map.ContainsKey("Bulk")) p.Bulk = Number(map, "Bulk");
            if (map.ContainsKey("TailLength")) p.TailLength = Number(map, "TailLength");
            if (map.ContainsKey("Mesh") && map["Mesh"] != null) p.Mesh = Field<string>(map,"Mesh");
            if (map.ContainsKey("Mapping") && map["Mapping"] != null) p.Mapping = Field<string>(map,"Mapping");
            if (map.ContainsKey("Image") && map["Image"] != null) p.Image = Field<string>(map, "Image");
            if (map.ContainsKey("Animation") && map["Animation"] != null) p.Animation = Field<string>(map, "Animation");
            Validate(p);
            ValidateMedia(p);
            return p;
        }

        internal static T Field<T>(IDictionary<string, object> map, string key)
        {
            object value;
            if (!map.TryGetValue(key, out value) || !(value is T))
                throw new InvalidDataException("缺少字段或类型不正确，请检查 " + key + "。");
            return (T)value;
        }

        private static float Number(IDictionary<string, object> map, string key)
        {
            object value = map[key];
            if (!(value is int || value is decimal || value is double || value is long))
                throw new InvalidDataException(key + " 应填写数字。");
            return Convert.ToSingle(value);
        }

        private static JavaScriptSerializer Serializer()
        {
            return new JavaScriptSerializer { MaxJsonLength = MaxJson, RecursionLimit = 3 };
        }

        internal static IDictionary<string, object> ObjectMap(string json, Type schema)
        {
            // Only embedded media strings may be large. Reject wide or
            // nested collections before the serializer allocates their contents.
            int keys = 0, capacity = schema.GetFields().Length;
            bool quoted = false, opened = false;
            for (int i = 0; i < json.Length; i++)
            {
                char c = json[i];
                if (quoted && c == '\\') { i++; continue; }
                if (c == '"') { quoted = !quoted; continue; }
                if (quoted) continue;
                if (c == '{' && !opened) { opened = true; continue; }
                if (c == '[' || c == '{' || (c == ':' && ++keys > capacity))
                    throw new InvalidDataException("宠物包只接受一层对象，请检查嵌套或重复字段。");
            }
            IDictionary<string, object> map;
            try
            {
                // No type resolver. Never deserialize untrusted input into executable .NET types.
                map = Serializer().DeserializeObject(json) as IDictionary<string, object>;
            }
            catch (Exception ex)
            {
                throw new InvalidDataException("无法读取文件，请检查 JSON 格式。", ex);
            }
            if (map == null || map.Count != keys || map.Keys.Any(k => schema.GetField(k) == null))
                throw new InvalidDataException("请使用版本 1 的 JSON 对象，并去掉重复或未定义的字段。");
            return map;
        }

        internal static string ReadText(string path, int limit)
        {
            try { return Utf8.GetString(ReadBytes(path, limit)).TrimStart('\uFEFF'); }
            catch (DecoderFallbackException ex) { throw new InvalidDataException("请将文件保存为 UTF-8。", ex); }
        }

        internal static byte[] ReadBytes(string path, int limit)
        {
            using (var stream = File.OpenRead(path))
            {
                if (stream.Length > limit)
                    throw new InvalidDataException("文件过大。PNG 上限为 2 MiB，GLB 和 ZIP 上限为 12 MiB，宠物包上限为 17 MiB。");
                using (var reader = new BinaryReader(stream)) return reader.ReadBytes((int)stream.Length);
            }
        }

        // Write beside the destination, then swap in one step. A failed save leaves the old file intact.
        internal static void WriteJson(string path, object value, bool overwrite = true, JavaScriptSerializer serializer = null)
        {
            string target = Path.GetFullPath(path);
            string dir = Directory.CreateDirectory(Path.GetDirectoryName(target)).FullName;
            string temp = Path.Combine(dir, Guid.NewGuid().ToString("N") + ".tmp");
            try
            {
                File.WriteAllText(temp, (serializer??Serializer()).Serialize(value), Utf8);
                if (overwrite && File.Exists(target)) File.Replace(temp, target, null);
                else File.Move(temp, target);
            }
            finally { if (File.Exists(temp)) File.Delete(temp); }
        }
    }
}
