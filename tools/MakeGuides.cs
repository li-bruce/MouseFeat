// Run from the repository root. Supply a new destination to avoid overwriting art.
// & "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /codepage:65001 /r:System.Drawing.dll /out:build\MakeGuides.exe tools\MakeGuides.cs
// .\build\MakeGuides.exe build\fresh-templates
using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Drawing.Text;
using System.IO;
using System.Text;

static class MakeGuides
{
    const int Cell = 128;
    sealed class Strip
    {
        public string Action;
        public int Fps;
        public string[] Phases;
        public Strip(string action, int fps, string captions)
        {
            Action = action;
            Fps = fps;
            Phases = captions.Split(' ');
        }
    }

    // A timing suggestion, independent of the skeleton or species.
    static readonly Strip[] Strips = {
        new Strip("idle", 8, "平静 吸气 展开 最高 停顿 呼气 放松 回落"),
        new Strip("walk", 16, "起点 下压 推进 舒展 上扬 过渡 换侧 下压 推进 舒展 上扬 过渡"),
        new Strip("run", 20, "蓄力 加速 伸展 腾空 收回 落下 接触 缓冲"),
        new Strip("click", 20, "预备 蓄力 触碰 跟进 收回 复位"),
        new Strip("drag", 12, "抓住 拉紧 受力 回弹 稳定 收紧"),
        new Strip("roll", 24, "0° 30° 60° 90° 120° 150° 180° 210° 240° 270° 300° 330°"),
        new Strip("dizzy", 10, "正中 左倾 最左 回摆 过中 右倾 最右 回摆 微晃 站稳"),
        new Strip("sleep", 6, "合眼 吸气 微起 最高 停顿 呼气 微落 放松")
    };

    static void DrawGuide(Graphics g, string[] phases)
    {
        g.TextRenderingHint = TextRenderingHint.AntiAliasGridFit;
        using (Pen edge = new Pen(Color.FromArgb(210, 29, 99, 138)))
        using (Pen safe = new Pen(Color.FromArgb(188, 44, 148, 177)) { DashPattern = new float[] { 3, 3 } })
        using (Pen axis = new Pen(Color.FromArgb(143, 44, 148, 177)))
        using (Pen ground = new Pen(Color.FromArgb(220, 226, 126, 28), 1.5f))
        using (Pen target = new Pen(Color.FromArgb(246, 221, 54, 109), 1.5f))
        using (Brush bar = new SolidBrush(Color.FromArgb(222, 20, 48, 73)))
        using (Brush number = new SolidBrush(Color.FromArgb(255, 133, 239, 213)))
        using (Font label = new Font("Microsoft YaHei UI", 10f, FontStyle.Bold, GraphicsUnit.Pixel))
        using (Font index = new Font("Consolas", 11f, FontStyle.Bold, GraphicsUnit.Pixel))
        using (StringFormat format = new StringFormat { Alignment = StringAlignment.Far, LineAlignment = StringAlignment.Center })
        {
            for (int i = 0; i < phases.Length; i++)
            {
                g.ResetTransform();
                g.TranslateTransform(i * Cell, 0);
                g.SmoothingMode = SmoothingMode.None;
                g.DrawRectangle(edge, 0, 0, 127, 127);
                g.DrawRectangle(safe, 8, 8, 112, 112);
                g.DrawLine(axis, 64, 1, 64, 126);
                g.DrawLine(axis, 1, 64, 126, 64);
                g.DrawLine(ground, 8, 106, 120, 106);
                g.SmoothingMode = SmoothingMode.AntiAlias;
                g.DrawEllipse(target, 59, 59, 10, 10);
                g.DrawLine(target, 55, 64, 73, 64);
                g.DrawLine(target, 64, 55, 64, 73);
                if (phases[i] == null) continue;
                g.FillRectangle(bar, 1, 1, 126, 15);
                g.DrawString((i + 1).ToString("00") + " / " + phases.Length.ToString("00"), index, number, 3, 2);
                g.DrawString(phases[i], label, Brushes.White, new RectangleF(50, 0, 73, 16), format);
            }
        }
    }

    static void Save(string path, int count, string[] phases)
    {
        using (var image = new Bitmap(Cell * count, Cell, PixelFormat.Format32bppArgb))
        {
            using (Graphics g = Graphics.FromImage(image))
            {
                g.Clear(Color.Transparent);
                if (phases != null) DrawGuide(g, phases);
            }
            using (var stream = new FileStream(path, FileMode.CreateNew, FileAccess.Write))
                image.Save(stream, ImageFormat.Png);
        }
    }

    static int Main(string[] args)
    {
        if (args.Length != 1)
        {
            Console.Error.WriteLine("请指定一个新的模板输出目录。");
            return 1;
        }
        string blank = Path.Combine(args[0], "128px");
        string guides = Path.Combine(args[0], "guides");
        if (Directory.Exists(blank) || Directory.Exists(guides))
        {
            Console.Error.WriteLine("输出目录中已有模板，换一个空目录以免覆盖原有作品。");
            return 1;
        }
        Directory.CreateDirectory(blank);
        Directory.CreateDirectory(guides);
        var manifest = new StringBuilder();
        manifest.AppendLine("{").AppendLine("  \"version\": 1,").AppendLine("  \"name\": \"新朋友\",")
            .AppendLine("  \"cell\": 128,").AppendLine("  \"size\": 58,")
            .AppendLine("  \"anchor\": [0.5, 0.5],").AppendLine("  \"facing\": \"right\",")
            .AppendLine("  \"fps\": 12,").AppendLine("  \"actions\": {");
        for (int i = 0; i < Strips.Length; i++)
        {
            Strip strip = Strips[i];
            int count = strip.Phases.Length;
            Save(Path.Combine(blank, strip.Action + ".png"), count, null);
            Save(Path.Combine(guides, strip.Action + ".guide.png"), count, strip.Phases);
            manifest.AppendFormat("    \"{0}\": {{\"fps\": {1}}}", strip.Action, strip.Fps)
                .AppendLine(i == Strips.Length - 1 ? "" : ",");
        }
        Save(Path.Combine(guides, "cell.guide.png"), 1, new string[] { null });
        manifest.AppendLine("  }").AppendLine("}");
        File.WriteAllText(Path.Combine(blank, "pet.json"), manifest.ToString(), new UTF8Encoding(false));
        Console.WriteLine("已生成 8 个空白帧条、清单、8 组分格参考线和 1 张单帧参考线。");
        return 0;
    }
}
