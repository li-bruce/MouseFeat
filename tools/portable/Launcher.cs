using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Security.Cryptography;
using System.Text;
using System.Windows.Forms;

[assembly: InternalsVisibleTo("PackageChecks")]

namespace MouseFeat.Package
{
    // The bootstrapper exits as soon as the normal Rust resident has started.
    // That resident owns the single-instance lock, tray and workshop launches.
    internal static class Launcher
    {
        static string Digest(Stream stream)
        {
            using (var sha = SHA256.Create())
                return BitConverter.ToString(sha.ComputeHash(stream)).Replace("-", "");
        }

        static bool Exists(string path)
        {
            try {
                if ((File.GetAttributes(path) & FileAttributes.ReparsePoint) != 0)
                    throw new IOException("运行缓存包含链接，请移走链接后重试。");
                return true;
            } catch (FileNotFoundException) { return false; }
              catch (DirectoryNotFoundException) { return false; }
        }

        // A new bundle never overwrites a running copy or a different build
        // of the same version. Profiles stay in their usual MouseFeat folder.
        internal static string CachePath(string localData)
        {
            if (String.IsNullOrWhiteSpace(localData) || !Path.IsPathRooted(localData))
                throw new IOException("未找到当前用户的本地应用目录。");
            var manifest = Bundle.Names.Select((n, i) => Bundle.Hashes[i] + "  " + n);
            using (var bytes = new MemoryStream(Encoding.UTF8.GetBytes(String.Join("\n", manifest))))
                return Path.Combine(Path.GetFullPath(localData), "MouseFeat.Portable",
                    Bundle.Version + "-" + Digest(bytes).Substring(0, 24));
        }

        static void Verify(string folder)
        {
            bool valid = Exists(folder) && Directory.GetFileSystemEntries(folder).Length == Bundle.Names.Length;
            for (int i = 0; valid && i < Bundle.Names.Length; ++i) {
                string path = Path.Combine(folder, Bundle.Names[i]);
                valid = Exists(path);
                if (valid) using (var file = File.OpenRead(path)) valid = Digest(file) == Bundle.Hashes[i];
            }
            if (!valid) throw new InvalidDataException(
                "运行缓存与此版本不一致。请退出桌宠和工坊，移走以下缓存目录后重新启动。" +
                Environment.NewLine + folder);
        }

        internal static ProcessStartInfo Prepare(string localData, string[] args)
        {
            string target = CachePath(localData);
            string cache = Path.GetDirectoryName(target);
            Exists(localData);
            if (!Exists(cache)) Directory.CreateDirectory(cache);
            if (!Exists(target)) {
                // Publish only a complete, verified set. A concurrent first
                // launch can safely win the rename while we are extracting.
                string stage = Path.Combine(cache, Guid.NewGuid().ToString("N"));
                Directory.CreateDirectory(stage);
                try {
                    foreach (string name in Bundle.Names) {
                        using (var input = typeof(Launcher).Assembly.GetManifestResourceStream(name)) {
                            if (input == null) throw new InvalidDataException("程序缺少运行文件，请重新下载。");
                            using (var output = File.Open(Path.Combine(stage, name), FileMode.CreateNew, FileAccess.Write))
                                input.CopyTo(output);
                        }
                    }
                    Verify(stage);
                    try { Directory.Move(stage, target); }
                    catch (IOException) { if (!Exists(target)) throw; }
                } finally {
                    // Only our unpublished workspace can be removed here.
                    if (Exists(stage)) {
                        foreach (string name in Bundle.Names) File.Delete(Path.Combine(stage, name));
                        Directory.Delete(stage, false);
                    }
                }
            }
            Verify(target);
            var flags = new[] { "--tray", "--paused", "--2d", "--3d", "--exit" };
            return new ProcessStartInfo(Path.Combine(target, "MouseFeat.exe"),
                String.Join(" ", args.Where(a => flags.Contains(a)))) {
                UseShellExecute = false, WorkingDirectory = target
            };
        }

        [STAThread]
        static int Main(string[] args)
        {
            try {
                var start = Prepare(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), args);
                using (Process.Start(start)) {}
                return 0;
            } catch (Exception e) {
                MessageBox.Show(e.GetBaseException().Message, "MouseFeat", MessageBoxButtons.OK, MessageBoxIcon.Warning);
                return 1;
            }
        }
    }
}
