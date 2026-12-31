using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Threading;
using System.Windows.Forms;

namespace MouseFeat.Package
{
    internal sealed class PackageWindow : Form
    {
        readonly Installation installation;
        readonly Label status;
        readonly Button install, open, remove;

        PackageWindow(Installation target)
        {
            installation = target;
            Text = "MouseFeat  ·  " + Bundle.Version;
            Font = new Font("Microsoft YaHei UI", 10);
            BackColor = Color.FromArgb(246, 245, 241);
            ForeColor = Color.FromArgb(36, 52, 49);
            AutoScaleMode = AutoScaleMode.Font;
            AutoSize = true;
            AutoSizeMode = AutoSizeMode.GrowAndShrink;
            FormBorderStyle = FormBorderStyle.FixedDialog;
            StartPosition = FormStartPosition.CenterScreen;
            MaximizeBox = false;
            Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath);
            var stack = new FlowLayoutPanel { AutoSize = true, FlowDirection = FlowDirection.TopDown,
                WrapContents = false, Padding = new Padding(18) };
            Controls.Add(stack);
            status = new Label { AutoSize = true, Font = new Font(Font.FontFamily, 14, FontStyle.Bold),
                Margin = new Padding(3, 0, 3, 10) };
            stack.Controls.Add(status);
            stack.Controls.Add(new Label { Text = "仅供当前用户使用，不设置开机启动。\n升级和卸载时保留宠物、模型与个人设置。\n\n程序目录", AutoSize = true });
            stack.Controls.Add(new TextBox { Text = target.DirectoryPath, ReadOnly = true, Width = 460,
                BackColor = Color.White, Margin = new Padding(3, 4, 3, 10) });
            stack.Controls.Add(new Label { Text = "保留此安装包，之后可再次打开以更新或卸载。", AutoSize = true });
            var row = new FlowLayoutPanel { AutoSize = true, Margin = new Padding(0, 16, 0, 0) };
            stack.Controls.Add(row);
            install = new Button { AutoSize = true };
            open = new Button { Text = "打开工坊", AutoSize = true };
            remove = new Button { Text = "卸载", AutoSize = true };
            row.Controls.AddRange(new Control[] { install, open, remove });
            foreach (Button b in row.Controls) {
                b.FlatStyle = FlatStyle.Flat;
                b.FlatAppearance.BorderSize = 0;
                b.Padding = new Padding(14, 3, 14, 3);
            }
            install.Click += delegate { TryChange(installation.Install); };
            remove.Click += delegate {
                if (MessageBox.Show(this, "卸载 MouseFeat？宠物、模型与个人设置将保留。",
                    Text, MessageBoxButtons.OKCancel, MessageBoxIcon.Question, MessageBoxDefaultButton.Button2)
                    == DialogResult.OK) TryChange(installation.Uninstall);
            };
            open.Click += delegate {
                TryChange(delegate {
                    if (!installation.MatchesBundle()) throw new IOException("程序已更改，请更新后再打开。");
                    using (Process.Start(new ProcessStartInfo(target.Launcher) {
                        WorkingDirectory = target.DirectoryPath, UseShellExecute = false })) {}
                    Close();
                });
            };
            RefreshState();
        }

        void TryChange(Action action)
        {
            try {
                action();
                if (!IsDisposed) RefreshState();
            } catch (Exception ex) { MessageBox.Show(this, ex.Message, Text, MessageBoxButtons.OK, MessageBoxIcon.Warning); }
        }

        void RefreshState()
        {
            string version = installation.InstalledVersion();
            status.Text = version == null ? "安装 MouseFeat" : "已安装 MouseFeat  ·  " + version;
            remove.Enabled = version != null;
            open.Enabled = version != null && installation.MatchesBundle();
            install.Text = version == null ? "安装" : open.Enabled ? "重新安装" : "安装本包版本";
            AcceptButton = open.Enabled ? open : install;
            foreach (var b in new[] { install, open, remove }) {
                b.BackColor = b == AcceptButton ? Color.FromArgb(34, 77, 67) : Color.FromArgb(229, 233, 229);
                b.ForeColor = b == AcceptButton ? Color.White : ForeColor;
            }
        }

        [STAThread]
        static int Main()
        {
            try {
                Application.EnableVisualStyles();
                using (var mutex = new Mutex(false, @"Local\MouseFeat.Package")) {
                    try { if (!mutex.WaitOne(0)) throw new IOException("安装程序正在运行。"); }
                    catch (AbandonedMutexException) {}
                    try {
                        string root = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
                        Application.Run(new PackageWindow(new Installation(root)));
                    } finally { mutex.ReleaseMutex(); }
                }
                return 0;
            } catch (Exception ex) {
                MessageBox.Show(ex.Message, "MouseFeat", MessageBoxButtons.OK, MessageBoxIcon.Warning);
                return 1;
            }
        }
    }
}
