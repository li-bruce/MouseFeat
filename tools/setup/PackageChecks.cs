using System;
using System.IO;
using System.Linq;

namespace MouseFeat.Package
{
    internal static class PackageChecks
    {
        static void Require(bool value, string message)
        {
            if (!value) throw new Exception(message);
        }

        static void ExpectRefusal(Action action)
        {
            try { action(); }
            catch (IOException) { return; }
            catch (InvalidDataException) { return; }
            throw new Exception("Expected a safe refusal.");
        }

        static int Main()
        {
            try {
                // Reference the actual built EXE. The GUI, app and resident are never launched.
                var here = AppDomain.CurrentDomain.BaseDirectory;
                var root = Path.Combine(here, "trial-" + Guid.NewGuid().ToString("N"));
                var target = new Installation(root);
                string data = Directory.CreateDirectory(Path.Combine(root, "MouseFeat")).FullName;
                string config = Path.Combine(data, "options.json");
                File.WriteAllText(config, "synthetic profile");
                string foreign = Path.Combine(target.DirectoryPath, "unrelated.txt");
                Directory.CreateDirectory(target.DirectoryPath);
                File.WriteAllText(foreign, "keep");
                ExpectRefusal(target.Install);
                ExpectRefusal(target.Uninstall);
                Require(File.ReadAllText(foreign) == "keep", "Unrelated directory modified.");
                File.Delete(foreign);
                target.Install();
                Require(target.MatchesBundle(), "Package and installation differ.");
                Require(typeof(Installation).Assembly.GetManifestResourceNames().OrderBy(s => s)
                    .SequenceEqual(Bundle.Names.OrderBy(s => s)), "Unexpected package resources.");
                foreach (string name in Bundle.Names)
                    Require(File.ReadAllBytes(Path.Combine(here, name)).SequenceEqual(
                        File.ReadAllBytes(Path.Combine(target.DirectoryPath, name))), "A file changed during extraction.");
                target.Install();
                Require(target.MatchesBundle(), "Failed to reinstall.");
                using (File.Open(target.Launcher, FileMode.Open, FileAccess.Read, FileShare.Read)) {
                    ExpectRefusal(target.Install);
                    ExpectRefusal(target.Uninstall);
                }
                File.WriteAllText(foreign, "keep");
                ExpectRefusal(target.Install);
                ExpectRefusal(target.Uninstall);
                Require(File.ReadAllText(foreign) == "keep", "Additional files modified.");
                File.Delete(foreign);
                var receipt = Path.Combine(target.DirectoryPath, ".mousefeat-files");
                var old = File.ReadAllLines(receipt);
                old[0] = "MouseFeat/1 0.14.4-test";
                File.WriteAllLines(receipt, old);
                Require(!target.MatchesBundle(), "Stale version accepted.");
                target.Install();
                Require(target.MatchesBundle(), "Failed to upgrade.");
                File.AppendAllText(target.Launcher, "changed");
                ExpectRefusal(target.Install);
                ExpectRefusal(target.Uninstall);
                File.Copy(Path.Combine(here, "MouseFeat.exe"), target.Launcher, true);
                target.Uninstall();
                Require(!Directory.Exists(target.DirectoryPath), "Uninstall incomplete.");
                Require(Directory.GetFileSystemEntries(Path.GetDirectoryName(target.DirectoryPath)).Length == 0,
                    "Unexpected stage or backup left behind.");
                Require(File.ReadAllText(config) == "synthetic profile", "Profile changed.");
                target.Install();
                Require(target.MatchesBundle(), "Failed to install into a missing directory.");
                target.Uninstall();
                Console.WriteLine("PASS: package resources, install, hash checks, reinstall, lock/foreign/tamper refusal, version update, uninstall, profile retention.");
                return 0;
            } catch (Exception ex) {
                Console.Error.WriteLine(ex);
                return 1;
            }
        }
    }
}
