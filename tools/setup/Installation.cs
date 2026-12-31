using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Security.Cryptography;

[assembly: InternalsVisibleTo("PackageChecks")]

namespace MouseFeat.Package
{
    // Test code supplies a disposable local-data root. The GUI always uses the OS known folder.
    internal sealed class Installation
    {
        const string Receipt = ".mousefeat-files";
        const string Header = "MouseFeat/1 ";
        readonly string root, programs;
        internal readonly string DirectoryPath;
        internal string Launcher { get { return Path.Combine(DirectoryPath, "MouseFeat.exe"); } }

        internal Installation(string localData)
        {
            if (String.IsNullOrWhiteSpace(localData) || !Path.IsPathRooted(localData))
                throw new IOException("无法确定当前用户的本地应用目录。");
            root = Path.GetFullPath(localData);
            programs = Path.Combine(root, "Programs");
            DirectoryPath = Path.Combine(programs, "MouseFeat");
        }

        static bool Exists(string path)
        {
            try {
                if ((File.GetAttributes(path) & FileAttributes.ReparsePoint) != 0)
                    throw new IOException("安装路径中包含链接，已停止操作。");
                return true;
            } catch (FileNotFoundException) { return false; }
              catch (DirectoryNotFoundException) { return false; }
        }

        static string Digest(Stream input)
        {
            using (var sha = SHA256.Create())
                return BitConverter.ToString(sha.ComputeHash(input)).Replace("-", "");
        }

        static void Require(bool ok)
        {
            if (!ok) throw new InvalidDataException(
                "目录中有其他文件，或安装记录与文件不一致。请先备份并移走原目录，随后重试。");
        }

        // A receipt identifies an installation, never provides paths for removal.
        static string Inspect(string path)
        {
            if (!Exists(path)) return null;
            var entries = Directory.GetFileSystemEntries(path);
            if (entries.Length == 0) return null;
            string file = Path.Combine(path, Receipt);
            Require(entries.Length == Bundle.Names.Length + 1 && Exists(file) && new FileInfo(file).Length < 4096);
            var lines = File.ReadAllLines(file);
            Require(lines.Length == entries.Length && lines[0].StartsWith(Header, StringComparison.Ordinal));
            string version = lines[0].Substring(Header.Length);
            Require(version.Length > 0 && version.Length < 80);
            for (int i = 0; i < Bundle.Names.Length; ++i) {
                string name = Bundle.Names[i];
                string source = Path.Combine(path, name);
                Require(Exists(source));
                using (var input = File.OpenRead(source))
                    Require(lines[i + 1] == Digest(input) + "  " + name);
            }
            return version;
        }

        internal string InstalledVersion()
        {
            Exists(root);
            Exists(programs);
            return Inspect(DirectoryPath);
        }

        internal bool MatchesBundle()
        {
            if (InstalledVersion() != Bundle.Version) return false;
            var lines = File.ReadAllLines(Path.Combine(DirectoryPath, Receipt));
            return Bundle.Names.Select((n, i) => Bundle.Hashes[i] + "  " + n).SequenceEqual(lines.Skip(1));
        }

        static void Extract(string path)
        {
            var lines = new string[Bundle.Names.Length + 1];
            lines[0] = Header + Bundle.Version;
            for (int i = 0; i < Bundle.Names.Length; ++i) {
                string name = Bundle.Names[i];
                using (var input = typeof(Installation).Assembly.GetManifestResourceStream(name)) {
                    if (input == null || Digest(input) != Bundle.Hashes[i])
                        throw new InvalidDataException("内嵌文件校验失败，请重新获取安装包。");
                    input.Position = 0;
                    using (var output = File.Open(Path.Combine(path, name), FileMode.CreateNew, FileAccess.Write))
                        input.CopyTo(output);
                }
                lines[i + 1] = Bundle.Hashes[i] + "  " + name;
            }
            using (var writer = new StreamWriter(File.Open(Path.Combine(path, Receipt), FileMode.CreateNew)))
                foreach (string line in lines) writer.WriteLine(line);
            Require(Inspect(path) == Bundle.Version);
        }

        void EnsureIdle()
        {
            const string warning = "请先关闭工坊，再从托盘退出桌宠，然后重试。";
            foreach (string name in Bundle.Names.Where(n => n.EndsWith(".exe", StringComparison.OrdinalIgnoreCase))) {
                foreach (var proc in Process.GetProcessesByName(Path.GetFileNameWithoutExtension(name))) {
                    using (proc) {
                        string location;
                        try { location = proc.MainModule.FileName; }
                        catch (InvalidOperationException) { continue; }
                        catch (System.ComponentModel.Win32Exception) { continue; }
                        if (String.Equals(location, Path.Combine(DirectoryPath, name), StringComparison.OrdinalIgnoreCase))
                            throw new IOException(warning);
                    }
                }
            }
            foreach (string name in Bundle.Names.Concat(new[] { Receipt })) {
                try {
                    using (File.Open(Path.Combine(DirectoryPath, name), FileMode.Open, FileAccess.ReadWrite, FileShare.None)) {}
                } catch (IOException) { throw new IOException(warning); }
            }
        }

        static void RemoveKnownFiles(string path)
        {
            // No recursive removal, even from the randomly named stage and backup directories.
            if (!Exists(path)) return;
            foreach (string name in Bundle.Names.Concat(new[] { Receipt })) {
                string file = Path.Combine(path, name);
                if (Exists(file)) File.Delete(file);
            }
            Directory.Delete(path, false);
        }

        string SideDirectory()
        {
            string path = DirectoryPath + "." + Guid.NewGuid().ToString("N");
            Require(!Exists(path));
            return path;
        }

        internal void Install()
        {
            string version = InstalledVersion();
            if (version != null) EnsureIdle();
            string stage = SideDirectory(), backup = SideDirectory();
            Directory.CreateDirectory(stage);
            try {
                Extract(stage);
                Require(InstalledVersion() == version);
                bool existed = Exists(DirectoryPath);
                if (existed) Directory.Move(DirectoryPath, backup);
                try { Directory.Move(stage, DirectoryPath); }
                catch {
                    if (existed) Directory.Move(backup, DirectoryPath);
                    throw;
                }
                if (existed) {
                    Require(Inspect(backup) == version);
                    RemoveKnownFiles(backup);
                }
            } finally { RemoveKnownFiles(stage); }
        }

        internal void Uninstall()
        {
            string version = InstalledVersion();
            if (version == null) throw new IOException("当前用户没有安装 MouseFeat。");
            EnsureIdle();
            string previous = SideDirectory();
            Directory.Move(DirectoryPath, previous);
            Require(Inspect(previous) == version);
            RemoveKnownFiles(previous);
        }
    }
}
