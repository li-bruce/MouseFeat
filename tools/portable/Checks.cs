using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Threading.Tasks;

namespace MouseFeat.Package
{
    internal static class Checks
    {
        static void Require(bool ok, string why)
        {
            if (!ok) throw new Exception(why);
        }

        static void Reject(string root)
        {
            try { Launcher.Prepare(root, new string[0]); }
            catch (InvalidDataException) { return; }
            throw new Exception("An unverified runtime was accepted.");
        }

        // Prepare the actual packaged files without opening the user's desktop.
        static int Main()
        {
            try {
                var here = AppDomain.CurrentDomain.BaseDirectory;
                string root = Path.Combine(here, "试运行 " + Guid.NewGuid().ToString("N"));
                var profile = Directory.CreateDirectory(Path.Combine(root, "MouseFeat"));
                string settings = Path.Combine(profile.FullName, "options.json");
                File.WriteAllText(settings, "user data");
                var target = Launcher.CachePath(root);
                Require(typeof(Launcher).Assembly.GetManifestResourceNames().OrderBy(n => n)
                    .SequenceEqual(Bundle.Names.OrderBy(n => n)), "Unexpected resource.");
                Require(typeof(Launcher).Assembly.GetType("MouseFeat.Package.Installation") == null,
                    "Installer included in portable EXE.");
                var cold = Stopwatch.StartNew();
                Parallel.For(0, 3, i => {
                    var start = Launcher.Prepare(root, new string[0]);
                    Require(!start.UseShellExecute && start.WorkingDirectory == target &&
                        start.FileName == Path.Combine(target, "MouseFeat.exe") && start.Arguments == "",
                        "Default launch is not the normal resident.");
                });
                cold.Stop();
                var cache = Path.GetDirectoryName(target);
                Require(Directory.GetFileSystemEntries(cache).Length == 1, "Unexpected stage left behind.");
                foreach (string name in Bundle.Names)
                    Require(File.ReadAllBytes(Path.Combine(target, name)).SequenceEqual(
                        File.ReadAllBytes(Path.Combine(here, name))), "Runtime differs from input.");
                var resident = Path.Combine(target, "MouseFeat.exe");
                var modified = File.GetLastWriteTimeUtc(resident);
                var timer = Stopwatch.StartNew();
                using (File.OpenRead(resident)) {
                    var again = Launcher.Prepare(root, new[] { "--tray", "--2d", "--3d", "unknown", "--probe" });
                    Require(again.Arguments == "--tray --2d --3d", "Unexpected argument forwarded.");
                }
                timer.Stop();
                Require(File.GetLastWriteTimeUtc(resident) == modified, "Cache rewritten.");
                string extra = Path.Combine(target, "foreign.dll");
                File.WriteAllText(extra, "keep");
                Reject(root);
                Require(File.ReadAllText(extra) == "keep", "Unexpected file changed.");
                File.Delete(extra);
                File.AppendAllText(resident, "changed");
                Reject(root);
                File.Delete(resident);
                Reject(root);
                Require(File.ReadAllText(settings) == "user data" &&
                    Directory.GetFileSystemEntries(root).Length == 2, "Profile or install directories changed.");
                Console.WriteLine("PASS portable resources, Unicode paths, 3 concurrent first runs ({0} ms), warm reuse ({1} ms), flags, tamper refusal and profile retention.",
                    cold.ElapsedMilliseconds, timer.ElapsedMilliseconds);
                return 0;
            } catch (Exception ex) {
                Console.Error.WriteLine(ex);
                return 1;
            }
        }
    }
}
