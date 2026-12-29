// From the repo root, PowerShell / .NET Framework 4.8:
// $fx = "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319"
// $pets = Get-ChildItem pets\*.pet.json | ForEach-Object { "/resource:$($_.FullName),$($_.Name)" }
// & "$fx\csc.exe" /nologo /optimize+ /platform:x64 /codepage:65001 /out:build\PassPreview.exe /main:MouseFeat.PassPreview /r:System.Xaml.dll /r:System.Web.Extensions.dll /r:System.IO.Compression.dll "/r:$fx\WPF\WindowsBase.dll" "/r:$fx\WPF\PresentationCore.dll" @pets src\Animation\*.cs src\Desktop\*.cs src\Packs\Packs.cs src\Packs\Sticker.cs tools\PassPreview.cs
// .\build\PassPreview.exe
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.IO;
using System.Runtime.InteropServices;
using System.Windows.Media.Imaging;

namespace MouseFeat
{
    // Offline replay only. No system cursor is sampled, moved or replaced.
    internal static class PassPreview
    {
        const int W=640, H=324, Frames=270, Y=266;
        const float Scale=1.80f;
        // Two complete tail periods. 20 ms GIF tick / 13.3 ms simulation tick = 1.50x slower.
        const double Dt=4*Math.PI/(3.5*Frames);
        static readonly Color Mint=Color.FromArgb(216,242,233);
        static readonly Color Ink=Color.FromArgb(31,50,58);
        static readonly Rectangle All=new Rectangle(0,0,W,H);
        static readonly Point[] Arrow={new Point(0,0),new Point(3,26),new Point(9,20),
            new Point(15,31),new Point(20,28),new Point(14,17),new Point(23,16)};
        static double Travel(int k)
        {
            // A quick reversal, steady crossing, and gentle deceleration.
            const double duration=40, ramp=4;
            double t=Math.Max(0,Math.Min(duration,k));
            double distance=t<ramp?t*t/(2*ramp):t>duration-ramp?
                duration-ramp-(duration-t)*(duration-t)/(2*ramp):t-ramp*.5;
            return distance/(duration-ramp);
        }
        static int Pointer(int i)
        {
            return 458+(int)Math.Round(276*(Travel(i-169)-Travel(i-34)));
        }
        static void Cursor(Graphics g,int x)
        {
            var save=g.Save();
            g.SmoothingMode=SmoothingMode.AntiAlias;
            g.TranslateTransform(x,Y);
            using(var edge=new Pen(Color.White,4){LineJoin=LineJoin.Round})
            using(var fill=new SolidBrush(Ink))
            {
                g.DrawPolygon(edge,Arrow); g.FillPolygon(fill,Arrow);
            }
            g.Restore(save);
        }

        // Quantize each frame including the two fixed background and cursor colors.
        // Copy GDI+'s compressed image into a local palette GIF89a frame.
        static void Emit(BinaryWriter file,Bitmap frame,int index)
        {
            var bits=frame.LockBits(All,ImageLockMode.ReadOnly,PixelFormat.Format32bppRgb);
            try
            {
                var pixels=BitmapSource.Create(W,H,96,96,System.Windows.Media.PixelFormats.Bgr32,
                    null,bits.Scan0,bits.Stride*H,bits.Stride);
                var colors=new BitmapPalette(pixels,253).Colors;
                using(var indexed=new Bitmap(W,H,PixelFormat.Format8bppIndexed))
                using(var encoded=new MemoryStream())
                {
                    var pal=indexed.Palette;
                    var table=pal.Entries;
                    table[0]=Mint;table[1]=Ink;table[2]=Color.White;
                    for(int j=0;j<colors.Count;j++) table[j+3]=Color.FromArgb(colors[j].R,colors[j].G,colors[j].B);
                    indexed.Palette=pal;
                    int[] rgba=new int[W*H]; byte[] output=new byte[W*H];
                    Marshal.Copy(bits.Scan0,rgba,0,rgba.Length);
                    var lookup=new Dictionary<int,byte>();
                    for(int pos=0;pos<rgba.Length;pos++)
                    {
                        if(pos>0 && rgba[pos-1]==rgba[pos]) { output[pos]=output[pos-1];continue; }
                        if(lookup.TryGetValue(rgba[pos],out output[pos]))continue;
                        Color c=Color.FromArgb(rgba[pos]);
                        int nearest=int.MaxValue;
                        for(int j=0;j<colors.Count+3;j++)
                        {
                            int r=c.R-table[j].R,g=c.G-table[j].G,b=c.B-table[j].B;
                            int d=r*r+g*g+b*b;
                            if(d<nearest){nearest=d;output[pos]=(byte)j;if(d==0)break;}
                        }
                        lookup.Add(rgba[pos],output[pos]);
                    }
                    var data=indexed.LockBits(All,ImageLockMode.WriteOnly,PixelFormat.Format8bppIndexed);
                    Marshal.Copy(output,0,data.Scan0,output.Length);
                    indexed.UnlockBits(data);
                    indexed.Save(encoded,ImageFormat.Gif);
                    var gif=encoded.ToArray();
                    if(index==0)
                    {
                        file.Write(System.Text.Encoding.ASCII.GetBytes("GIF89a"));
                        file.Write((ushort)W);file.Write((ushort)H);
                        file.Write(new byte[]{0x70,0,0,0x21,0xff,11});
                        file.Write(System.Text.Encoding.ASCII.GetBytes("NETSCAPE2.0"));
                        file.Write(new byte[]{3,1,0,0,0});
                    }
                    int len=3*(2<<(gif[10]&7)), at=13+len;
                    while(gif[at]==0x21)
                    {
                        at+=2;
                        while(gif[at]!=0)at+=gif[at]+1;
                        at++;
                    }
                    if(gif[at]!=0x2c || (gif[10]&128)==0 || (gif[at+9]&128)!=0)
                        throw new InvalidDataException("Unexpected GIF palette.");
                    file.Write(new byte[]{0x21,0xf9,4,4,2,0,0,0});
                    file.Write(gif,at,9);
                    file.Write((byte)(0x80 | (gif[at+9]&64) | (gif[10]&7)));
                    file.Write(gif,13,len);
                    file.Write(gif,at+10,gif.Length-at-11);
                }
            }
            finally {frame.UnlockBits(bits);}
        }
        [STAThread] static void Main()
        {
            using(var file=new BinaryWriter(File.Create("docs/pass.gif")))
            using(var frame=new Bitmap(W,H,PixelFormat.Format32bppRgb))
            using(var overlay=new Bitmap(W,H,PixelFormat.Format32bppPArgb))
            using(var g=Graphics.FromImage(frame))
            using(var fg=Graphics.FromImage(overlay))
            using(var art=new Artwork(Packs.BuiltIns()[1]))
            using(var alpha=new ImageAttributes())
            {
                var motion=new Motion();
                var guard=new CursorGuard();
                var options=new Options();
                var bounds=new Rectangle(-1000,-1000,W+2000,H+2000);
                var p=new Pose(); int leaps=0,min=255;
                for(int k=-Frames;k<Frames;k++)
                {
                    int i=(k+Frames)%Frames;
                    var f=new PointerFrame{X=Pointer(i),Y=Y,DpiScale=Scale,Delta=Dt,Bounds=bounds};
                    p=motion.Advance(f.X,Y,bounds,Dt,Scale,options,0,0,false,false);
                    fg.Clear(Color.Transparent);
                    art.Draw(fg,p,(float)p.X,(float)p.Y,options.Outline);
                    byte a=guard.Protect(fg,PointF.Empty,f,p);
                    if(k<0)continue;
                    if(p.PassAge<=Dt){leaps++; Console.WriteLine("Launch {0}",i);}
                    min=Math.Min(min,a);
                    fg.Flush(FlushIntention.Sync);
                    g.Clear(Mint);
                    alpha.SetColorMatrix(new ColorMatrix{Matrix33=a/255f});
                    g.DrawImage(overlay,All,0,0,W,H,GraphicsUnit.Pixel,alpha);
                    Cursor(g,f.X);
                    g.Flush(FlushIntention.Sync);
                    Emit(file,frame,k);
                }
                file.Write((byte)0x3b);
                Console.WriteLine("Leaps {0}, min alpha {1}",leaps,min);
                if(leaps!=2)throw new InvalidOperationException("Expected two passes.");
            }
        }
    }
}
