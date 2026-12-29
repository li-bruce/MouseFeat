// Loaded by BuildPreviews.ps1. The native test supplies opaque composited
// PNG frames. A single palette keeps fixed background colours from flickering.
// Only the dirty rectangle is sent to GDI+ for each LZW compression pass.
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Runtime.InteropServices;
using System.Windows.Media.Imaging;

internal static class EncodePreviews
{
    static byte delayCentiseconds = 3;
    static int width,height;
    static string source;

    static void Read(int i,int[] pixels,int offset)
    {
        using(var img=new Bitmap(Path.Combine(source,i.ToString("D3")+".png")))
        {
            if(img.Width!=width || img.Height!=height)throw new InvalidDataException("Frame size changed");
            var bits=img.LockBits(new Rectangle(0,0,width,height),ImageLockMode.ReadOnly,PixelFormat.Format32bppRgb);
            try{ Marshal.Copy(bits.Scan0,pixels,offset,width*height); }
            finally{img.UnlockBits(bits);}
        }
    }

    static Color[] Palette(int count)
    {
        const int steps=9;
        int[] sample=new int[width*height*steps];
        for(int i=0;i<steps;i++)Read(i*count/steps,sample,i*width*height);
        var bitmap=BitmapSource.Create(width,height*steps,96,96,System.Windows.Media.PixelFormats.Bgr32,null,sample,width*4);
        var colors=new BitmapPalette(bitmap,249).Colors;
        var palette=new Color[256];
        for(int i=0;i<colors.Count;i++)palette[i]=Color.FromArgb(colors[i].R,colors[i].G,colors[i].B);
        for(int i=colors.Count;i<palette.Length;i++)palette[i]=Color.FromArgb(sample[0]);
        palette[250]=Color.FromArgb(255,253,239);
        palette[251]=Color.FromArgb(255,42,65);
        palette[252]=Color.FromArgb(20,20,35);
        palette[253]=Color.FromArgb(194,235,131);
        palette[254]=Color.FromArgb(255,255,255);
        return palette;
    }

    static byte Nearest(Color[] palette,Dictionary<int,byte> known,int value)
    {
        byte found;
        if(known.TryGetValue(value,out found))return found;
        Color c=Color.FromArgb(value);
        int best=int.MaxValue;
        for(int i=0;i<palette.Length;i++)
        {
            int r=c.R-palette[i].R,g=c.G-palette[i].G,b=c.B-palette[i].B;
            int d=r*r+g*g+b*b;
            if(d>=best)continue;
            found=(byte)i;best=d;
            if(d==0)break;
        }
        known.Add(value,found);
        return found;
    }

    static void Append(BinaryWriter file,Bitmap tile,int left,int top,bool first)
    {
        using(var stream=new MemoryStream())
        {
            tile.Save(stream,ImageFormat.Gif);
            byte[] bytes=stream.ToArray();
            int size=3*(2<<(bytes[10]&7));
            int p=13+size;
            while(bytes[p]==0x21)
            {
                p+=2;
                while(bytes[p]!=0)p+=bytes[p]+1;
                p++;
            }
            if(bytes[p]!=0x2c || (bytes[p+9]&0x80)!=0 || size!=768 || (bytes[10]&0x80)==0)
                throw new InvalidDataException("Unexpected GIF frame");
            if(first)
            {
                file.Write(System.Text.Encoding.ASCII.GetBytes("GIF89a"));
                file.Write((ushort)width);
                file.Write((ushort)height);
                file.Write(new byte[]{0xf7,0,0});
                file.Write(bytes,13,size);
                file.Write(new byte[]{0x21,0xff,11});
                file.Write(System.Text.Encoding.ASCII.GetBytes("NETSCAPE2.0"));
                file.Write(new byte[]{3,1,0,0,0});
            }
            file.Write(new byte[]{0x21,0xf9,4,4,delayCentiseconds,0,0,0,0x2c});
            file.Write((ushort)left);
            file.Write((ushort)top);
            file.Write(bytes,p+5,bytes.Length-p-6);
        }
    }

    [STAThread]
    static void Main(string[] args)
    {
        source=args[0];
        int frames=int.Parse(args[2]);
        if(args.Length>3)delayCentiseconds=byte.Parse(args[3]);
        if(delayCentiseconds<2)throw new ArgumentOutOfRangeException("delayCentiseconds");
        using(var img=new Bitmap(Path.Combine(source,"000.png"))){width=img.Width;height=img.Height;}
        var colors=Palette(frames);
        var known=new Dictionary<int,byte>();
        int[] prev=new int[width*height],pixels=new int[prev.Length];
        byte[] output=new byte[prev.Length];
        using(var file=new BinaryWriter(File.Create(args[1])))
        {
            for(int i=0;i<frames;i++)
            {
                Read(i,pixels,0);
                int l=0,t=0,r=width-1,b=height-1;
                if(i>0)
                {
                    l=width;t=height;r=b=-1;
                    for(int y=0,k=0;y<height;y++)
                        for(int x=0;x<width;x++,k++)if(pixels[k]!=prev[k])
                        {
                            if(x<l)l=x;if(y<t)t=y;
                            if(x>r)r=x;if(y>b)b=y;
                        }
                    if(r<0)l=t=r=b=0;
                }
                int w=r-l+1,h=b-t+1;
                using(var tile=new Bitmap(w,h,PixelFormat.Format8bppIndexed))
                {
                    var table=tile.Palette;colors.CopyTo(table.Entries,0);tile.Palette=table;
                    var bits=tile.LockBits(new Rectangle(0,0,w,h),ImageLockMode.WriteOnly,PixelFormat.Format8bppIndexed);
                    try
                    {
                        for(int y=0;y<h;y++)
                            for(int x=0;x<w;x++)
                                output[y*bits.Stride+x]=Nearest(colors,known,pixels[(y+t)*width+x+l]);
                        Marshal.Copy(output,0,bits.Scan0,bits.Stride*h);
                    }
                    finally{tile.UnlockBits(bits);}
                    Append(file,tile,l,t,i==0);
                }
                var tmp=pixels;pixels=prev;prev=tmp;
            }
            file.Write((byte)0x3b);
        }
        using(var gif=Image.FromFile(args[1]))
        {
            if(gif.GetFrameCount(FrameDimension.Time)!=frames)throw new InvalidDataException("Frame count mismatch");
            gif.SelectActiveFrame(FrameDimension.Time,frames-1);
        }
    }
}
