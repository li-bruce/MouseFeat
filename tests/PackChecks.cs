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
            Check(opt.Size == 100 && opt.Selected == "墨团", "settings defaults");
            opt.Size = 60;
            opt.Distance = 80;
            opt.Response = 0;
            opt.Sleep = 120;
            opt.Outline = false;
            opt.Gestures = false;
            opt.Selected = "B";
            Packs.SaveOptions(opt);
            Options copy = Packs.LoadOptions();
            Check(copy.Size == 60 && copy.Distance == 80 && copy.Response == 0 && copy.Sleep == 120 &&
                !copy.Outline && !copy.Gestures && copy.Selected == "B", "settings round trip");
            opt.Size = 201;
            Reject(() => Packs.SaveOptions(opt));
            Check(Packs.LoadOptions().Size == 60, "preserve settings");
            File.WriteAllText(Path.Combine(scratch, "options.json"), "{");
            Check(Packs.LoadOptions().Size == 100, "settings recovery");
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
