using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;

namespace MouseFeat
{
    internal static class Sticker
    {
        internal const int MaxBytes = 2 * 1024 * 1024;
        private static readonly byte[] Signature = { 137, 80, 78, 71, 13, 10, 26, 10 };

        internal static string Import(byte[] data)
        {
            byte[] png = StripMetadata(data);
            using (Bitmap image = Render(png))
            {
                if (!HasVisiblePixels(image)) throw new InvalidDataException("这张图完全透明，请换一张可见的 PNG。");
            }
            return Convert.ToBase64String(png);
        }

        internal static string Clean(string value) { return Import(FromBase64(value)); }
        internal static Bitmap Decode(string value) { return Render(StripMetadata(FromBase64(value))); }

        // Clips has already checked the aggregate pixel budget for the animation.
        internal static Bitmap Sheet(byte[] data, int width, int height)
        {
            if (width < 1 || height < 1) throw new InvalidDataException("帧表的宽和高都必须为正数。");
            if (data == null || data.Length > 6 * 1024 * 1024)
                throw new InvalidDataException("每张 PNG 帧表不能超过 6 MiB。");
            return Render(StripMetadata(data, width, height));
        }

        private static byte[] FromBase64(string value)
        {
            if (value.Length > 4 * ((MaxBytes + 2) / 3))
                throw new InvalidDataException("贴纸过大，请使用不超过 2 MiB 的 PNG。");
            try { return Convert.FromBase64String(value); }
            catch (FormatException ex) { throw new InvalidDataException("Image 需要 PNG 的 Base64 文本。", ex); }
        }

        private static uint UInt32(byte[] bytes, int pos)
        {
            return ((uint)bytes[pos] << 24) | ((uint)bytes[pos + 1] << 16) |
                ((uint)bytes[pos + 2] << 8) | bytes[pos + 3];
        }

        // Check dimensions before native decoding. Retain only the chunks needed
        // for a static PNG, including transparency, not comments, EXIF or profiles.
        private static byte[] StripMetadata(byte[] data, int sheetWidth = 0, int sheetHeight = 0)
        {
            if (data.Length < 33 || (sheetWidth == 0 && data.Length > MaxBytes)) throw InvalidPng();
            for (int i = 0; i < Signature.Length; ++i)
                if (data[i] != Signature[i]) throw InvalidPng();
            if (UInt32(data, 8) != 13 || Encoding.ASCII.GetString(data, 12, 4) != "IHDR")
                throw InvalidPng();
            uint width = UInt32(data, 16), height = UInt32(data, 20);
            if (sheetWidth > 0 && (width != sheetWidth || height != sheetHeight))
                throw new InvalidDataException("PNG 帧表尺寸与清单不一致。需要 " + sheetWidth + " × " + sheetHeight +
                    " 像素，实际为 " + width + " × " + height + " 像素。");
            if (sheetWidth == 0 && (width == 0 || height == 0 || width > 1024 || height > 1024))
                throw new InvalidDataException("贴纸的宽和高都应在 1 到 1024 像素之间。");

            using (var result = new MemoryStream(data.Length))
            {
                result.Write(data, 0, 33);
                int pos = 33;
                bool pixels = false;
                while (pos <= data.Length - 12)
                {
                    uint size = UInt32(data, pos);
                    if (size > data.Length - pos - 12) throw InvalidPng();
                    int length = (int)size + 12;
                    string chunk = Encoding.ASCII.GetString(data, pos + 4, 4);
                    if (chunk == "acTL" || chunk == "fcTL" || chunk == "fdAT")
                        throw new InvalidDataException("请选择单张静态 PNG，暂不支持动态 PNG。");
                    if (chunk == "IDAT") pixels = true;
                    if (chunk == "IDAT" || chunk == "IEND" || chunk == "PLTE" || chunk == "tRNS")
                        result.Write(data, pos, length);
                    else if ((data[pos + 4] & 32) == 0) throw InvalidPng();
                    pos += length;
                    if (chunk == "IEND")
                    {
                        if (!pixels || size != 0 || pos != data.Length) throw InvalidPng();
                        return result.ToArray();
                    }
                }
            }
            throw InvalidPng();
        }

        private static Bitmap Render(byte[] png)
        {
            Bitmap image = null;
            try
            {
                using (var stream = new MemoryStream(png, false))
                using (Image source = Image.FromStream(stream, false, true))
                {
                    image = new Bitmap(source.Width, source.Height, PixelFormat.Format32bppPArgb);
                    using (Graphics g = Graphics.FromImage(image))
                    {
                        g.CompositingMode = CompositingMode.SourceCopy;
                        g.DrawImageUnscaled(source, 0, 0);
                    }
                    return image;
                }
            }
            catch (Exception ex)
            {
                if (image != null) image.Dispose();
                throw new InvalidDataException("PNG 解码失败，请重新导出图片再试。", ex);
            }
        }

        private static bool HasVisiblePixels(Bitmap image)
        {
            var rect = new Rectangle(0, 0, image.Width, image.Height);
            BitmapData data = image.LockBits(rect, ImageLockMode.ReadOnly, image.PixelFormat);
            try
            {
                byte[] row = new byte[image.Width * 4];
                for (int y = 0; y < image.Height; ++y)
                {
                    Marshal.Copy(IntPtr.Add(data.Scan0, y * data.Stride), row, 0, row.Length);
                    for (int i = 3; i < row.Length; i += 4) if (row[i] != 0) return true;
                }
                return false;
            }
            finally { image.UnlockBits(data); }
        }

        private static InvalidDataException InvalidPng()
        {
            return new InvalidDataException("图片格式不正确，请选择完整的 PNG 文件。");
        }
    }
}
