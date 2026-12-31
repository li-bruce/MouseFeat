using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Text;

namespace MouseFeat
{
    internal static class PackChecks
    {
        public static void Run()
        {
            string previous = Environment.GetEnvironmentVariable("MOUSEFEAT_DATA");
            string scratch = Directory.CreateDirectory(Path.Combine(Path.GetTempPath(),
                "MouseFeat-check-" + Guid.NewGuid().ToString("N"))).FullName;
            try
            {
                Environment.SetEnvironmentVariable("MOUSEFEAT_DATA", scratch);
                CheckPacks(scratch);
                CheckPng(scratch);
                CheckAnimation(scratch);
                CheckSettings(scratch);
                CheckScenes(scratch);
            }
            finally
            {
                Environment.SetEnvironmentVariable("MOUSEFEAT_DATA", previous);
                Directory.Delete(scratch, true);
            }
        }

        private static void CheckPacks(string scratch)
        {
            Pet[] pets = Packs.BuiltIns();
            Check(pets.Select(x => x.Name).SequenceEqual(new[] { "墨团", "枫糖", "雪绒" }), "original names");
            Check(Packs.Decode(pets[0]) == null, "procedural pet has no image");
            Reject(() => Packs.Save(pets[0]));
            Reject(() => Packs.Remove(pets[1]));
            pets[0].Name = "B";
            Check(Packs.BuiltIns()[0].Name == "墨团", "editing must not change built-in");
            Pet p = pets[0].Copy();
            Packs.Save(p);
            p.Name = "A";
            Packs.Save(p);
            p.Body = "#ABE133";
            Packs.Save(p);
            Check(Packs.Custom().Select(x => x.Name).SequenceEqual(new[] { "A", "B" }), "save, replace, sort");
            Check(Packs.Custom()[0].Body == p.Body, "updated color");
            p.Name = "../escape";
            Reject(() => Packs.Save(p));
            Reject(() => Packs.Remove(p));
            p.Name = "x:y";
            Reject(() => Packs.Save(p));
            p.Name = "A";
            p.Body = "red";
            Reject(() => Packs.Save(p));
            p.Body = "#13002F";
            p.Bulk = float.NaN;
            Reject(() => Packs.Save(p));
            p.Bulk = 1;
            p.Ears = "unknown";
            Reject(() => Packs.Save(p));
            Check(Packs.Custom()[0].Body == "#ABE133", "failed update preserves original");
            Packs.Remove(p);
            string path = Path.Combine(scratch, "example.pet.json");
            Packs.Export(pets[2], path);
            Check(Packs.Read(path).Name == "雪绒", "export preserves original name");
            string valid = File.ReadAllText(path);
            foreach (string bad in new[] { "[]", "{", "{}", valid.Replace("\"Version\":1", "\"Version\":2"),
                "{\"Name\":\"重复\"," + valid.Substring(1), "{\"Script\":\"x\"," + valid.Substring(1),
                valid.Replace("\"Image\":null", "\"Image\":\"invalid\""),
                valid.Replace("\"TailLength\":", "\"TailLength\":{} , \"X\":") })
            {
                File.WriteAllText(path, bad);
                Reject(() => Packs.Read(path));
            }
            File.WriteAllText(Path.Combine(Packs.Folder, "pet-damaged.pet.json"), "broken");
            Check(Packs.Custom().Single().Name == "B", "damaged pack isolation");
            using (FileStream invalid = File.Create(path)) invalid.SetLength(17 * 1024 * 1024 + 1);
            Reject(() => Packs.Read(path));
            Reject(() => Packs.FromZip(path));
            p = pets[0].Copy();
            p.Animation = "bad base64";
            Reject(() => Packs.Save(p));
            p.Image = "AAAA";
            p.Animation = "AAAA";
            Reject(() => Packs.Save(p));
        }

        private static void CheckPng(string scratch)
        {
            string path = Path.Combine(scratch, "贴纸.png");
            using (Bitmap image = new Bitmap(12, 8))
            {
                image.Save(path, ImageFormat.Png);
                Reject(() => Packs.FromPng(path)); // Invisible sticker.
                image.SetPixel(3, 4, Color.FromArgb(127, 0, 255, 0));
                image.Save(path, ImageFormat.Png);
            }
            Pet sticker = Packs.FromPng(path);
            Packs.Save(sticker);
            byte[] bytes = File.ReadAllBytes(path);
            File.Delete(path);
            using (Bitmap sheet = Sticker.Sheet(bytes, 12, 8))
                Check(sheet.GetPixel(3, 4).A == 127, "animation sheet alpha");
            Reject(() => Sticker.Sheet(bytes, 8, 12));
            Reject(() => Sticker.Sheet(bytes, 0, 0));
            Reject(() => Sticker.Sheet(new byte[6 * 1024 * 1024 + 1], 12, 8));
            Pet loaded = Packs.Custom().Single(x => x.Name == "贴纸");
            using (Bitmap copy = Packs.Decode(loaded))
            {
                Check(copy.Width == 12 && copy.Height == 8, "source dimensions");
                Check(copy.GetPixel(3, 4).A == 127 && copy.GetPixel(0, 0).A == 0, "preserve alpha");
            }
            bytes[18] = 5; // Width > 1024, checked before invoking the decoder.
            File.WriteAllBytes(path, bytes);
            Reject(() => Packs.FromPng(path));
            File.WriteAllBytes(path, Encoding.UTF8.GetBytes("not a png"));
            Reject(() => Packs.FromPng(path));
            File.WriteAllBytes(path, new byte[2 * 1024 * 1024 + 1]);
            Reject(() => Packs.FromPng(path));
        }

        private static void CheckAnimation(string scratch)
        {
            string path = Path.Combine(scratch, "animation.zip");
            using (var zip = new ZipArchive(File.Create(path), ZipArchiveMode.Create))
            {
                using (var text = new StreamWriter(zip.CreateEntry("pet.json").Open()))
                    text.Write("{\"version\":1,\"name\":\"两帧小球\",\"cell\":32}");
                using (var image = new Bitmap(64, 32))
                using (var stream = zip.CreateEntry("idle.png").Open())
                {
                    image.SetPixel(12, 8, Color.Red);
                    image.SetPixel(46, 9, Color.Blue);
                    image.Save(stream, ImageFormat.Png);
                }
            }
            Pet p = Packs.FromZip(path);
            File.Delete(path);
            Check(p.Name == "两帧小球" && !string.IsNullOrEmpty(p.Animation), "zip import");
            p.Name = "改名的小球";
            Packs.Save(p);
            string json = Path.Combine(scratch, "animation.pet.json");
            Packs.Export(p, json);
            Check(Packs.Read(json).Animation == p.Animation, "zip round trip");
            File.WriteAllText(json, File.ReadAllText(json).Replace(p.Animation, "AA=="));
            Reject(() => Packs.Read(json));
            p.Animation = "AA==";
            Reject(() => Packs.Export(p, json));
            Reject(() => Packs.Save(p));
            Check(Packs.Custom().Any(x => x.Name == p.Name), "failed zip update preserves previous pet");
        }

        private static void CheckSettings(string scratch)
        {
            Options opt = Packs.LoadOptions();
            Check(opt.Size == 100 && opt.Selected == "黑炭" && opt.FullCat && opt.Cat3D && opt.Scene == "" &&
                opt.ChasePlay && opt.ScenePointer == "laser" && opt.StartupMode == "" && opt.FreeMode == 1 &&
                opt.Distance==15 && opt.Response==18 && ActivityPolicy.ArrivalWeights(opt).SequenceEqual(new[]{4,2,4}),
                "first launch uses the complete 3D cat and its original pursuit settings");
            File.WriteAllText(Path.Combine(scratch,"options.json"),"{\"Selected\":\"黑炭\",\"Cat3D\":true}");
            Check(!Packs.LoadOptions().FullCat,"a personal namesake keeps its own identity");
            File.WriteAllText(Path.Combine(scratch,"options.json"),
                "{\"Scene\":\"laser\",\"Cat3D\":true,\"ScenePointer\":\"none\",\"StartupMode\":\"off\",\"SceneResponse\":24,\"SceneQuietRadius\":41}");
            var upgrade=Packs.LoadOptions();
            Check(upgrade.FullCat && upgrade.Scene=="" && upgrade.Selected=="黑炭" && upgrade.ChasePlay &&
                upgrade.Response==24 && upgrade.Distance==15 && upgrade.QuietRadius==41 &&
                upgrade.StartupMode=="off" && upgrade.ScenePointer=="none","legacy laser preferences migrate in memory");
            File.WriteAllText(Path.Combine(scratch,"options.json"),"{\"Selected\":\"墨团\",\"StartupMode\":\"off\"}");
            var old=Packs.LoadOptions();
            Check(!old.Cat3D && old.Selected=="墨团" && old.StartupMode=="off","legacy 2D selection survives upgrade");
            Check(old.QuietRadius==18 && old.SceneQuietRadius==18,"legacy quiet radius defaults");
            File.WriteAllText(Path.Combine(scratch,"options.json"),
                "{\"Selected\":\"B\",\"Scene\":\"fish\",\"QuietRadius\":2,\"SceneQuietRadius\":82}");
            var bounded=Packs.LoadOptions();
            Check(bounded.Selected=="B" && bounded.QuietRadius==4 && bounded.EffectiveQuietRadius==48,
                "clamping an edited local radius keeps the desktop selection");
            opt.Size = 60;
            opt.Distance = 80;
            opt.EffectiveQuietRadius = 48;
            opt.Response = 0;
            opt.Sleep = 120;
            opt.Outline = false;
            opt.Gestures = false;
            opt.Cat3D = true;
            opt.Selected = "B";
            Packs.SaveOptions(opt);
            Options copy = Packs.LoadOptions();
            Check(copy.Size == 60 && copy.Distance == 80 && copy.Response == 0 && copy.Sleep == 120 &&
                copy.QuietRadius == 48 && copy.SceneQuietRadius == 18 &&
                !copy.Outline && !copy.Gestures && copy.Cat3D && copy.Selected == "B", "settings round trip");
            foreach (int invalid in new[] { 3, 49 })
            {
                Reject(() => Packs.SaveOptions(new Options { QuietRadius = invalid }));
                Reject(() => LocalScenes.Save(new Options { Scene = "fish", SceneName = "pond", SceneQuietRadius = invalid }));
            }
            var project=ProjectProfile.Snapshot(Packs.BuiltIns()[1],new Options{QuietRadius=31},"Fox");
            string profile=project.Profile;
            project.Profile=profile.Replace("\"QuietRadius\":31","\"QuietRadius\":88");
            Reject(() => ProjectProfile.Read(project,new Options()));
            project.Profile=profile.Replace("\"QuietRadius\":31,", "").Replace(",\"QuietRadius\":31", "");
            var legacy=new Options();
            ProjectProfile.Read(project,legacy);
            Check(legacy.EffectiveQuietRadius==18,"older projects use the default radius");
            opt.Size = 201;
            Reject(() => Packs.SaveOptions(opt));
            Check(Packs.LoadOptions().Size == 60, "preserve settings");
            File.WriteAllText(Path.Combine(scratch, "options.json"), "{");
            Check(Packs.LoadOptions().Size == 100, "settings recovery");
        }

        private static void CheckScenes(string scratch)
        {
            File.WriteAllText(Path.Combine(scratch, "options.json"),
                "{\"Scene\":\"fish\",\"Selected\":\"B\",\"Response\":18,\"Distance\":48}");
            Options opt = Packs.LoadOptions();
            Check(!opt.Cat3D && opt.Selected == "B" && opt.Scene == "fish" && opt.Response == 18 && opt.Distance == 48 &&
                opt.SceneName == "" && opt.ScenePointer == "" && opt.SceneResponse == -1 && opt.SceneDistance == -1,
                "legacy scene settings");
            opt.SceneName = "Lake";
            opt.ScenePointer = "wand";
            opt.SceneResponse = 100;
            opt.SceneDistance = 0;
            opt.QuietRadius = 35;
            opt.EffectiveQuietRadius = 4;
            opt.Size = 155;
            opt.Sleep = 45;
            opt.Outline = opt.Economy = opt.Gestures = false;
            Packs.SaveOptions(opt);
            Options active = Packs.LoadOptions();
            Check(active.SceneName == "Lake" && active.ScenePointer == "wand" && active.SceneResponse == 100 &&
                active.QuietRadius == 35 && active.EffectiveQuietRadius == 4 &&
                active.SceneDistance == 0 && active.Response == 18 && active.Distance == 48, "active scene overrides");
            LocalScenes.Save(active);
            string dir = Path.Combine(scratch, "Scenes");
            string path = Path.Combine(dir, "scene-Lake.json");
            string saved = File.ReadAllText(path);
            foreach (string key in new[] { "Selected", "Gestures", "Distance", "Response", "QuietRadius", "EffectiveQuietRadius" })
                Check(!saved.Contains("\"" + key + "\""), "scene excludes global " + key);
            Reject(() => LocalScenes.Save(new Options { Scene = "laser", SceneName = "lake" }));
            Check(File.ReadAllText(path) == saved, "duplicate scene preserves original");
            foreach (string name in new[] { "", "../escape", "黑猫追激光", "鱼群追饵" })
            {
                Reject(() => LocalScenes.Save(new Options { Scene = "laser", SceneName = name }));
                Reject(() => LocalScenes.Remove(name));
            }
            Reject(() => LocalScenes.Save(new Options { SceneName = "missing" }));
            Reject(() => LocalScenes.Save(new Options { Scene = "other", SceneName = "other" }));
            Reject(() => Packs.SaveOptions(new Options { ScenePointer = "unknown" }));
            Reject(() => Packs.SaveOptions(new Options { SceneResponse = -2 }));
            Reject(() => Packs.SaveOptions(new Options { SceneDistance = 81 }));
            Reject(() => LocalScenes.Save(new Options { Scene = "fish", SceneName = "bad", SceneResponse = 101 }));
            Reject(() => LocalScenes.Save(new Options { Scene = "laser", SceneName = "bad", SceneDistance = -2 }));
            File.WriteAllText(Path.Combine(dir, "scene-broken.json"), "{");
            File.WriteAllText(Path.Combine(dir, "scene-wrong.json"), saved);
            File.WriteAllText(Path.Combine(dir, "scene-unknown.json"),
                saved.Replace("Lake", "unknown").Replace("{", "{\"Selected\":\"B\","));
            Options scene = LocalScenes.All().Single();
            Check(scene.Scene == "fish" && scene.SceneName == "Lake" && scene.ScenePointer == "wand" &&
                scene.EffectiveQuietRadius == 4 && scene.QuietRadius == 18 &&
                scene.SceneResponse == 100 && scene.SceneDistance == 0 && scene.Size == 155 && scene.Sleep == 45 &&
                !scene.Outline && !scene.Economy && scene.Gestures && scene.Response == 70 && scene.Distance == 12,
                "scene round trip and damaged file isolation");
            File.WriteAllText(path, saved.Replace("\"SceneQuietRadius\":4,", "").Replace(",\"SceneQuietRadius\":4", ""));
            Check(LocalScenes.All().Single().EffectiveQuietRadius == 18, "legacy personal scene radius");
            LocalScenes.Save(new Options { Scene = "laser", SceneName = "Arc", Cat3D = true });
            Check(LocalScenes.All().Select(x => x.SceneName).SequenceEqual(new[] { "Arc", "Lake" }), "scene order");
            LocalScenes.Remove("Lake");
            Options arc = LocalScenes.All().Single();
            Check(arc.Cat3D && arc.SceneResponse == -1 && !File.Exists(path), "scene removal, 3D and defaults");
            string arcPath = Path.Combine(dir, "scene-Arc.json");
            string json = File.ReadAllText(arcPath);
            File.WriteAllText(arcPath, json.Replace("\"Cat3D\":true", "\"Cat3D\":1"));
            Check(LocalScenes.All().Length == 0, "scene rejects non-boolean mode");
            File.WriteAllText(arcPath, json.Replace(",\"Cat3D\":true", "").Replace("\"Cat3D\":true,", ""));
            Check(!LocalScenes.All().Single().Cat3D, "legacy scene defaults to 2.5D");
        }

        private static void Reject(Action action)
        {
            try { action(); }
            catch (InvalidDataException) { return; }
            throw new Exception("A malformed pack or invalid setting was accepted.");
        }

        private static void Check(bool ok, string subject)
        {
            if (!ok) throw new Exception("Pack check failed: " + subject);
        }
    }
}
